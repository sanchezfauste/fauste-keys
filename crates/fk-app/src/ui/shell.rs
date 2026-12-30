//! Panic isolation for the interface (spec §6.4). Each frame is drawn
//! inside `catch_unwind`; a panic leaves audio untouched and replaces the
//! screen with a banner until the user restarts the interface.

use std::panic::{AssertUnwindSafe, catch_unwind};

use egui::{RichText, Ui};

use super::app::AppUi;
use super::{fonts, theme};

/// The storage key eframe keeps the window's place and size under.
const WINDOW_KEY: &str = "window";

pub struct Shell {
    app: AppUi,
    degraded: bool,
    /// The window's size at zoom 1, and whether it is a size of its own
    /// (neither maximised nor full screen).
    window: Option<(egui::Vec2, bool)>,
    /// The last size of its own when the state was saved.
    kept: Option<egui::Vec2>,
}

/// The window's saved state with its size replaced by `size`; `None` when
/// it does not read as expected.
///
/// eframe saves the size in the interface's points and opens the next
/// window before the interface has set its zoom, so a zoomed window would
/// come back smaller at every start.
pub fn with_window_size(saved: &str, size: egui::Vec2) -> Option<String> {
    let (before, rest) = saved.split_once("inner_size_points:(")?;
    let (_, after) = rest.split_once(')')?;
    Some(format!(
        "{before}inner_size_points:(x:{:?},y:{:?}){after}",
        size.x, size.y
    ))
}

impl Shell {
    pub fn new(app: AppUi) -> Self {
        Self {
            app,
            degraded: false,
            window: None,
            kept: None,
        }
    }

    pub fn app_mut(&mut self) -> &mut AppUi {
        &mut self.app
    }

    /// True after a frame panicked, until "Restart interface".
    pub fn degraded(&self) -> bool {
        self.degraded
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        let zoom = ui.ctx().zoom_factor();
        self.window = Some(ui.input(|i| {
            let v = i.viewport();
            let own = v.maximized != Some(true) && v.fullscreen != Some(true);
            (i.viewport_rect().size() * zoom, own)
        }));
        if !self.degraded {
            let app = &mut self.app;
            if catch_unwind(AssertUnwindSafe(|| app.ui(ui))).is_err() {
                tracing::error!("a frame of the interface panicked; showing the recovery banner");
                self.degraded = true;
                ui.ctx().request_repaint();
            }
            return;
        }
        self.banner(ui);
    }

    fn banner(&mut self, ui: &mut Ui) {
        let rect = ui.available_rect_before_wrap();
        ui.painter().rect_filled(rect, 0.0, theme::BG);
        let t = self.app.i18n();
        let message = t.tr("ui-crashed");
        let restart = t.tr("ui-restart");
        egui::Frame::new()
            .fill(theme::DANGER.gamma_multiply(0.35))
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(message)
                                .font(fonts::medium(13.0))
                                .color(theme::TEXT),
                        )
                        .selectable(false),
                    );
                    if ui.button(restart).clicked() {
                        self.app.reset_view();
                        self.degraded = false;
                        ui.ctx().request_repaint();
                    }
                });
            });
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        Shell::ui(self, ui);
    }

    /// eframe has just saved the window: its size goes in at zoom 1.
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Some((size, true)) = self.window {
            self.kept = Some(size);
        }
        if let Some(size) = self.kept
            && let Some(saved) = storage.get_string(WINDOW_KEY)
            && let Some(fixed) = with_window_size(&saved, size)
        {
            storage.set_string(WINDOW_KEY, fixed);
        }
    }

    /// Only the window is kept between runs: the interface's state lives
    /// in the session.
    fn persist_egui_memory(&self) -> bool {
        false
    }
}
