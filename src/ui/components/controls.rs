//! Hand-painted controls that give PULSE its own visual language instead of
//! egui's default widget look.

use crate::theme::{self, Palette};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
    DangerGhost,
}

/// A compact, rounded button. Width is measured from the label so buttons do
/// not jump around when their text changes (settings toggles, dialogs).
pub fn button(ui: &mut Ui, text: &str, kind: ButtonKind, palette: Palette) -> Response {
    let font = theme::sans(13.0);
    let text_width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), palette.text_primary)
        .size()
        .x;
    let height = 32.0;
    let width = (text_width + 26.0).max(64.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);

    let hovered = response.hovered();
    let (fill, stroke_color, text_color) = match kind {
        ButtonKind::Primary => (
            if hovered {
                palette.accent
            } else {
                palette.accent_soft(220)
            },
            palette.accent,
            if hovered {
                palette.on_accent
            } else {
                palette.accent
            },
        ),
        ButtonKind::Secondary => (
            if hovered {
                palette.surface_hover
            } else {
                palette.field
            },
            palette.border_for(hovered, false),
            palette.text_primary,
        ),
        ButtonKind::Ghost => (
            if hovered {
                palette.surface_hover
            } else {
                Color32::TRANSPARENT
            },
            Color32::TRANSPARENT,
            if hovered {
                palette.text_primary
            } else {
                palette.text_secondary
            },
        ),
        ButtonKind::Danger => (
            if hovered {
                palette.danger
            } else {
                palette.danger.gamma_multiply(0.22)
            },
            palette.danger,
            if hovered {
                Color32::WHITE
            } else {
                palette.danger
            },
        ),
        ButtonKind::DangerGhost => (
            if hovered {
                palette.danger.gamma_multiply(0.18)
            } else {
                Color32::TRANSPARENT
            },
            Color32::TRANSPARENT,
            palette.danger,
        ),
    };

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), fill);
    if kind == ButtonKind::Primary && !hovered {
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, palette.accent.gamma_multiply(0.55)),
            StrokeKind::Inside,
        );
    } else if !matches!(kind, ButtonKind::Ghost | ButtonKind::DangerGhost) {
        painter.rect_stroke(
            rect,
            CornerRadius::same(9),
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
    let galley = painter.layout_no_wrap(text.to_owned(), font, text_color);
    let pos = rect.center() - galley.size() / 2.0;
    painter.galley(pos, galley, text_color);
    response
}

pub fn pill(ui: &mut Ui, text: &str, text_color: Color32, fill: Color32) -> Response {
    let font = theme::sans(11.0);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), text_color)
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width + 16.0, 21.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(7), fill);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, text_color);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, text_color);
    response
}

/// A thin progress track. Used for memory / filesystem breakdowns.
pub fn progress_bar(ui: &mut Ui, fraction: f32, color: Color32, track: Color32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), track);
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if fraction > 0.0 {
        let filled =
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
        painter.rect_filled(filled, CornerRadius::same(3), color);
    }
}

/// iOS-style switch. Clicking toggles the value and the knob animates.
pub fn toggle(ui: &mut Ui, value: &mut bool, palette: Palette) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(38.0, 22.0), Sense::click());
    response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let on = ui.ctx().animate_bool(response.id, *value);
    let track = lerp_color(palette.border_strong, palette.accent, on);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(11), track);
    let knob_radius = 8.0;
    let x = ui.ctx().animate_value_with_time(
        response.id.with("knob"),
        if *value {
            rect.right() - 11.0
        } else {
            rect.left() + 11.0
        },
        0.1,
    );
    let knob = palette
        .background
        .lerp_to_gamma(Color32::WHITE, if *value { 0.92 } else { 0.75 });
    painter.circle_filled(Pos2::new(x, rect.center().y), knob_radius, knob);
    response
}

/// Segmented control for settings (theme, interval, temperature unit).
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    id_source: &str,
    options: &[(T, &str)],
    selected: T,
    palette: Palette,
) -> Option<T> {
    let font = FontId::proportional(12.5);
    let mut widths = Vec::with_capacity(options.len());
    for (_, label) in options {
        let width = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), font.clone(), palette.text_primary)
            .size()
            .x;
        widths.push((width + 26.0).max(58.0));
    }
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 32.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), palette.field);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );

    let mut clicked = None;
    let mut x = rect.left() + 3.0;
    for (index, (value, label)) in options.iter().enumerate() {
        let width = widths[index];
        let segment = Rect::from_min_size(Pos2::new(x, rect.top() + 3.0), Vec2::new(width, 26.0));
        let response = ui.interact(segment, Id::new((id_source, index)), Sense::click());
        let is_selected = *value == selected;
        if response.hovered() && !is_selected {
            ui.painter()
                .rect_filled(segment, CornerRadius::same(7), palette.surface_hover);
        }
        if is_selected {
            ui.painter()
                .rect_filled(segment, CornerRadius::same(7), palette.surface);
            ui.painter().rect_stroke(
                segment,
                CornerRadius::same(7),
                Stroke::new(1.0_f32, palette.border_strong),
                StrokeKind::Inside,
            );
        }
        let color = if is_selected {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        let galley = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), font.clone(), color);
        ui.painter()
            .galley(segment.center() - galley.size() / 2.0, galley, color);
        if response.clicked() && !is_selected {
            clicked = Some(*value);
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        x += width;
    }
    clicked
}

/// Circular accent swatch with a ring when selected.
pub fn swatch(ui: &mut Ui, color: Color32, selected: bool, palette: Palette) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let center = rect.center();
    if selected {
        ui.painter().circle_stroke(
            center,
            14.0,
            Stroke::new(1.4_f32, palette.text_primary.gamma_multiply(0.9)),
        );
    }
    ui.painter().circle_filled(center, 9.5, color);
    if selected {
        ui.painter().circle_filled(center, 3.0, palette.background);
    }
    response
}

pub fn keycap(ui: &mut Ui, text: &str, palette: Palette) {
    let font = theme::mono(10.5);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), palette.text_secondary)
        .size()
        .x;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width + 12.0, 21.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(5), palette.field);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, palette.text_secondary);
    ui.painter().galley(
        rect.center() - galley.size() / 2.0,
        galley,
        palette.text_secondary,
    );
}

/// Paint a centered uppercase label at a fixed position (used inside cards).
pub fn paint_text(
    ui: &Ui,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    ui.painter().text(pos, align, text, font, color)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}
