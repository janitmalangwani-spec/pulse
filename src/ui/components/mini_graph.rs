//! Bounded sparklines painted directly into cards.
//!
//! These are intentionally not interactive: the cards themselves are the
//! click target, and the expanded view uses a full `egui_plot` chart.

use crate::theme::Palette;
use egui::epaint::{Mesh, Vertex};
use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::collections::VecDeque;

pub fn paint_area_graph(
    ui: &Ui,
    rect: Rect,
    series: &VecDeque<f64>,
    max_value: f64,
    accent: Color32,
    palette: Palette,
) {
    let painter = ui.painter();
    // Hairline baseline so an empty graph still reads as a graph.
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom() - 0.5),
            Pos2::new(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.8)),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.35)),
    );

    if series.is_empty() {
        return;
    }

    let points = normalized_points(rect, series, max_value);
    if points.len() >= 2 {
        let mut mesh = Mesh::default();
        let top_color = accent.gamma_multiply(0.22);
        let bottom_color = accent.gamma_multiply(0.0);
        for point in &points {
            mesh.vertices.push(Vertex {
                pos: *point,
                uv: egui::Pos2::ZERO,
                color: top_color,
            });
            mesh.vertices.push(Vertex {
                pos: Pos2::new(point.x, rect.bottom()),
                uv: egui::Pos2::ZERO,
                color: bottom_color,
            });
        }
        for index in 0..points.len() - 1 {
            let top = (index * 2) as u32;
            let bottom = (index * 2 + 1) as u32;
            let next_top = ((index + 1) * 2) as u32;
            let next_bottom = ((index + 1) * 2 + 1) as u32;
            mesh.indices.extend_from_slice(&[top, bottom, next_top]);
            mesh.indices
                .extend_from_slice(&[bottom, next_bottom, next_top]);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(points.clone(), Stroke::new(1.7_f32, accent)));
    }

    if let Some(last) = points.last() {
        painter.circle_filled(*last, 5.0, accent.gamma_multiply(0.16));
        painter.circle_filled(*last, 2.2, accent);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint_dual_line_graph(
    ui: &Ui,
    rect: Rect,
    download: &VecDeque<f64>,
    upload: &VecDeque<f64>,
    max_value: f64,
    accent: Color32,
    secondary: Color32,
    palette: Palette,
) {
    let painter = ui.painter();
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom() - 0.5),
            Pos2::new(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.8)),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, palette.border.gamma_multiply(0.35)),
    );

    // Upload is drawn first so download stays visually dominant.
    if upload.len() >= 2 {
        let points = normalized_points(rect, upload, max_value);
        painter.add(Shape::line(points, Stroke::new(1.4_f32, secondary)));
    }
    if download.len() >= 2 {
        let points = normalized_points(rect, download, max_value);
        let mut mesh = Mesh::default();
        for point in &points {
            mesh.vertices.push(Vertex {
                pos: *point,
                uv: Pos2::ZERO,
                color: accent.gamma_multiply(0.18),
            });
            mesh.vertices.push(Vertex {
                pos: Pos2::new(point.x, rect.bottom()),
                uv: Pos2::ZERO,
                color: accent.gamma_multiply(0.0),
            });
        }
        for index in 0..points.len() - 1 {
            let top = (index * 2) as u32;
            let bottom = (index * 2 + 1) as u32;
            let next_top = ((index + 1) * 2) as u32;
            let next_bottom = ((index + 1) * 2 + 1) as u32;
            mesh.indices.extend_from_slice(&[top, bottom, next_top]);
            mesh.indices
                .extend_from_slice(&[bottom, next_bottom, next_top]);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(points, Stroke::new(1.7_f32, accent)));
    }

    if let Some(last) = normalized_points(rect, download, max_value).last() {
        painter.circle_filled(*last, 2.2, accent);
    }
}

/// A compact mini bar chart used for per-core utilisation in the detail sheet.
pub fn paint_core_bar(ui: &Ui, rect: Rect, percent: f64, accent: Color32, palette: Palette) {
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), palette.field);
    let fraction = (percent / 100.0).clamp(0.0, 1.0) as f32;
    if fraction > 0.0 {
        let filled =
            Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
        painter.rect_filled(filled, CornerRadius::same(3), accent);
    }
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
}

fn normalized_points(rect: Rect, series: &VecDeque<f64>, max_value: f64) -> Vec<Pos2> {
    if series.is_empty() {
        return Vec::new();
    }
    let max = if max_value.is_finite() && max_value > 0.0 {
        max_value
    } else {
        1.0
    };
    let count = series.len();
    let denominator = count.saturating_sub(1).max(1) as f32;
    series
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let x = if count == 1 {
                rect.right() - 1.0
            } else {
                rect.left() + rect.width() * (index as f32 / denominator)
            };
            let normalized = ((*value).clamp(0.0, max) / max) as f32;
            Pos2::new(x, rect.bottom() - normalized * rect.height())
        })
        .collect()
}
