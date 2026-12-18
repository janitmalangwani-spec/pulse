//! Primary navigation pills used in the top bar.

use crate::app::Screen;
use crate::theme::{self, Palette};
use egui::{CornerRadius, CursorIcon, Pos2, Sense, Stroke, StrokeKind, Ui, Vec2};

pub fn top_nav(ui: &mut Ui, current: Screen, palette: Palette) -> Option<Screen> {
    let mut selected = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        for screen in Screen::ALL {
            let width = nav_width(ui, screen.label(), palette);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            let active = screen == current;
            let active_t = ui
                .ctx()
                .animate_bool(egui::Id::new(("pulse-top-nav", screen.label())), active);
            let hover_t = ui
                .ctx()
                .animate_bool(response.id.with("hover"), response.hovered());
            let fill_alpha = (active_t * 24.0).round() as u8;
            if fill_alpha > 0 {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(9),
                    palette.accent_soft(fill_alpha),
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(9),
                    Stroke::new(1.0_f32, palette.accent_soft((active_t * 90.0) as u8)),
                    StrokeKind::Inside,
                );
            }
            if !active && response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(9), palette.surface_hover);
            }

            let base = crate::ui::mix_color(palette.text_secondary, palette.text_primary, hover_t);
            let color = crate::ui::mix_color(base, palette.accent, active_t);
            let galley =
                ui.painter()
                    .layout_no_wrap(screen.label().to_owned(), theme::sans(13.0), color);
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, color);

            if response.clicked() {
                selected = Some(screen);
            }
            let _ = response.on_hover_text(format!("{}  ({})", screen.label(), screen.shortcut()));
        }
    });
    selected
}

/// Equal-width navigation tabs used in the phone top bar (second row).
pub fn compact_nav(ui: &mut Ui, current: Screen, palette: Palette) -> Option<Screen> {
    const PAD: f32 = 12.0;
    const GAP: f32 = 6.0;
    const HEIGHT: f32 = 38.0;
    let mut selected = None;
    let available = ui.available_width();
    let pill_width = ((available - PAD * 2.0 - GAP * 2.0) / 3.0).max(72.0);

    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.add_space(PAD);
        for screen in Screen::ALL {
            let active = screen == current;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(pill_width, HEIGHT), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            let active_t = ui
                .ctx()
                .animate_bool(egui::Id::new(("pulse-compact-nav", screen.label())), active);
            let hover_t = ui
                .ctx()
                .animate_bool(response.id.with("hover"), response.hovered());
            let fill_alpha = (active_t * 26.0).round() as u8;
            if fill_alpha > 0 {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(10),
                    palette.accent_soft(fill_alpha),
                );
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, palette.accent_soft((active_t * 80.0) as u8)),
                    StrokeKind::Inside,
                );
            }
            if !active && response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(10), palette.surface_hover);
            }
            let base = crate::ui::mix_color(palette.text_secondary, palette.text_primary, hover_t);
            let color = crate::ui::mix_color(base, palette.accent, active_t);
            let galley =
                ui.painter()
                    .layout_no_wrap(screen.label().to_owned(), theme::sans(12.5), color);
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, color);
            if response.clicked() {
                selected = Some(screen);
            }
        }
    });
    selected
}

fn nav_width(ui: &Ui, text: &str, palette: Palette) -> f32 {
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::sans(13.0), palette.text_primary)
        .size()
        .x;
    (width + 30.0).max(82.0)
}

/// Small painted gear/equaliser button used at the right edge of the top bar.
pub fn settings_button(ui: &mut Ui, palette: Palette) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(34.0, 34.0), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(9), palette.surface_hover);
    }
    let center = rect.center();
    let color = if response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    let painter = ui.painter();
    for (index, offset) in [-5.0_f32, 0.0, 5.0].iter().enumerate() {
        let y = center.y + offset;
        painter.line_segment(
            [Pos2::new(center.x - 7.0, y), Pos2::new(center.x + 7.0, y)],
            Stroke::new(1.3_f32, color),
        );
        let knob_x = match index {
            0 => center.x - 2.0,
            1 => center.x + 3.0,
            _ => center.x - 4.0,
        };
        painter.circle_filled(Pos2::new(knob_x, y), 2.1, color);
    }
    let clicked = response.clicked();
    let _ = response.on_hover_text("Settings  (Ctrl+,)");
    clicked
}

/// Status light + refresh cadence. Painted as one compact group.
pub fn live_indicator(ui: &mut Ui, palette: Palette, age_seconds: Option<f64>, interval: f64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(98.0, 24.0), Sense::hover());
    let painter = ui.painter();
    let color = if age_seconds.is_some() {
        palette.accent
    } else {
        palette.text_tertiary
    };
    painter.circle_filled(Pos2::new(rect.left() + 4.0, rect.center().y), 3.0, color);
    let label = if age_seconds.is_some() {
        "LIVE"
    } else {
        "STARTING"
    };
    painter.text(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        theme::display(9.5),
        color,
    );
    let detail = format!("{interval:.0}s");
    painter.text(
        Pos2::new(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        detail,
        theme::mono(10.5),
        palette.text_tertiary,
    );
}
