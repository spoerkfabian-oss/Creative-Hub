//! The suite's look, taken over from Musiton (`musiton-ui/src/look.rs`): flat, square areas,
//! gray with one accent colour, the font Inter.

use std::sync::Arc;

use egui::{
    vec2, Button, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Margin, Response, RichText, Shadow, Stroke, Style, TextStyle, Theme, ThemePreference,
    Ui,
};
use hub_core::prefs::{Accent, Mode, Prefs};

use crate::language::tr;

/// Name of the font for titles.
const SEMIBOLD: &str = "semibold";

/// The colours of an [`Accent`].
struct Colors {
    /// Progress bars and samples.
    plain: Color32,
    /// Fill and text of selected things and main buttons in the dark look.
    dark: (Color32, Color32),
    /// The same in the light look.
    light: (Color32, Color32),
}

fn colors(accent: Accent) -> Colors {
    let rgb = Color32::from_rgb;
    let (plain, dark, light) = match accent {
        Accent::Blue => (
            rgb(47, 156, 196),
            (rgb(0, 92, 128), rgb(213, 241, 255)),
            (rgb(178, 222, 240), rgb(0, 60, 86)),
        ),
        Accent::Green => (
            rgb(76, 175, 110),
            (rgb(22, 98, 56), rgb(214, 250, 226)),
            (rgb(186, 230, 200), rgb(10, 70, 34)),
        ),
        Accent::Orange => (
            rgb(224, 140, 50),
            (rgb(140, 78, 12), rgb(255, 236, 214)),
            (rgb(248, 214, 172), rgb(98, 50, 0)),
        ),
        Accent::Red => (
            rgb(214, 84, 84),
            (rgb(138, 38, 44), rgb(255, 222, 222)),
            (rgb(246, 196, 196), rgb(110, 16, 22)),
        ),
        Accent::Purple => (
            rgb(146, 110, 214),
            (rgb(84, 56, 148), rgb(236, 226, 255)),
            (rgb(218, 204, 246), rgb(58, 28, 112)),
        ),
        Accent::Gray => (
            rgb(150, 150, 150),
            (rgb(84, 84, 84), rgb(240, 240, 240)),
            (rgb(205, 205, 205), rgb(30, 30, 30)),
        ),
    };
    Colors { plain, dark, light }
}

/// The colour that stands for `accent`.
pub fn sample(accent: Accent) -> Color32 {
    colors(accent).plain
}

/// Gives the window the suite's fonts, and its look as the user chose it.
pub fn apply(ctx: &Context, prefs: &Prefs) {
    ctx.set_fonts(fonts());
    change(ctx, prefs);
}

/// Changes the look to what the user chose.
pub fn change(ctx: &Context, prefs: &Prefs) {
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |s| set_style(s, theme, prefs));
    }
    ctx.set_theme(match prefs.mode {
        Mode::Dark => ThemePreference::Dark,
        Mode::Light => ThemePreference::Light,
        Mode::System => ThemePreference::System,
    });
}

/// The filled part of progress bars.
pub fn progress(ui: &Ui) -> Color32 {
    ui.visuals().hyperlink_color
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // egui's own fonts stay behind Inter for signs that it lacks.
    let rest = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let medium: &[u8] = include_bytes!("../assets/fonts/Inter-Medium.otf");
    let semibold: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.otf");
    for (family, name, bytes) in [
        (FontFamily::Proportional, "inter", medium),
        (FontFamily::Name(SEMIBOLD.into()), SEMIBOLD, semibold),
    ] {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), data);
        let mut list = vec![name.to_owned()];
        list.extend(rest.iter().cloned());
        fonts.families.insert(family, list);
    }
    fonts
}

fn set_style(style: &mut Style, theme: Theme, prefs: &Prefs) {
    let dark = theme == Theme::Dark;
    let gray =
        |on_dark: u8, on_light: u8| Color32::from_gray(if dark { on_dark } else { on_light });
    let v = &mut style.visuals;
    v.panel_fill = gray(27, 252);
    v.window_fill = gray(33, 252);
    v.window_stroke = Stroke::new(1.0, gray(62, 200));
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.extreme_bg_color = gray(16, 236);
    v.faint_bg_color = gray(31, 244);
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 130 } else { 50 }),
    };
    v.window_shadow = v.popup_shadow;
    let colors = colors(prefs.accent);
    let (fill, text) = if dark { colors.dark } else { colors.light };
    v.selection.bg_fill = fill;
    v.selection.stroke = Stroke::new(1.0, text);
    v.hyperlink_color = colors.plain;
    let w = &mut v.widgets;
    for (state, fill, text) in [
        (&mut w.noninteractive, gray(27, 252), gray(200, 50)),
        (&mut w.inactive, gray(43, 232), gray(222, 40)),
        (&mut w.hovered, gray(58, 218), gray(255, 0)),
        (&mut w.active, gray(70, 205), gray(255, 0)),
        (&mut w.open, gray(52, 222), gray(255, 0)),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = CornerRadius::ZERO;
        state.expansion = 0.0;
    }
    // Lines between things.
    w.noninteractive.bg_stroke = Stroke::new(1.0, gray(44, 218));
    let s = &mut style.spacing;
    s.item_spacing = vec2(6.0, 5.0);
    s.button_padding = vec2(8.0, 3.0);
    s.interact_size.y = 22.0;
    for (text, size) in [
        (TextStyle::Small, 10.5),
        (TextStyle::Body, 12.5),
        (TextStyle::Button, 12.5),
        (TextStyle::Heading, 17.0),
    ] {
        let family = if text == TextStyle::Heading {
            FontFamily::Name(SEMIBOLD.into())
        } else {
            FontFamily::Proportional
        };
        style
            .text_styles
            .insert(text, FontId::new(size * prefs.text.factor(), family));
    }
}

/// `text` as the title of an area.
pub fn title(ui: &Ui, text: &str) -> RichText {
    let heading = TextStyle::Heading.resolve(ui.style());
    RichText::new(text)
        .size(heading.size * 0.76)
        .family(heading.family)
        .strong()
}

/// Shows the button for what the user most likely wants: in the colour of selected things.
/// Like other buttons it stands out more under the mouse and with the Tab key.
pub fn main_button(ui: &mut Ui, enabled: bool, text: &str) -> Response {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        let (fill, text_color) = (v.selection.bg_fill, v.selection.stroke.color);
        let w = &mut v.widgets;
        for (state, change) in [
            (&mut w.noninteractive, 0.0),
            (&mut w.inactive, 0.0),
            (&mut w.hovered, 0.15),
            (&mut w.active, 0.3),
        ] {
            state.weak_bg_fill = fill.lerp_to_gamma(text_color, change);
            state.fg_stroke.color = text_color;
        }
        ui.add_enabled(enabled, Button::new(tr(text)))
    })
    .inner
}

/// Marks on top of other things: white on dark, black in the light look.
pub fn mark(dark: bool, alpha: u8) -> Color32 {
    if dark {
        Color32::from_white_alpha(alpha)
    } else {
        Color32::from_black_alpha(alpha)
    }
}

/// The frame of an area: a flat box with a thin gap to its neighbours.
pub fn area(style: &Style) -> Frame {
    Frame::new()
        .fill(style.visuals.panel_fill)
        .inner_margin(Margin::symmetric(10, 8))
}

/// The frame of what lies directly on the background.
pub fn background(style: &Style) -> Frame {
    let gray = if style.visuals.dark_mode { 12 } else { 222 };
    Frame::new()
        .fill(Color32::from_gray(gray))
        .inner_margin(Margin::symmetric(6, 4))
}
