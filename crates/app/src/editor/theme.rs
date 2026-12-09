use std::sync::LazyLock;

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Theme};
use egui_phosphor::{Variant, add_font_bytes_as_family, add_font_bytes_to_fonts};

pub(super) const ACCENT: Color32 = Color32::from_rgb(10, 132, 255);

pub(super) const CORNER_RADIUS: u8 = 6;

pub(super) const SURROUND: Color32 = if cfg!(target_os = "macos") {
    Color32::from_black_alpha(89)
} else {
    Color32::from_rgb(30, 30, 31)
};

const INTER_REGULAR: &str = "Inter Regular";

const INTER_SEMIBOLD: &str = "Inter SemiBold";

const PHOSPHOR_REGULAR: &str = "Phosphor Regular";

const PHOSPHOR_FILL: &str = "Phosphor Fill";

static STRONG_FAMILY: LazyLock<FontFamily> =
    LazyLock::new(|| FontFamily::Name(INTER_SEMIBOLD.into()));

static REGULAR_ICON_FAMILY: LazyLock<FontFamily> =
    LazyLock::new(|| FontFamily::Name(PHOSPHOR_REGULAR.into()));

static FILLED_ICON_FAMILY: LazyLock<FontFamily> =
    LazyLock::new(|| FontFamily::Name(PHOSPHOR_FILL.into()));

pub(crate) fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        INTER_REGULAR.into(),
        FontData::from_static(include_bytes!("../../fonts/Inter-Regular.ttf")).into(),
    );
    fonts.font_data.insert(
        INTER_SEMIBOLD.into(),
        FontData::from_static(include_bytes!("../../../render/fonts/Inter-SemiBold.ttf")).into(),
    );
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    proportional.insert(0, INTER_REGULAR.into());
    let mut strong = proportional.clone();
    strong[0] = INTER_SEMIBOLD.into();
    fonts.families.insert(semibold(), strong);
    add_font_bytes_to_fonts(&mut fonts, PHOSPHOR_REGULAR, Variant::Regular.font_bytes());
    add_font_bytes_as_family(&mut fonts, PHOSPHOR_FILL, Variant::Fill.font_bytes());
    // Inter and Phosphor assign different glyphs to some of the same private-use codepoints.
    fonts
        .families
        .insert(REGULAR_ICON_FAMILY.clone(), vec![PHOSPHOR_REGULAR.into()]);
    fonts
        .families
        .insert(FILLED_ICON_FAMILY.clone(), vec![PHOSPHOR_FILL.into()]);
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |style| {
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.panel_fill = SURROUND;
        style.visuals.window_fill = Color32::from_gray(46);
        style.visuals.weak_text_color = Some(Color32::from_gray(202));
        style.visuals.window_corner_radius = CORNER_RADIUS.into();
        style.visuals.menu_corner_radius = CORNER_RADIUS.into();
    });
}

pub(super) fn semibold() -> FontFamily {
    STRONG_FAMILY.clone()
}

pub(super) fn icon_font(size: f32, filled: bool) -> FontId {
    let family = if filled {
        FILLED_ICON_FAMILY.clone()
    } else {
        REGULAR_ICON_FAMILY.clone()
    };
    FontId::new(size, family)
}
