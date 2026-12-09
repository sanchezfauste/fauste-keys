//! The main screen (spec §6.2).

use std::sync::Arc;

use egui::{RichText, Ui};

use super::controller::Controller;
use super::{about, fonts, theme};
use crate::i18n::I18n;

pub struct AppUi {
    controller: Arc<dyn Controller>,
    i18n: I18n,
    themed: bool,
    about_open: bool,
    #[cfg(feature = "test-hooks")]
    fail_next_frame: bool,
}

impl AppUi {
    pub fn new(controller: Arc<dyn Controller>, i18n: I18n) -> Self {
        AppUi {
            controller,
            i18n,
            themed: false,
            about_open: false,
            #[cfg(feature = "test-hooks")]
            fail_next_frame: false,
        }
    }

    pub fn i18n(&self) -> &I18n {
        &self.i18n
    }

    pub fn controller(&self) -> &Arc<dyn Controller> {
        &self.controller
    }

    /// Makes the next frame panic (the panic-isolation test).
    #[cfg(feature = "test-hooks")]
    pub fn fail_next_frame(&mut self) {
        self.fail_next_frame = true;
    }

    /// Closes windows and popups: what "Restart interface" starts from.
    pub fn reset_view(&mut self) {
        self.about_open = false;
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        #[cfg(feature = "test-hooks")]
        if std::mem::take(&mut self.fail_next_frame) {
            #[allow(clippy::panic)]
            {
                panic!("injected interface failure");
            }
        }
        let ctx = ui.ctx().clone();
        if !self.themed {
            fonts::install(&ctx);
            theme::apply(&ctx);
            self.themed = true;
        }
        self.top_bar(ui);
        if self.about_open && !about::show(&ctx, &self.i18n) {
            self.about_open = false;
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.i18n.tr("app-name"))
                    .font(fonts::semibold(15.0))
                    .color(theme::TEXT),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let about = self.i18n.tr("about-open");
                let button = ui
                    .add(egui::Button::new(egui_phosphor::regular::INFO))
                    .on_hover_text(&about);
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &about));
                if button.clicked() {
                    self.about_open = true;
                }
            });
        });
    }
}
