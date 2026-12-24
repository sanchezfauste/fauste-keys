//! `fauste-keys-plugin-host`: runs CLAP and VST3 plugins outside the app, so a
//! plugin that crashes or stalls never takes the app or its audio down.
//! See `fk_plugins::client` for the protocol.

// The app starts it on Windows: as a console program each plugin would open
// a console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{TryRecvError, channel};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use fk_plugins::client::PluginEntry;
use fk_plugins::link::Link;
use fk_plugins::plugin::{Instrument as Instance, scan_file};

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scan") => {
            // A plugin hung while scanned ends with the app.
            std::thread::spawn(|| {
                let mut sink = Vec::new();
                let _ = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut sink);
                exit_soon();
            });
            for file in args.iter().skip(1) {
                scan(&PathBuf::from(file));
            }
            ExitCode::SUCCESS
        }
        Some("run") => match run(args.get(1..).unwrap_or_default()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                say(&format!("error {e}"));
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!(
                "usage: fauste-keys-plugin-host scan FILE... | run --link F --plugin F --id ID --rate HZ --block N"
            );
            ExitCode::FAILURE
        }
    }
}

/// The app is gone (stdin closed): the main loop gets a moment to end
/// cleanly, then the process ends even if the plugin hangs.
fn exit_soon() {
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::process::exit(0);
}

fn scan(file: &std::path::Path) {
    let Ok(found) = scan_file(file) else {
        return;
    };
    for p in found.into_iter().filter(|p| p.instrument) {
        let entry = PluginEntry {
            id: p.id,
            name: p.name,
            vendor: p.vendor,
            path: file.to_string_lossy().into_owned(),
        };
        if let Ok(line) = serde_json::to_string(&entry) {
            say(&line);
        }
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Result<&'a str, String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
        .ok_or_else(|| format!("missing {name}"))
}

enum Line {
    State,
    Load(String),
    Show,
    Hide,
    Quit,
}

fn run(args: &[String]) -> Result<(), String> {
    let link_path = PathBuf::from(flag(args, "--link")?);
    let plugin = PathBuf::from(flag(args, "--plugin")?);
    let id = flag(args, "--id")?;
    let rate: f64 = flag(args, "--rate")?.parse().map_err(|_| "bad --rate")?;
    let block: u32 = flag(args, "--block")?.parse().map_err(|_| "bad --block")?;
    let link = Link::open(&link_path).map_err(|e| format!("link: {e}"))?;
    let block = block.min(link.max_block() as u32).max(1);
    let inst = Instance::load(&plugin, id, rate, block).map_err(|e| format!("{id}: {e}"))?;
    say("ready");

    // stdin on a thread of its own, read by the main loop.
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let msg = match line.split_once(' ') {
                _ if line == "state" => Line::State,
                _ if line == "quit" => Line::Quit,
                _ if line == "show" => Line::Show,
                _ if line == "hide" => Line::Hide,
                Some(("load", b64)) => Line::Load(b64.to_owned()),
                _ => continue,
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
        let _ = tx.send(Line::Quit);
        exit_soon();
    });

    // The audio thread serves the link; the main thread makes the
    // plugin's main-thread calls (CLAP's thread rules).
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let audio = scope.spawn(|| serve(&inst, &link, &stop, rate));
        let mut win = window::Windows::new(&inst);
        loop {
            win.pump();
            match rx.try_recv() {
                Ok(Line::State) => match inst.save_state() {
                    Some(bytes) => say(&format!("state {}", B64.encode(bytes))),
                    None => say("state -"),
                },
                Ok(Line::Load(b64)) => {
                    let ok = B64.decode(b64).is_ok_and(|bytes| inst.load_state(&bytes));
                    say(if ok { "ok" } else { "error load" });
                }
                Ok(Line::Show) => win.show(),
                Ok(Line::Hide) => win.close(),
                Ok(Line::Quit) | Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {
                    if audio.is_finished() {
                        break;
                    }
                    inst.tick(Duration::from_millis(5));
                }
            }
        }
        win.quit();
        stop.store(true, Ordering::Release);
    });
    Ok(())
}

