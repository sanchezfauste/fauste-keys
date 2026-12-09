//! Panic isolation for the interface (spec §6.4). Each frame is drawn
//! inside `catch_unwind`; a panic leaves audio untouched and replaces the
//! screen with a banner until the user restarts the interface.

use std::panic::{AssertUnwindSafe, catch_unwind};

use egui::{RichText, Ui};

use super::app::AppUi;
use super::{fonts, theme};

pub struct Shell {
    app: AppUi,
    degraded: bool,
}

impl Shell {
    pub fn new(app: AppUi) -> Self {
        Self {
            app,
            degraded: false,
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

    /// Only the window is kept between runs: the interface's state lives
    /// in the session.
    fn persist_egui_memory(&self) -> bool {
        false
    }
}
