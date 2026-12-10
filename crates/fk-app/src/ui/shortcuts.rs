//! Computer-keyboard shortcuts (spec §4.6): the configured key names, as
//! egui spells them (`Space`, `F1`, `ArrowUp`, `Escape`, letters).

use egui::{Key, Modifiers};
use fk_model::control::{ControlAction, Shortcut};

/// The action `key` triggers; none with Ctrl, Alt or Command held, which
/// belong to the system and to text editing.
pub fn action_for(shortcuts: &[Shortcut], key: Key, modifiers: Modifiers) -> Option<ControlAction> {
    if modifiers.ctrl || modifiers.alt || modifiers.command || modifiers.mac_cmd {
        return None;
    }
    shortcuts
        .iter()
        .find(|s| Key::from_name(&s.key) == Some(key))
        .map(|s| s.action)
}

/// The actions this frame's key presses trigger, unless a text field has
/// the keyboard; keys `rest` says are taken (the computer keyboard playing
/// notes) trigger nothing.
pub fn pressed(
    ctx: &egui::Context,
    shortcuts: &[Shortcut],
    rest: &dyn Fn(Key) -> bool,
) -> Vec<ControlAction> {
    if ctx.egui_wants_keyboard_input() {
        return Vec::new();
    }
    ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !rest(*key) => action_for(shortcuts, *key, *modifiers),
                _ => None,
            })
            .collect()
    })
}
