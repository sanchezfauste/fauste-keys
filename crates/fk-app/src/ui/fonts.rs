//! Inter for text (three weights), Phosphor icons and Noto Music for
//! notation.

use egui::{FontData, FontDefinitions, FontFamily, FontId};

/// Font family names registered by [`definitions`].
pub const MEDIUM: &str = "inter-500";
pub const SEMIBOLD: &str = "inter-600";
pub const MUSIC: &str = "noto-music";
/// The filled icons (play, stop), selected by family.
pub const ICONS_FILL: &str = "phosphor-fill";

pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let inter: [(&str, &'static [u8]); 3] = [
        (
            "inter-400",
            include_bytes!("../../assets/fonts/Inter-400.ttf"),
        ),
        (MEDIUM, include_bytes!("../../assets/fonts/Inter-500.ttf")),
        (SEMIBOLD, include_bytes!("../../assets/fonts/Inter-600.ttf")),
    ];
    for (name, bytes) in inter {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
    }
    let fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "inter-400".to_owned());
    for weight in [MEDIUM, SEMIBOLD] {
        let mut keys = vec![weight.to_owned()];
        keys.extend(fallbacks.iter().cloned());
        fonts.families.insert(FontFamily::Name(weight.into()), keys);
    }
    fonts.font_data.insert(
        MUSIC.to_owned(),
        FontData::from_static(include_bytes!("../../assets/fonts/NotoMusic-Regular.ttf")).into(),
    );
    fonts
        .families
        .insert(FontFamily::Name(MUSIC.into()), vec![MUSIC.to_owned()]);
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        ICONS_FILL,
        egui_phosphor::Variant::Fill.font_bytes(),
    );
    for weight in [MEDIUM, SEMIBOLD] {
        if let Some(keys) = fonts.families.get_mut(&FontFamily::Name(weight.into())) {
            keys.insert(1, "phosphor".to_owned());
        }
    }
    fonts
}

/// Installs the fonts; they are bound from the next frame on.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

/// The notation font's family.
pub fn music() -> FontFamily {
    FontFamily::Name(MUSIC.into())
}

/// The filled icon set at `size`.
pub fn icon_fill(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(ICONS_FILL.into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
