//! Library: the folders the style library indexes, and its state.

use egui::Ui;
use fk_engine::conductor::Command;
use fk_library::LibraryRequest;

use crate::i18n::Arg;
use crate::session::ServiceRequest;
use crate::ui::app::Frame;
use crate::ui::widgets::{self, Look};

pub(super) fn show(ui: &mut Ui, f: &Frame<'_>) {
    let folders = &f.snap.config.library.style_folders;
    if folders.is_empty() {
        ui.label(f.t.tr("library-no-folders"));
    }
    let mut remove = None;
    for folder in folders {
        ui.horizontal(|ui| {
            ui.label(folder);
            let name = f.t.tr_args(
                "library-remove-folder",
                &[("folder", Arg::from(folder.as_str()))],
            );
            let r = ui
                .add(egui::Button::new(egui_phosphor::regular::TRASH))
                .on_hover_text(&name);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            if r.clicked() {
                remove = Some(folder.clone());
            }
        });
    }
    if let Some(folder) = remove {
        f.send(Command::RemoveLibraryFolder(folder.into()));
    }
    ui.horizontal(|ui| {
        let add = f.t.tr("library-add-folder");
        if widgets::button(ui, &add, &add, true, Look::Plain, egui::Vec2::ZERO).clicked() {
            f.request(ServiceRequest::AddLibraryFolder);
        }
        let rescan = f.t.tr("library-rescan");
        if widgets::button(
            ui,
            &rescan,
            &rescan,
            !folders.is_empty(),
            Look::Plain,
            egui::Vec2::ZERO,
        )
        .clicked()
        {
            let sent = f.c.library(LibraryRequest::Rescan {
                roots: folders.iter().map(std::path::PathBuf::from).collect(),
                max_bytes: usize::try_from(f.snap.config.limits.max_style_file_bytes)
                    .unwrap_or(usize::MAX),
            });
            if !sent {
                tracing::warn!("the library refused a rescan");
            }
        }
    });
    crate::ui::library::status(ui, f, &f.c.library_view());
}
