//! A VST3 module: the library inside a `.vst3` bundle, its per-system
//! entry and exit, and its factory.

#[cfg(not(windows))]
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use libloading::Library;
use vst3::ComPtr;
use vst3::Steinberg::IPluginFactory;

use super::err;
use crate::clap::PluginError;

type Exit = unsafe extern "system" fn() -> bool;

/// The system's folder name inside `Contents`.
fn arch_folder() -> String {
    let arch = std::env::consts::ARCH;
    if cfg!(target_os = "macos") {
        "MacOS".to_owned()
    } else if cfg!(windows) {
        let a = match arch {
            "aarch64" => "arm64",
            other => other,
        };
        format!("{a}-win")
    } else {
        let a = match arch {
            "x86" => "i386",
            other => other,
        };
        format!("{a}-linux")
    }
}

/// The library of the plugin at `path`: the file itself when it is one,
/// else the one inside the bundle for this system.
pub(super) fn library_file(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let dir = path.join("Contents").join(arch_folder());
    let ext = if cfg!(windows) {
        Some("vst3")
    } else if cfg!(target_os = "macos") {
        None
    } else {
        Some("so")
    };
    if let Some(stem) = path.file_stem() {
        let mut name = stem.to_os_string();
        if let Some(e) = ext {
            name.push(".");
            name.push(e);
        }
        let own = dir.join(name);
        if own.is_file() {
            return Some(own);
        }
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| match ext {
            Some(e) => p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e)),
            None => true,
        })
        .collect();
    files.sort();
    files.into_iter().next()
}

/// A loaded module with its entry called; its exit is called and the
/// library unloaded on drop, after the factory is released.
pub(super) struct Module {
    factory: std::mem::ManuallyDrop<ComPtr<IPluginFactory>>,
    exit: Option<Exit>,
    #[cfg(target_os = "macos")]
    _bundle: Option<core_foundation::bundle::CFBundle>,
    lib: Option<Library>,
}

impl Module {
    #[allow(unsafe_code)]
    pub(super) fn open(path: &Path) -> Result<Module, PluginError> {
        let file = library_file(path)
            .ok_or_else(|| err(format!("no library for this system in {}", path.display())))?;
        #[cfg(target_os = "macos")]
        let bundle;
        // SAFETY: loading a plugin library runs its initialisers; that is
        // what the helper process is for.
        let (lib, exit) = unsafe {
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                use libloading::os::unix;
                let raw = unix::Library::open(Some(&file), libc::RTLD_NOW | libc::RTLD_LOCAL)
                    .map_err(|e| err(e.to_string()))?
                    .into_raw();
                let lib = unix::Library::from_raw(raw);
                if let Ok(entry) =
                    lib.get::<unsafe extern "system" fn(*mut c_void) -> bool>(b"ModuleEntry\0")
                    && !entry(raw)
                {
                    return Err(err("the module's entry failed"));
                }
                let exit = lib.get::<Exit>(b"ModuleExit\0").ok().map(|s| *s);
                (Library::from(lib), exit)
            }
            #[cfg(windows)]
            {
                let lib = Library::new(&file).map_err(|e| err(e.to_string()))?;
                if let Ok(entry) = lib.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0")
                    && !entry()
                {
                    return Err(err("the module's entry failed"));
                }
                let exit = lib.get::<Exit>(b"ExitDll\0").ok().map(|s| *s);
                (lib, exit)
            }
            #[cfg(target_os = "macos")]
            {
                use core_foundation::base::TCFType;
                let lib = Library::new(&file).map_err(|e| err(e.to_string()))?;
                let b = core_foundation::url::CFURL::from_path(path, true)
                    .and_then(core_foundation::bundle::CFBundle::new);
                let handle = b.as_ref().map_or(std::ptr::null_mut(), |b| {
                    b.as_concrete_TypeRef() as *mut c_void
                });
                if let Ok(entry) =
                    lib.get::<unsafe extern "system" fn(*mut c_void) -> bool>(b"bundleEntry\0")
                    && !entry(handle)
                {
                    return Err(err("the module's entry failed"));
                }
                bundle = b;
                let exit = lib.get::<Exit>(b"bundleExit\0").ok().map(|s| *s);
                (lib, exit)
            }
        };
        // SAFETY: `GetPluginFactory` returns a new reference to the
        // module's factory, or null.
        let factory = unsafe {
            lib.get::<unsafe extern "system" fn() -> *mut IPluginFactory>(b"GetPluginFactory\0")
                .ok()
                .and_then(|get| ComPtr::from_raw(get()))
        };
        let Some(factory) = factory else {
            if let Some(exit) = exit {
                // SAFETY: the entry succeeded; its exit undoes it.
                unsafe {
                    exit();
                }
            }
            return Err(err("the module has no factory"));
        };
        Ok(Module {
            factory: std::mem::ManuallyDrop::new(factory),
            exit,
            #[cfg(target_os = "macos")]
            _bundle: bundle,
            lib: Some(lib),
        })
    }

    pub(super) fn factory(&self) -> &ComPtr<IPluginFactory> {
        &self.factory
    }
}

impl Drop for Module {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: dropped once, here, before the library goes.
        unsafe {
            std::mem::ManuallyDrop::drop(&mut self.factory);
        }
        if let Some(exit) = self.exit.take() {
            // SAFETY: the module's own exit, once, before it is unloaded.
            unsafe {
                exit();
            }
        }
        drop(self.lib.take());
    }
}
