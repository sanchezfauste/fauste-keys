//! The About window: the version, the author attribution the licence's
//! section 7(b) term requires (rule 11), the licence, the disclaimer and
//! the notices of the bundled fonts.

use egui::{RichText, ScrollArea, Ui, vec2};

use super::fonts;
use super::theme;
use crate::i18n::I18n;

/// The version shown in the About window.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The author attribution the licence requires (see `NOTICE`); never
/// translated.
pub const ATTRIBUTION: &str = "Fauste Keys by Marc Sánchez Fauste";
/// The project page, the attribution's link.
pub const REPO_URL: &str = "https://github.com/sanchezfauste/fauste-keys";
/// The guide to finding sound libraries, as published with this
/// version (the release tag `v<version>`; a build made before its tag
/// exists points at a page not published yet). The browser opens it;
/// the app fetches nothing.
pub fn sounds_guide_url() -> String {
    format!(
        "{REPO_URL}/blob/v{}/docs/user/sounds.md",
        env!("CARGO_PKG_VERSION")
    )
}

/// The text of the licence, read online.
pub const LICENSE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

const INTER_OFL: &str = include_str!("../../assets/fonts/OFL.txt");
const NOTO_MUSIC_OFL: &str = include_str!("../../assets/fonts/NotoMusic-OFL.txt");
const PHOSPHOR_MIT: &str = include_str!("../../assets/licenses/Phosphor-MIT.txt");

fn text(ui: &mut Ui, value: String, size: f32, color: egui::Color32) {
    ui.add(
        egui::Label::new(RichText::new(value).font(fonts::regular(size)).color(color))
            .selectable(false)
            .wrap(),
    );
}

fn notice(ui: &mut Ui, title: &str, body: &str) {
    egui::CollapsingHeader::new(RichText::new(title).font(fonts::medium(12.0)))
        .id_salt(title)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(body)
                        .font(egui::FontId::monospace(10.0))
                        .color(theme::NEUTRAL_400),
                )
                .wrap(),
            );
        });
}

/// Draws the About window; returns whether it stays open.
pub fn show(ctx: &egui::Context, t: &I18n) -> bool {
    let mut open = true;
    let screen = ctx.content_rect();
    let width = (screen.width() - 48.0).clamp(320.0, 560.0);
    let height = (screen.height() - 82.0).clamp(300.0, 560.0);
    let modal = egui::Modal::new(egui::Id::unique("about"))
        .frame(egui::Frame::new().fill(theme::SURFACE).inner_margin(20.0))
        .backdrop_color(theme::NEUTRAL_900.gamma_multiply(0.7))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ScrollArea::vertical()
                .max_height((height - 60.0).max(120.0))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(t.tr("app-name"))
                                .font(fonts::semibold(18.0))
                                .color(theme::TEXT),
                        )
                        .selectable(false),
                    );
                    text(
                        ui,
                        t.tr_args("about-version", &[("version", VERSION.into())]),
                        12.0,
                        theme::NEUTRAL_400,
                    );
                    text(ui, ATTRIBUTION.to_owned(), 13.0, theme::NEUTRAL_200);
                    ui.hyperlink_to(REPO_URL, REPO_URL);
                    text(ui, t.tr("about-copyright"), 12.0, theme::NEUTRAL_300);
                    text(ui, t.tr("about-license"), 12.0, theme::NEUTRAL_300);
                    ui.hyperlink_to(t.tr("about-license-link"), LICENSE_URL);
                    text(ui, t.tr("about-disclaimer"), 12.0, theme::NEUTRAL_400);
                    ui.separator();
                    text(ui, t.tr("about-bundled"), 12.0, theme::NEUTRAL_300);
                    notice(ui, &t.tr("about-inter"), INTER_OFL);
                    notice(ui, &t.tr("about-noto-music"), NOTO_MUSIC_OFL);
                    notice(ui, &t.tr("about-phosphor"), PHOSPHOR_MIT);
                    text(ui, t.tr("about-crates"), 12.0, theme::NEUTRAL_300);
                });
            ui.add_space(4.0);
            if ui.button(t.tr("about-close")).clicked() {
                open = false;
            }
        });
    if modal.should_close() {
        open = false;
    }
    open
}