/// The audio thread: each request of the link, until it is stopped or
/// `stop` is set.
fn serve(inst: &Instance, link: &Link, stop: &AtomicBool, rate: f64) {
    let Some(mut p) = inst.processor() else {
        return;
    };
    let frames = link.max_block();
    // Best effort, as the app's own audio thread: the system may refuse.
    let _priority =
        audio_thread_priority::promote_current_thread_to_real_time(frames as u32, rate as u32).ok();
    let (mut l, mut r) = (vec![0.0f32; frames], vec![0.0f32; frames]);
    let mut events = Vec::with_capacity(1024);
    loop {
        if let Some((seq, n)) = link.next_request(stop) {
            let n = (n as usize).min(frames);
            link.events(&mut events);
            p.process(n, &events, &mut l, &mut r);
            link.write_audio(l.get(..n).unwrap_or(&[]), r.get(..n).unwrap_or(&[]));
            link.complete(seq);
            continue;
        }
        if link.stopped() || stop.load(Ordering::Acquire) {
            return;
        }
    }
}

/// The plugin's window: the helper's own window with the plugin's view
/// inside, or the plugin's floating window.
mod window {
    use std::time::Duration;

    use fk_plugins::clap::{WindowKind, WindowNews, WindowParent};
    use fk_plugins::plugin::Instrument as Instance;
    use winit::application::ApplicationHandler;
    use winit::dpi::{LogicalSize, PhysicalSize, Size};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::platform::pump_events::EventLoopExtPumpEvents;
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::{Window, WindowId};

    use super::say;

