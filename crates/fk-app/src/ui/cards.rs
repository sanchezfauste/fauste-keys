//! Titled cards laid out in as many columns as fit the width.

use egui::{Frame, Margin, RichText, Stroke, Ui};

use super::{fonts, theme};

/// The least a card takes, and the most columns of cards.
const CARD_MIN: f32 = 420.0;
const MOST: usize = 3;
/// The room between columns and between cards.
pub(crate) const GAP: f32 = 12.0;

/// How many columns of at least `min` points fit `width`, from one to `most`.
pub(crate) fn columns(width: f32, min: f32, most: usize) -> usize {
    (((width + GAP) / (min + GAP)).max(1.0) as usize).clamp(1, most.max(1))
}

/// Draws `n` columns, each with its number.
pub(crate) fn split(ui: &mut Ui, n: usize, mut add: impl FnMut(&mut Ui, usize)) {
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = GAP;
    ui.columns(n, |cols| {
        for (c, ui) in cols.iter_mut().enumerate() {
            ui.spacing_mut().item_spacing.x = gap;
            ui.vertical(|ui| add(ui, c));
        }
    });
    ui.spacing_mut().item_spacing.x = gap;
}

/// One card per title; `add` draws the contents of the card it is given.
/// The cards go to the columns in turn, so a card keeps its column when
/// another grows.
pub(crate) fn show(ui: &mut Ui, titles: &[String], mut add: impl FnMut(&mut Ui, usize)) {
    let n = columns(ui.available_width(), CARD_MIN, MOST.min(titles.len()));
    split(ui, n, |ui, c| {
        for (i, title) in titles.iter().enumerate().skip(c).step_by(n) {
            card(ui, title, |ui| add(ui, i));
        }
    });
}

pub(crate) fn card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::NEUTRAL_900))
        .corner_radius(6.0)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .font(fonts::semibold(13.0))
                    .color(theme::NEUTRAL_300),
            );
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(GAP - ui.spacing().item_spacing.y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_columns_as_fit() {
        for (width, n) in [(400.0, 1), (851.0, 1), (852.0, 2), (1284.0, 3), (4000.0, 3)] {
            assert_eq!(columns(width, CARD_MIN, MOST), n, "{width}");
        }
        assert_eq!(columns(0.0, CARD_MIN, 0), 1);
    }
}
