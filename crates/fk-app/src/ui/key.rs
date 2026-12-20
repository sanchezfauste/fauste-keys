//! The panel's keys (console panel design): a bevelled cap lit from
//! above, with a drop shadow and, on a key that has a state, a light
//! window across the top of the cap, dark when off and lit in the
//! state's colour.

use egui::text::LayoutJob;
use egui::{
    Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense, Stroke, StrokeKind,
    TextFormat, Ui, Vec2, pos2, vec2,
};

use super::pulse::lamp;
use super::{fonts, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// Playing now.
    Lit,
    /// Next, at the coming boundary: blinks with the beat.
    Pending,
    /// A switch that is on.
    On,
    /// A switch that is on and waiting for the player (sync start before
    /// the first chord): blinks with the beat.
    Waiting,
    /// The Start/Stop lamp while the style plays: red, flashing on each
    /// beat, in the accent colour on the first beat of the bar.
    Beat,
    /// A muted part.
    Muted,
    /// A soloed part (R72).
    Solo,
    /// The main variation chosen while the style is stopped: a steady,
    /// dim green.
    Selected,
}

/// Where the lamps are in the beat this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Beat {
    pub phase: f32,
    pub downbeat: bool,
}

/// The colour of a key's light window, `None` when it is dark.
pub fn lamp_color(look: Look, beat: Beat) -> Option<Color32> {
    let on = lamp(beat.phase);
    match look {
        Look::Plain => None,
        Look::Lit => Some(theme::LIT),
        Look::On => Some(theme::ON),
        Look::Muted => Some(theme::MUTED),
        Look::Solo => Some(theme::SOLO),
        Look::Selected => Some(theme::LIT.gamma_multiply(0.4)),
        Look::Pending => on.then_some(theme::PENDING),
        Look::Waiting => on.then_some(theme::ON),
        Look::Beat => Some(match (on, beat.downbeat) {
            (true, true) => theme::ACCENT,
            (true, false) => theme::RUNNING,
            (false, _) => theme::RUNNING.gamma_multiply(0.45),
        }),
    }
}

fn beat_id() -> egui::Id {
    egui::Id::unique("fk-lamp-beat")
}

/// Sets the beat the lamps blink with for this frame.
pub fn set_beat(ctx: &egui::Context, beat: Beat) {
    ctx.data_mut(|d| d.insert_temp(beat_id(), beat));
}

fn beat(ui: &Ui) -> Beat {
    ui.ctx().data(|d| d.get_temp(beat_id())).unwrap_or_default()
}

/// The room around a key's label.
const PAD_X: f32 = 10.0;
/// The smallest size a key's text shrinks to, and the size under which
/// it takes two lines instead.
const MIN_FONT: f32 = 9.0;
const WRAP_FONT: f32 = 11.0;
/// The light window: its inset from the cap's sides and top, its height.
const LAMP_INSET_X: f32 = 8.0;
const LAMP_TOP: f32 = 5.0;
const LAMP_HEIGHT: f32 = 3.0;
/// A key with a light window is never shorter than this.
const LAMP_MIN_HEIGHT: f32 = 30.0;
const RADIUS: u8 = 4;

/// What a key shows.
pub struct Key<'a> {
    /// Icons from the filled set, drawn before the text.
    pub icons: &'a [&'a str],
    pub text: &'a str,
    /// A second, smaller line under the text (a registration's name).
    pub sub: &'a str,
    /// The accessible name.
    pub name: &'a str,
    pub enabled: bool,
    /// `None`: an action key, with no light window.
    pub look: Option<Look>,
    pub min: Vec2,
    pub font: FontId,
}