    pub struct Windows<'a> {
        handler: Handler<'a>,
        /// Made the first time a view is embedded (never without a display).
        event_loop: Option<EventLoop<()>>,
    }

    struct Handler<'a> {
        inst: &'a Instance,
        /// An embedded view to open at the next pump.
        pending: bool,
        window: Option<Window>,
        /// The open view takes the user's sizes (CLAP `can_resize`).
        resizable: bool,
    }

    /// Sizes in the units the plugin's view uses: logical on macOS,
    /// pixels elsewhere (CLAP).
    fn size(w: u32, h: u32) -> Size {
        if cfg!(target_os = "macos") {
            Size::Logical(LogicalSize::new(f64::from(w), f64::from(h)))
        } else {
            Size::Physical(PhysicalSize::new(w, h))
        }
    }

    fn make_event_loop() -> Result<EventLoop<()>, String> {
        let mut b = EventLoop::builder();
        #[cfg(all(unix, not(target_os = "macos")))]
        winit::platform::x11::EventLoopBuilderExtX11::with_x11(&mut b);
        b.build().map_err(|e| format!("no display: {e}"))
    }

    impl<'a> Windows<'a> {
        pub fn new(inst: &'a Instance) -> Windows<'a> {
            Windows {
                handler: Handler {
                    inst,
                    pending: false,
                    window: None,
                    resizable: false,
                },
                event_loop: None,
            }
        }

        /// Opens the window, or brings an open one forward.
        pub fn show(&mut self) {
            let h = &mut self.handler;
            if h.inst.window_open() {
                if let Some(w) = &h.window {
                    w.focus_window();
                }
                say("window shown");
                return;
            }
            if h.pending {
                return;
            }
            if !h.inst.can_embed() {
                // A floating window's messages are dispatched by the
                // event loop's pump on Windows and macOS; on Linux the
                // plugin drives it through timers and descriptors.
                if cfg!(any(windows, target_os = "macos")) && self.event_loop.is_none() {
                    match make_event_loop() {
                        Ok(e) => self.event_loop = Some(e),
                        Err(e) => {
                            say(&format!("window error {e}"));
                            return;
                        }
                    }
                }
                let h = &mut self.handler;
                match h.inst.create_window(1.0) {
                    Ok(WindowKind::Floating) => say("window shown"),
                    Ok(WindowKind::Embedded { .. }) => {
                        h.inst.close_window();
                        say("window error the plugin's view cannot be placed");
                    }
                    Err(e) => say(&format!("window error {e}")),
                }
                return;
            }
            if self.event_loop.is_none() {
                match make_event_loop() {
                    Ok(e) => self.event_loop = Some(e),
                    Err(e) => {
                        say(&format!("window error {e}"));
                        return;
                    }
                }
            }
            h.pending = true;
        }

        /// Closes the window (an answer even when none is open).
        pub fn close(&mut self) {
            self.handler.close();
        }

        /// Closes the window before the plugin goes, without a word.
        pub fn quit(&mut self) {
            self.handler.inst.close_window();
            self.handler.window = None;
        }

        /// The window's events and the plugin's window requests.
        pub fn pump(&mut self) {
            if let Some(el) = &mut self.event_loop {
                let _ = el.pump_app_events(Some(Duration::ZERO), &mut self.handler);
            }
            for news in self.handler.inst.take_window_news() {
                match news {
                    WindowNews::Closed => self.handler.close(),
                    WindowNews::Resize(w, h) => {
                        if let Some(win) = &self.handler.window {
                            let _ = win.request_inner_size(size(w, h));
                        }
                    }
                }
            }
        }
    }

    impl Handler<'_> {
        fn close(&mut self) {
            // The plugin's view goes before the window it lives in.
            self.inst.close_window();
            self.window = None;
            self.pending = false;
            say("window closed");
        }

        fn open(&mut self, el: &ActiveEventLoop) {
            if !std::mem::take(&mut self.pending) {
                return;
            }
            let scale = el.primary_monitor().map_or(1.0, |m| m.scale_factor());
            let (width, height, resizable) = match self.inst.create_window(scale) {
                Ok(WindowKind::Embedded {
                    width,
                    height,
                    resizable,
                }) => (width, height, resizable),
                Ok(WindowKind::Floating) => {
                    say("window shown");
                    return;
                }
                Err(e) => {
                    say(&format!("window error {e}"));
                    return;
                }
            };
            let attrs = Window::default_attributes()
                .with_title(self.inst.name())
                .with_inner_size(size(width, height))
                .with_resizable(resizable);
            let opened = el
                .create_window(attrs)
                .map_err(|e| e.to_string())
                .and_then(|w| {
                    let parent = parent(&w)?;
                    self.inst.attach_window(parent).map_err(|e| e.to_string())?;
                    Ok(w)
                });
            match opened {
                Ok(w) => {
                    self.window = Some(w);
                    self.resizable = resizable;
                    say("window shown");
                }
                Err(e) => {
                    self.inst.close_window();
                    say(&format!("window error {e}"));
                }
            }
        }
    }

    /// The native handle a plugin's view is put into.
    fn parent(w: &Window) -> Result<WindowParent, String> {
        let raw = w.window_handle().map_err(|e| e.to_string())?.as_raw();
        match raw {
            RawWindowHandle::Xlib(h) => Ok(WindowParent::X11(h.window)),
            RawWindowHandle::Xcb(h) => {
                Ok(WindowParent::X11(std::ffi::c_ulong::from(h.window.get())))
            }
            RawWindowHandle::Win32(h) => Ok(WindowParent::Win32(h.hwnd.get())),
            RawWindowHandle::AppKit(h) => Ok(WindowParent::Cocoa(h.ns_view.as_ptr())),
            _ => Err("this kind of window cannot hold a plugin's view".into()),
        }
    }

    impl ApplicationHandler for Handler<'_> {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            self.open(el);
        }

        fn new_events(&mut self, el: &ActiveEventLoop, _cause: winit::event::StartCause) {
            self.open(el);
        }

        fn window_event(&mut self, _el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => self.close(),
                WindowEvent::Resized(s) => {
                    // A fixed view keeps its size; a minimised window
                    // reports zero.
                    if !self.resizable || s.width == 0 || s.height == 0 {
                        return;
                    }
                    let Some(w) = &self.window else { return };
                    let (pw, ph) = if cfg!(target_os = "macos") {
                        let l: LogicalSize<f64> = s.to_logical(w.scale_factor());
                        (l.width as u32, l.height as u32)
                    } else {
                        (s.width, s.height)
                    };
                    if let Some((aw, ah)) = self.inst.window_resized(pw, ph)
                        && (aw, ah) != (pw, ph)
                    {
                        let _ = w.request_inner_size(size(aw, ah));
                    }
                }
                _ => {}
            }
        }
    }
}
