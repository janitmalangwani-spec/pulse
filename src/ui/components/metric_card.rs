//! The four headline metric cards on the Overview screen.

use crate::theme::{self, space, Palette};
use crate::ui::components::{mini_graph, typography::elide};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Accent,
    Danger,
    Neutral,
}

pub struct CardData<'a> {
    pub title: &'a str,
    pub value: String,
    pub unit: String,
    pub detail: String,
    pub footer: String,
    pub badge: Option<(String, BadgeTone)>,
    pub series: &'a VecDeque<f64>,
    pub secondary_series: Option<&'a VecDeque<f64>>,
    pub max_value: f64,
    pub show_graphs: bool,
    pub has_data: bool,
    pub unavailable_reason: Option<&'a str>,
}

pub struct CardResponse {
    pub response: Response,
    pub activated: bool,
}

pub fn metric_card(ui: &mut Ui, palette: Palette, width: f32, data: CardData<'_>) -> CardResponse {
    let height = if data.show_graphs { 208.0 } else { 154.0 };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            }));

    let hover = ui.ctx().animate_bool(response.id, response.hovered());

    // A subtle lift + accent glow turns the card into a tactile glass surface.
    let visual_rect = rect.translate(Vec2::new(0.0, -2.5 * hover));
    let painter = ui.painter();
    if hover > 0.01 {
        painter.rect_stroke(
            visual_rect.expand(1.0 + hover * 2.0),
            CornerRadius::same(space::CARD_RADIUS + 1),
            Stroke::new(2.0_f32, palette.accent_soft((hover * 22.0) as u8)),
            StrokeKind::Inside,
        );
    }
    painter.rect_filled(
        visual_rect,
        CornerRadius::same(space::CARD_RADIUS),
        palette.glass_fill,
    );
    if hover > 0.01 {
        painter.rect_filled(
            visual_rect,
            CornerRadius::same(space::CARD_RADIUS),
            palette.accent_soft((hover * 9.0) as u8),
        );
    }
    painter.rect_stroke(
        visual_rect,
        CornerRadius::same(space::CARD_RADIUS),
        Stroke::new(
            1.0_f32,
            crate::ui::mix_color(palette.glass_border, palette.accent, hover * 0.45),
        ),
        StrokeKind::Inside,
    );
    // Top glass highlight, brightened on hover.
    painter.line_segment(
        [
            Pos2::new(visual_rect.left() + 18.0, visual_rect.top() + 1.0),
            Pos2::new(visual_rect.right() - 18.0, visual_rect.top() + 1.0),
        ],
        Stroke::new(1.0_f32, palette.accent_soft((hover * 46.0) as u8)),
    );
    if hover > 0.01 {
        // Accent edge on the left, like light catching a glass bevel.
        painter.line_segment(
            [
                Pos2::new(visual_rect.left() + 0.5, visual_rect.top() + 22.0),
                Pos2::new(visual_rect.left() + 0.5, visual_rect.bottom() - 22.0),
            ],
            Stroke::new(1.2_f32, palette.accent_soft((hover * 90.0) as u8)),
        );
    }

    let inner = visual_rect.shrink(space::CARD_PAD);
    // Accent dot + eyebrow label.
    painter.circle_filled(
        Pos2::new(inner.left() + 2.0, inner.top() + 5.0),
        2.5,
        palette.accent,
    );
    painter.text(
        Pos2::new(inner.left() + 10.0, inner.top()),
        Align2::LEFT_TOP,
        data.title.to_uppercase(),
        theme::display(10.5),
        palette.text_tertiary,
    );

    if let Some((badge, tone)) = &data.badge {
        paint_badge(ui, inner, badge, *tone, palette);
    }

    let value_top = inner.top() + 32.0;
    let value_galley = painter.layout_no_wrap(
        data.value.clone(),
        theme::display(43.0),
        palette.text_primary,
    );
    let value_size = value_galley.size();
    painter.galley(
        Pos2::new(inner.left(), value_top),
        value_galley,
        palette.text_primary,
    );
    if !data.unit.is_empty() {
        let unit_galley = painter.layout_no_wrap(
            data.unit.clone(),
            theme::display(15.0),
            palette.text_tertiary,
        );
        let unit_y = value_top + value_size.y - unit_galley.size().y - 4.0;
        painter.galley(
            Pos2::new(inner.left() + value_size.x + 6.0, unit_y),
            unit_galley,
            palette.text_tertiary,
        );
    }

    let detail_top = value_top + value_size.y + 1.0;
    if let Some(reason) = data.unavailable_reason {
        painter.text(
            Pos2::new(inner.left(), detail_top),
            Align2::LEFT_TOP,
            reason,
            theme::sans(12.0),
            palette.text_tertiary,
        );
    } else if !data.has_data {
        painter.text(
            Pos2::new(inner.left(), detail_top),
            Align2::LEFT_TOP,
            "Waiting for the first sample…",
            theme::sans(12.0),
            palette.text_tertiary,
        );
    } else {
        painter.text(
            Pos2::new(inner.left(), detail_top),
            Align2::LEFT_TOP,
            elide(ui, &data.detail, theme::sans(12.5), inner.width()),
            theme::sans(12.5),
            palette.text_secondary,
        );
    }

    if data.show_graphs {
        let graph_rect = Rect::from_min_max(
            Pos2::new(inner.left(), inner.bottom() - 64.0),
            Pos2::new(inner.right(), inner.bottom() - 22.0),
        );
        if data.has_data {
            if let Some(secondary) = data.secondary_series {
                mini_graph::paint_dual_line_graph(
                    ui,
                    graph_rect,
                    data.series,
                    secondary,
                    data.max_value,
                    palette.accent,
                    palette.graph_secondary,
                    palette,
                );
            } else {
                mini_graph::paint_area_graph(
                    ui,
                    graph_rect,
                    data.series,
                    data.max_value,
                    palette.accent,
                    palette,
                );
            }
        } else {
            ui.painter().line_segment(
                [
                    Pos2::new(graph_rect.left(), graph_rect.bottom() - 0.5),
                    Pos2::new(graph_rect.right(), graph_rect.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, palette.border),
            );
        }
    }

    painter.text(
        Pos2::new(inner.left(), inner.bottom()),
        Align2::LEFT_BOTTOM,
        elide(ui, &data.footer, theme::sans(11.0), inner.width() - 70.0),
        theme::sans(11.0),
        palette.text_tertiary,
    );
    if hover > 0.01 {
        let color = palette.accent.gamma_multiply(hover);
        painter.text(
            Pos2::new(inner.right(), inner.bottom()),
            Align2::RIGHT_BOTTOM,
            "View details  →",
            theme::sans(11.0),
            color,
        );
    }

    CardResponse {
        response,
        activated,
    }
}

