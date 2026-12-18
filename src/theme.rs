//! PULSE design system.
//!
//! The visual language is intentionally restrained: near-black surfaces,
//! hairline borders, quiet secondary text and a single signal accent. All
//! colours and type choices live here so the rest of the UI stays consistent.

use egui::epaint::Shadow;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Style,
    TextStyle, Visuals,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const SANS: &str = "Pulse Sans";
pub const DISPLAY: &str = "Pulse Display";
pub const MONO: &str = "Pulse Mono";

/// Restrained accent choices. `Signal` is the PULSE default: a cool
/// chartreuse that reads as live data without becoming decoration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccentColor {
    #[default]
    Signal,
    Ice,
    Coral,
    Violet,
    Mono,
}

impl AccentColor {
    pub const ALL: [Self; 5] = [
        Self::Signal,
        Self::Ice,
        Self::Coral,
        Self::Violet,
        Self::Mono,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Signal => "Signal",
            Self::Ice => "Ice",
            Self::Coral => "Coral",
            Self::Violet => "Violet",
            Self::Mono => "Mono",
        }
    }

    pub fn color(self, dark: bool) -> Color32 {
        match (self, dark) {
            (Self::Signal, true) => Color32::from_rgb(200, 244, 90),
            (Self::Signal, false) => Color32::from_rgb(77, 107, 0),
            (Self::Ice, true) => Color32::from_rgb(126, 200, 255),
            (Self::Ice, false) => Color32::from_rgb(13, 100, 176),
            (Self::Coral, true) => Color32::from_rgb(255, 145, 112),
            (Self::Coral, false) => Color32::from_rgb(190, 68, 28),
            (Self::Violet, true) => Color32::from_rgb(190, 168, 255),
            (Self::Violet, false) => Color32::from_rgb(101, 71, 199),
            (Self::Mono, true) => Color32::from_rgb(232, 235, 240),
            (Self::Mono, false) => Color32::from_rgb(40, 45, 54),
        }
    }
}

/// Reusable spacing / sizing tokens. Keeping these in one place is what makes
/// cards and pages feel like one product rather than a collection of widgets.
pub mod space {
    pub const PAGE_X: f32 = 32.0;
    pub const PAGE_TOP: f32 = 22.0;
    pub const PAGE_BOTTOM: f32 = 28.0;
    pub const CONTENT_MAX: f32 = 1240.0;
    pub const NAV_H: f32 = 64.0;
    pub const CARD_RADIUS: u8 = 16;
    pub const FIELD_RADIUS: u8 = 10;
    pub const CARD_PAD: f32 = 22.0;
    pub const CARD_GAP: f32 = 16.0;
    pub const ROW_H: f32 = 42.0;
    pub const SECTION_GAP: f32 = 20.0;
    pub const ITEM_GAP: f32 = 10.0;
    pub const MINI_GRAPH_H: f32 = 54.0;
    pub const MODAL_RADIUS: u8 = 20;
    pub const CARD_MIN_W: f32 = 342.0;
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub background_soft: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_elevated: Color32,
    pub field: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub graph_secondary: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub danger: Color32,
    pub dim: Color32,
    pub glass_fill: Color32,
    pub glass_border: Color32,
    pub glass_highlight: Color32,
}

impl Palette {
    pub fn for_accent(dark: bool, accent: AccentColor) -> Self {
        if dark {
            Self {
                dark,
                background: Color32::from_rgb(8, 9, 10),
                background_soft: Color32::from_rgb(11, 13, 15),
                surface: Color32::from_rgb(17, 19, 22),
                surface_hover: Color32::from_rgb(22, 25, 29),
                surface_elevated: Color32::from_rgb(19, 22, 26),
                field: Color32::from_rgb(12, 14, 17),
                border: Color32::from_rgb(34, 38, 44),
                border_strong: Color32::from_rgb(50, 56, 65),
                text_primary: Color32::from_rgb(244, 246, 248),
                text_secondary: Color32::from_rgb(151, 158, 170),
                text_tertiary: Color32::from_rgb(95, 103, 116),
                accent: accent.color(true),
                on_accent: Color32::from_rgb(8, 9, 10),
                graph_secondary: Color32::from_rgb(124, 139, 162),
                success: Color32::from_rgb(122, 214, 153),
                warning: Color32::from_rgb(245, 181, 85),
                danger: Color32::from_rgb(255, 101, 113),
                dim: Color32::from_black_alpha(178),
                glass_fill: Color32::from_rgba_unmultiplied(17, 19, 22, 150),
                glass_border: Color32::from_rgba_unmultiplied(50, 56, 65, 90),
                glass_highlight: Color32::from_rgba_unmultiplied(200, 244, 90, 22),
            }
        } else {
            Self {
                dark,
                background: Color32::from_rgb(243, 245, 247),
                background_soft: Color32::from_rgb(237, 240, 243),
                surface: Color32::from_rgb(255, 255, 255),
                surface_hover: Color32::from_rgb(249, 250, 252),
                surface_elevated: Color32::from_rgb(255, 255, 255),
                field: Color32::from_rgb(237, 240, 244),
                border: Color32::from_rgb(222, 227, 233),
                border_strong: Color32::from_rgb(197, 204, 214),
                text_primary: Color32::from_rgb(15, 18, 22),
                text_secondary: Color32::from_rgb(87, 96, 110),
                text_tertiary: Color32::from_rgb(132, 141, 155),
                accent: accent.color(false),
                on_accent: Color32::from_rgb(255, 255, 255),
                graph_secondary: Color32::from_rgb(113, 129, 149),
                success: Color32::from_rgb(23, 140, 75),
                warning: Color32::from_rgb(188, 112, 9),
                danger: Color32::from_rgb(206, 52, 68),
                dim: Color32::from_black_alpha(92),
                glass_fill: Color32::from_rgba_unmultiplied(255, 255, 255, 170),
                glass_border: Color32::from_rgba_unmultiplied(197, 204, 214, 110),
                glass_highlight: Color32::from_rgba_unmultiplied(77, 107, 0, 18),
            }
        }
    }

