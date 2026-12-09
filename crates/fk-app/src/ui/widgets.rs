//! Buttons with a state colour and an accessible name of their own, so
//! a button that shows "B" is "Main B, playing" to a screen reader and to
//! the tests.

use egui::{Button, Color32, Response, RichText, Ui, Vec2};

use super::{fonts, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// Playing now.
    Lit,
    /// Next, at the coming boundary: blinks.
    Pending,
    /// A switch that is on.
    On,
}

fn fill(ui: &Ui, look: Look) -> Option<Color32> {
    match look {
        Look::Plain => None,
        Look::Lit => Some(theme::LIT.gamma_multiply(0.75)),
        Look::On => Some(theme::ON.gamma_multiply(0.75)),
        Look::Pending => {
            // Half a second on, half off.
            let time = ui.input(|i| i.time);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
            Some(if time.fract() < 0.5 {
                theme::PENDING.gamma_multiply(0.75)
            } else {
                theme::NEUTRAL_900
            })
        }
    }
}

/// A button showing `text`, named `name` for accessibility.
pub fn button(
    ui: &mut Ui,
    text: &str,
    name: &str,
    enabled: bool,
    look: Look,
    min: Vec2,
) -> Response {
    let mut b = Button::new(RichText::new(text).font(fonts::medium(13.0))).min_size(min);
    if let Some(c) = fill(ui, look) {
        b = b.fill(c);
    }
    let r = ui.add_enabled(enabled, b);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    r
}

/// A text label in the theme's caption style.
pub fn caption(ui: &mut Ui, text: String) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(fonts::semibold(11.0))
                .color(theme::NEUTRAL_500),
        )
        .selectable(false),
    );
}