fn paint_badge(ui: &Ui, inner: Rect, text: &str, tone: BadgeTone, palette: Palette) {
    let font = theme::sans(10.8);
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), palette.text_primary);
    let size = galley.size();
    let width = size.x + 14.0;
    let height = 20.0;
    let rect = Rect::from_min_size(
        Pos2::new(inner.right() - width, inner.top() - 3.0),
        Vec2::new(width, height),
    );
    let (fill, text_color) = match tone {
        BadgeTone::Accent => (palette.accent_soft(26), palette.accent),
        BadgeTone::Danger => (palette.danger.gamma_multiply(0.16), palette.danger),
        BadgeTone::Neutral => (palette.surface_hover, palette.text_secondary),
    };
    painter.rect_filled(rect, CornerRadius::same(7), fill);
    let galley = painter.layout_no_wrap(text.to_owned(), font, text_color);
    painter.galley(rect.center() - galley.size() / 2.0, galley, text_color);
}

/// Re-exported for callers that only need the shared accent/neutral colors.
pub fn badge_color(tone: BadgeTone, palette: Palette) -> Color32 {
    match tone {
        BadgeTone::Accent => palette.accent,
        BadgeTone::Danger => palette.danger,
        BadgeTone::Neutral => palette.text_secondary,
    }
}
