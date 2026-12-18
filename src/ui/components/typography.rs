//! Small typographic helpers shared by every screen.
//!
//! Keeping text styling in one module is what prevents the UI from slowly
//! accumulating inconsistent font sizes and greys.

use crate::theme::{self, Palette};
use egui::{FontId, Response, RichText, Ui};

pub fn label(ui: &mut Ui, text: impl Into<String>, color: egui::Color32) -> Response {
    ui.label(RichText::new(text).font(theme::sans(13.5)).color(color))
}

pub fn body(ui: &mut Ui, text: impl Into<String>, palette: Palette) -> Response {
    ui.label(
        RichText::new(text)
            .font(theme::sans(13.5))
            .color(palette.text_secondary),
    )
}

pub fn muted(ui: &mut Ui, text: impl Into<String>, palette: Palette) -> Response {
    ui.label(
        RichText::new(text)
            .font(theme::sans(11.5))
            .color(palette.text_tertiary),
    )
}

pub fn eyebrow(ui: &mut Ui, text: impl Into<String>, color: egui::Color32) -> Response {
    ui.label(
        RichText::new(text.into().to_uppercase())
            .font(theme::display(10.5))
            .color(color),
    )
}

pub fn heading(ui: &mut Ui, text: impl Into<String>, color: egui::Color32) -> Response {
    ui.label(RichText::new(text).font(theme::display(17.0)).color(color))
}

pub fn title(ui: &mut Ui, text: impl Into<String>, color: egui::Color32) -> Response {
    ui.label(RichText::new(text).font(theme::display(31.0)).color(color))
}

pub fn display(ui: &mut Ui, text: impl Into<String>, size: f32, color: egui::Color32) -> Response {
    ui.label(RichText::new(text).font(theme::display(size)).color(color))
}

pub fn mono(ui: &mut Ui, text: impl Into<String>, size: f32, color: egui::Color32) -> Response {
    ui.label(
        RichText::new(text)
            .font(FontId::monospace(size))
            .color(color),
    )
}

/// One line of "label ............ value" used in information cards.
pub fn stat_row(ui: &mut Ui, label_text: &str, value_text: &str, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label_text)
                .font(theme::sans(12.5))
                .color(palette.text_tertiary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value_text)
                    .font(theme::sans(13.0))
                    .color(palette.text_primary),
            );
        });
    });
}

/// Page title + subtitle block used at the top of each of the three screens.
pub fn page_header(ui: &mut Ui, palette: Palette, title_text: &str, subtitle_text: &str) {
    title(ui, title_text, palette.text_primary);
    ui.add_space(4.0);
    label(ui, subtitle_text, palette.text_secondary);
}

/// Shorten text with an ellipsis so it can never bleed out of a card.
pub fn elide(ui: &Ui, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let measure = |candidate: &str| {
        ui.painter()
            .layout_no_wrap(candidate.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
    };
    if measure(text) <= max_width {
        return text.to_owned();
    }
    let ellipsis = '…';
    let mut truncated: Vec<char> = text.chars().collect();
    while !truncated.is_empty() {
        truncated.pop();
        let candidate: String = truncated.iter().collect::<String>() + &ellipsis.to_string();
        if measure(&candidate) <= max_width {
            return candidate;
        }
    }
    ellipsis.to_string()
}