impl Key<'_> {
    /// The text's layout in `font`, wrapped at `wrap` points (its rows
    /// centred) when given.
    fn job(&self, font: &FontId, color: Color32, wrap: Option<f32>) -> LayoutJob {
        let mut job = LayoutJob::default();
        if let Some(w) = wrap {
            job.wrap.max_width = w;
            job.halign = egui::Align::Center;
        }
        let icon_font = fonts::icon_fill(font.size + 2.0);
        for (i, icon) in self.icons.iter().enumerate() {
            if i > 0 {
                job.append(" ", 0.0, TextFormat::simple(font.clone(), color));
            }
            job.append(icon, 0.0, TextFormat::simple(icon_font.clone(), color));
        }
        if !self.text.is_empty() {
            let gap = if self.icons.is_empty() { 0.0 } else { 6.0 };
            job.append(self.text, gap, TextFormat::simple(font.clone(), color));
        }
        job
    }

    /// Draws the key; clicked when pressed.
    pub fn show(self, ui: &mut Ui) -> Response {
        let color = if self.enabled {
            theme::TEXT
        } else {
            theme::NEUTRAL_600
        };
        // A small key (a mute, a stepper) keeps to its given width.
        let pad = if self.min.x > 0.0 && self.min.x < 30.0 {
            2.0
        } else {
            PAD_X
        };
        let lamp_room = if self.look.is_some() { 4.0 } else { 0.0 };
        let mut galley = ui.fonts_mut(|f| f.layout_job(self.job(&self.font, color, None)));
        // A key given a width keeps to it: its text gets smaller, then
        // takes two lines, instead of pushing its neighbours away.
        let fixed = self.min.x > 0.0;
        let room = (self.min.x - 2.0 * pad).max(1.0);
        if fixed && galley.size().x > room {
            let size = self.font.size * room / galley.size().x;
            let font = |size: f32| FontId::new(size, self.font.family.clone());
            galley = if size >= WRAP_FONT || !self.text.contains(' ') {
                ui.fonts_mut(|f| f.layout_job(self.job(&font(size.max(MIN_FONT)), color, None)))
            } else {
                let mut size = self.font.size.min(WRAP_FONT + 1.0);
                loop {
                    let g =
                        ui.fonts_mut(|f| f.layout_job(self.job(&font(size), color, Some(room))));
                    let tall = self.min.y > 0.0 && g.size().y + 12.0 + lamp_room > self.min.y;
                    if (g.size().x <= room + 0.5 && g.rows.len() <= 2 && !tall) || size <= MIN_FONT
                    {
                        break g;
                    }
                    size -= 0.5;
                }
            };
        }
        let sub_color = if self.enabled {
            theme::NEUTRAL_400
        } else {
            theme::NEUTRAL_700
        };
        let sub = (!self.sub.is_empty()).then(|| {
            let font = fonts::medium(9.5);
            let text = if fixed {
                super::display::elide(self.sub, |t| {
                    ui.fonts_mut(|f| f.layout_no_wrap(t.to_owned(), font.clone(), sub_color))
                        .size()
                        .x
                        <= self.min.x - 8.0
                })
            } else {
                self.sub.to_owned()
            };
            ui.fonts_mut(|f| f.layout_no_wrap(text, font, sub_color))
        });
        let sub_h = sub.as_ref().map_or(0.0, |g| g.size().y);
        let mut size = vec2(
            galley
                .size()
                .x
                .max(sub.as_ref().map_or(0.0, |g| g.size().x))
                + 2.0 * pad,
            galley.size().y + sub_h + 12.0 + lamp_room,
        )
        .max(self.min);
        // A key given its size keeps it.
        if fixed {
            size.x = self.min.x;
            if self.min.y > 0.0 {
                size.y = self.min.y;
            }
        }
        if self.look.is_some() {
            size.y = size.y.max(LAMP_MIN_HEIGHT);
        }
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, r) = ui.allocate_exact_size(size, sense);
        let name = self.name.to_owned();
        let enabled = self.enabled;
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &name));
        if ui.is_rect_visible(rect) {
            let pressed = r.is_pointer_button_down_on();
            let cap = if pressed {
                rect.translate(vec2(0.0, 1.0))
            } else {
                rect
            };
            paint_cap(ui, rect, cap, r.hovered() && enabled, pressed);
            if let Some(look) = self.look {
                paint_lamp(ui, cap, lamp_color(look, beat(ui)));
            }
            let center = cap.center() + vec2(0.0, (lamp_room - sub_h) / 2.0);
            // A wrapped galley is centred on x = 0; a single line starts there.
            let at = center - galley.rect.center().to_vec2();
            let below = center.y + galley.size().y / 2.0;
            ui.painter()
                .with_clip_rect(cap.shrink2(vec2(1.0, 0.0)))
                .galley(at, galley, color);
            if let Some(g) = sub {
                // Cut to the cap, as a long name would spill over.
                let at = pos2(cap.center().x - g.size().x / 2.0, below - 1.0);
                ui.painter()
                    .with_clip_rect(cap.shrink2(vec2(3.0, 0.0)))
                    .galley(at, g, color);
            }
            if r.has_focus() {
                ui.painter().rect_stroke(
                    cap.expand(2.0),
                    CornerRadius::same(RADIUS + 2),
                    Stroke::new(1.5, theme::ACCENT_400),
                    StrokeKind::Outside,
                );
            }
        }
        r
    }
}