    pub fn accent_soft(self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), alpha)
    }

    pub fn with_alpha(self, color: Color32, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
    }

    pub fn border_for(self, hovered: bool, focused: bool) -> Color32 {
        if focused {
            self.accent
        } else if hovered {
            self.accent_soft(120)
        } else {
            self.border
        }
    }
}

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(DISPLAY.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Load bundled iA Writer typefaces. Quattro carries the UI; its bold face is
/// exposed as a separate Display family so headings have real weight rather
/// than synthetic emphasis. Mono is used for numbers and IDs.
pub fn setup_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "pulse-sans".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/iAWriterQuattroS-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "pulse-sans-bold".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/iAWriterQuattroS-Bold.ttf"
        ))),
    );
    fonts.font_data.insert(
        "pulse-mono".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../assets/fonts/iAWriterMonoS-Regular.ttf"
        ))),
    );

    let default_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut proportional = vec!["pulse-sans".to_owned(), "pulse-sans-bold".to_owned()];
    proportional.extend(default_prop.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);

    let mut monospace = vec!["pulse-mono".to_owned()];
    monospace.extend(default_mono.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, monospace);

    let mut display_family = vec!["pulse-sans-bold".to_owned(), "pulse-sans".to_owned()];
    display_family.extend(default_prop);
    fonts
        .families
        .insert(FontFamily::Name(DISPLAY.into()), display_family);

    ctx.set_fonts(fonts);
}

fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    use TextStyle::*;
    [
        (Small, sans(11.5)),
        (Body, sans(14.0)),
        (Monospace, mono(13.0)),
        (Button, sans(13.5)),
        (Heading, display(26.0)),
        (Name("Eyebrow".into()), display(10.5)),
        (Name("Metric".into()), display(44.0)),
        (Name("Large".into()), display(24.0)),
    ]
    .into_iter()
    .collect()
}

/// Rebuild the global egui style for the current palette. Called once per
/// frame; it is cheap and ensures settings changes are reflected immediately.
pub fn apply_style(ctx: &Context, palette: Palette) {
    let mut style = Style::default();
    let mut visuals = if palette.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = palette.background;
    visuals.window_fill = palette.surface_elevated;
    visuals.extreme_bg_color = palette.field;
    visuals.text_edit_bg_color = Some(palette.field);
    visuals.faint_bg_color = palette.surface_hover;
    visuals.code_bg_color = palette.surface_hover;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.border_strong);
    visuals.window_corner_radius = CornerRadius::same(space::MODAL_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warning;
    visuals.error_fg_color = palette.danger;
    visuals.weak_text_color = Some(palette.text_secondary);
    visuals.selection.bg_fill = palette.accent_soft(58);
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow::NONE;

    let radius = CornerRadius::same(space::FIELD_RADIUS);
    visuals.widgets.noninteractive.bg_fill = palette.surface;
    visuals.widgets.noninteractive.weak_bg_fill = palette.surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text_secondary);
    visuals.widgets.noninteractive.corner_radius = radius;

    visuals.widgets.inactive.bg_fill = palette.surface_hover;
    visuals.widgets.inactive.weak_bg_fill = palette.surface_hover;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.inactive.corner_radius = radius;

    visuals.widgets.hovered.bg_fill = palette.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = palette.surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.border_strong);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.hovered.corner_radius = radius;

    visuals.widgets.active.bg_fill = palette.accent_soft(28);
    visuals.widgets.active.weak_bg_fill = palette.accent_soft(28);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.active.corner_radius = radius;

    visuals.widgets.open.bg_fill = palette.surface_hover;
    visuals.widgets.open.weak_bg_fill = palette.surface_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, palette.border_strong);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.open.corner_radius = radius;

    style.visuals = visuals;
    style.text_styles = text_styles();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 9.0);
    style.spacing.interact_size = egui::vec2(36.0, 32.0);
    style.spacing.slider_width = 190.0;
    style.spacing.combo_width = 180.0;
    style.spacing.text_edit_width = 280.0;
    style.spacing.tooltip_width = 320.0;
    style.animation_time = 0.08;
    ctx.set_style(style);
}

/// Draw the PULSE mark: a signal trace in a rounded accent square.
pub fn paint_logo(ui: &egui::Ui, rect: egui::Rect, palette: Palette) {
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(9),
        palette.accent_soft(if palette.dark { 28 } else { 22 }),
    );
    let stroke = Stroke::new(1.6_f32, palette.accent);
    let center_y = rect.center().y;
    let x0 = rect.left() + rect.width() * 0.18;
    let w = rect.width() * 0.64;
    let points = vec![
        egui::pos2(x0, center_y),
        egui::pos2(x0 + w * 0.25, center_y),
        egui::pos2(x0 + w * 0.38, center_y - rect.height() * 0.22),
        egui::pos2(x0 + w * 0.55, center_y + rect.height() * 0.24),
        egui::pos2(x0 + w * 0.70, center_y),
        egui::pos2(x0 + w, center_y),
    ];
    painter.add(egui::Shape::line(points, stroke));
}