/// A rectangle filled from `top` to `bottom`.
fn gradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i + 1, i + 3, i + 2);
    ui.painter().add(mesh);
}

fn lighten(c: Color32, by: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(by),
        c.g().saturating_add(by),
        c.b().saturating_add(by),
    )
}

/// The cap at `cap` (its place at rest is `rest`): a shadow, a dark rim,
/// a face lit from above, a highlight along its top edge and a darker
/// lower edge.
fn paint_cap(ui: &Ui, rest: Rect, cap: Rect, hovered: bool, pressed: bool) {
    let painter = ui.painter();
    let r = CornerRadius::same(RADIUS);
    let drop = if pressed { 1.0 } else { 2.0 };
    painter.rect_filled(
        rest.translate(vec2(0.0, drop)).expand(1.0),
        CornerRadius::same(RADIUS + 1),
        Color32::from_black_alpha(130),
    );
    painter.rect_filled(
        cap.expand(1.0),
        CornerRadius::same(RADIUS + 1),
        theme::KEY_RIM,
    );
    let lift = if hovered { 10 } else { 0 };
    let (top, bottom) = if pressed {
        (theme::KEY_BOTTOM, theme::KEY_BOTTOM)
    } else {
        (
            lighten(theme::KEY_TOP, lift),
            lighten(theme::KEY_BOTTOM, lift),
        )
    };
    let rad = f32::from(RADIUS);
    painter.rect_filled(cap, r, bottom);
    painter.rect_filled(
        Rect::from_min_max(cap.min, pos2(cap.max.x, cap.min.y + rad * 2.0)),
        r,
        top,
    );
    gradient(
        ui,
        Rect::from_min_max(
            pos2(cap.min.x, cap.min.y + rad),
            pos2(cap.max.x, cap.max.y - rad),
        ),
        top,
        bottom,
    );
    painter.line_segment(
        [
            pos2(cap.left() + 3.0, cap.top() + 0.5),
            pos2(cap.right() - 3.0, cap.top() + 0.5),
        ],
        Stroke::new(
            1.0,
            Color32::from_white_alpha(if pressed { 12 } else { 30 }),
        ),
    );
    painter.line_segment(
        [
            pos2(cap.left() + 3.0, cap.bottom() - 1.0),
            pos2(cap.right() - 3.0, cap.bottom() - 1.0),
        ],
        Stroke::new(1.5, Color32::from_black_alpha(90)),
    );
}

/// The light window inside the top of `cap`.
fn paint_lamp(ui: &Ui, cap: Rect, color: Option<Color32>) {
    let painter = ui.painter();
    // A narrow key keeps a window wide enough to see.
    let inset = if cap.width() < 30.0 {
        4.0
    } else {
        LAMP_INSET_X
    };
    let slot = Rect::from_min_max(
        Pos2::new(cap.left() + inset, cap.top() + LAMP_TOP),
        Pos2::new(cap.right() - inset, cap.top() + LAMP_TOP + LAMP_HEIGHT),
    );
    let round = CornerRadius::same(2);
    match color {
        None => {
            painter.rect_filled(slot.expand(0.5), round, theme::LAMP_OFF);
            painter.line_segment(
                [
                    slot.left_bottom() + vec2(0.0, 1.0),
                    slot.right_bottom() + vec2(0.0, 1.0),
                ],
                Stroke::new(1.0, Color32::from_white_alpha(14)),
            );
        }
        Some(c) => {
            painter.rect_filled(
                slot.expand(3.0),
                CornerRadius::same(4),
                c.gamma_multiply(0.12),
            );
            painter.rect_filled(
                slot.expand(1.5),
                CornerRadius::same(3),
                c.gamma_multiply(0.3),
            );
            painter.rect_filled(slot, round, c);
            let shine = Rect::from_min_max(slot.min, pos2(slot.max.x, slot.center().y));
            painter.rect_filled(
                shine.shrink2(vec2(2.0, 0.0)),
                round,
                Color32::from_white_alpha(110),
            );
        }
    }
}
