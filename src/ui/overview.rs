//! Overview screen: four headline cards over live, bounded sparklines.

use crate::app::{DetailView, PulseApp};
use crate::format::{
    format_bytes, format_bytes_precise, format_frequency, format_percent, format_temperature_short,
    format_uptime, split_bytes, split_rate,
};
use crate::metrics::MetricsSnapshot;
use crate::theme::{self, space, Palette};
use crate::ui::components::metric_card::{metric_card, BadgeTone, CardData};
use crate::ui::components::typography::elide;
use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardKind {
    Cpu,
    Memory,
    Storage,
    Network,
}

impl CardKind {
    fn detail(self) -> DetailView {
        match self {
            Self::Cpu => DetailView::Cpu,
            Self::Memory => DetailView::Memory,
            Self::Storage => DetailView::Storage,
            Self::Network => DetailView::Network,
        }
    }
}

pub fn show(app: &mut PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    let snapshot = app.snapshot.clone();
    let show_graphs = app.config.display.show_graphs;
    let use_celsius = app.config.temperature_celsius();

    let mut cards = Vec::with_capacity(4);
    if app.config.display.show_cpu_card {
        cards.push(CardKind::Cpu);
    }
    if app.config.display.show_memory_card {
        cards.push(CardKind::Memory);
    }
    if app.config.display.show_storage_card {
        cards.push(CardKind::Storage);
    }
    if app.config.display.show_network_card {
        cards.push(CardKind::Network);
    }

    if cards.is_empty() {
        crate::ui::page_frame(
            ui,
            palette,
            |ui| {
                crate::ui::components::page_header(
                    ui,
                    palette,
                    "Overview",
                    "All overview cards are hidden. Re-enable them in Settings.",
                );
            },
            |_ui| {},
        );
        return;
    }

    crate::ui::page_frame(
        ui,
        palette,
        |ui| {
            header(ui, palette, &snapshot);
        },
        |ui| {
            if cards.is_empty() {
                return;
            }
            let width = ui.available_width();
            let two_columns = width >= 760.0;
            let card_width = if two_columns {
                (width - space::CARD_GAP) / 2.0
            } else {
                width
            };

            let mut index = 0;
            while index < cards.len() {
                if two_columns && index + 1 < cards.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = space::CARD_GAP;
                        for kind in &cards[index..index + 2] {
                            let data = card_data(*kind, &snapshot, show_graphs, use_celsius);
                            let response = metric_card(ui, palette, card_width, data);
                            if response.activated {
                                app.open_detail(kind.detail());
                            }
                        }
                    });
                    index += 2;
                } else {
                    let kind = cards[index];
                    let data = card_data(kind, &snapshot, show_graphs, use_celsius);
                    let response = metric_card(ui, palette, width, data);
                    if response.activated {
                        app.open_detail(kind.detail());
                    }
                    index += 1;
                }
                ui.add_space(space::CARD_GAP);
            }
        },
    );
}

fn header(ui: &mut Ui, palette: Palette, snapshot: &MetricsSnapshot) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            crate::ui::components::title(ui, "Overview", palette.text_primary);
            ui.add_space(4.0);
            let subtitle = if snapshot.has_data() {
                format!(
                    "Live system telemetry · {:.1}s refresh · {} samples",
                    snapshot.interval.as_secs_f64(),
                    snapshot.sample_count
                )
            } else {
                "Connecting to /proc and /sys…".to_owned()
            };
            ui.label(
                egui::RichText::new(subtitle)
                    .font(theme::sans(13.0))
                    .color(palette.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            if snapshot.system.uptime_seconds > 0 {
                uptime_chip(
                    ui,
                    &format!("Uptime · {}", format_uptime(snapshot.system.uptime_seconds)),
                    palette,
                );
            }
        });
    });
}

fn uptime_chip(ui: &mut Ui, text: &str, palette: Palette) {
    let font = theme::sans(11.5);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), palette.text_secondary)
        .size()
        .x
        + 32.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(120.0), 30.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), palette.field);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
    painter.circle_filled(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        2.5,
        palette.accent,
    );
    painter.text(
        Pos2::new(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        font,
        palette.text_secondary,
    );
}

fn card_data<'a>(
    kind: CardKind,
    snapshot: &'a MetricsSnapshot,
    show_graphs: bool,
    use_celsius: bool,
) -> CardData<'a> {
    let has_data = snapshot.has_data();
    match kind {
        CardKind::Cpu => {
            let cpu = &snapshot.cpu;
            let (value, unit) = if has_data {
                (
                    format!("{:.0}", cpu.overall_percent.clamp(0.0, 100.0)),
                    "%".to_owned(),
                )
            } else {
                ("—".to_owned(), String::new())
            };
            let frequency = format_frequency(cpu.current_freq_mhz);
            let detail = if cpu.logical_cores > 0 {
                format!("{} logical cores · {frequency}", cpu.logical_cores)
            } else {
                "Processor information unavailable".to_owned()
            };
            let badge = cpu.temperature_celsius.map(|temperature| {
                (
                    format_temperature_short(temperature, use_celsius),
                    if temperature >= 85.0 {
                        BadgeTone::Danger
                    } else {
                        BadgeTone::Accent
                    },
                )
            });
            let footer = if cpu.model.is_empty() {
                format!("{frequency} · no model information")
            } else {
                format!("{} · {}", cpu.model, format_frequency(cpu.max_freq_mhz))
            };
            CardData {
                title: "CPU",
                value,
                unit,
                detail,
                footer,
                badge,
                series: &snapshot.history.cpu,
                secondary_series: None,
                max_value: 100.0,
                show_graphs,
                has_data,
                unavailable_reason: None,
            }
        }
        CardKind::Memory => {
            let memory = &snapshot.memory;
            let (value, unit) = if memory.is_available() {
                let (value, unit) = split_bytes(memory.used_bytes as f64);
                (value, unit.to_owned())
            } else {
                ("—".to_owned(), String::new())
            };
            let detail = if memory.is_available() {
                format!(
                    "of {} · {} available",
                    format_bytes_precise(memory.total_bytes),
                    format_bytes_precise(memory.available_bytes)
                )
            } else {
                "Memory information unavailable".to_owned()
            };
            let badge = memory
                .is_available()
                .then(|| (format_percent(memory.used_percent()), BadgeTone::Accent));
            let footer = if memory.is_available() {
                let swap = if memory.swap_total_bytes == 0 {
                    "swap off".to_owned()
                } else {
                    format!("swap {}", format_bytes(memory.swap_used_bytes))
                };
                format!("Cached {} · {swap}", format_bytes(memory.cached_bytes))
            } else {
                "No /proc/meminfo data".to_owned()
            };
            CardData {
                title: "Memory",
                value,
                unit,
                detail,
                footer,
                badge,
                series: &snapshot.history.memory,
                secondary_series: None,
                max_value: 100.0,
                show_graphs,
                has_data,
                unavailable_reason: None,
            }
        }
        CardKind::Storage => {
            let storage = &snapshot.storage;
            if let Some(primary) = &storage.primary {
                let (value, unit) = split_bytes(primary.used_bytes as f64);
                let detail = format!(
                    "of {} · {} used",
                    format_bytes(primary.total_bytes),
                    format_percent(primary.used_percent())
                );
                let footer = format!(
                    "{} · {} · {} free",
                    primary.mount_point,
                    primary.filesystem_type,
                    format_bytes(primary.available_bytes)
                );
                CardData {
                    title: "Storage",
                    value,
                    unit: unit.to_owned(),
                    detail,
                    footer,
                    badge: Some((
                        format_percent(primary.used_percent()),
                        if primary.used_percent() >= 90.0 {
                            BadgeTone::Danger
                        } else {
                            BadgeTone::Accent
                        },
                    )),
                    series: &snapshot.history.storage,
                    secondary_series: None,
                    max_value: 100.0,
                    show_graphs,
                    has_data,
                    unavailable_reason: None,
                }
            } else {
                CardData {
                    title: "Storage",
                    value: "N/A".to_owned(),
                    unit: String::new(),
                    detail: "No mounted filesystem detected".to_owned(),
                    footer: "Only virtual filesystems are mounted".to_owned(),
                    badge: None,
                    series: &snapshot.history.storage,
                    secondary_series: None,
                    max_value: 100.0,
                    show_graphs,
                    has_data,
                    unavailable_reason: Some("No mounted filesystem detected."),
                }
            }
        }
        CardKind::Network => {
            let network = &snapshot.network;
            let active = network.active();
            let (value, unit) = if has_data {
                let (value, unit) = split_rate(network.download_bytes_per_sec);
                (value, format!("{unit}/s"))
            } else {
                ("—".to_owned(), String::new())
            };
            let detail = if let Some(interface) = active {
                format!(
                    "↑ {} · {}",
                    format_rate_label(network.upload_bytes_per_sec),
                    interface.name
                )
            } else if network.interfaces.is_empty() {
                "No network interfaces found".to_owned()
            } else {
                "No active network interface".to_owned()
            };
            let badge = if let Some(interface) = active {
                Some((interface.kind_label().to_owned(), BadgeTone::Accent))
            } else if has_data {
                Some(("Offline".to_owned(), BadgeTone::Danger))
            } else {
                None
            };
            let footer = if let Some(interface) = active {
                let speed = interface
                    .speed_mbps
                    .map(|speed| format!(" · {speed} Mbps"))
                    .unwrap_or_default();
                format!(
                    "{} · {}{speed} · {} received",
                    interface.name,
                    interface.kind_label(),
                    format_bytes(network.total_received_bytes)
                )
            } else {
                format!("{} interfaces · no carrier", network.interfaces.len())
            };
            let max = network_max(
                &snapshot.history.network_download,
                &snapshot.history.network_upload,
            );
            CardData {
                title: "Network",
                value,
                unit,
                detail,
                footer,
                badge,
                series: &snapshot.history.network_download,
                secondary_series: Some(&snapshot.history.network_upload),
                max_value: max,
                show_graphs,
                has_data,
                unavailable_reason: None,
            }
        }
    }
}

fn format_rate_label(bytes_per_second: f64) -> String {
    let (value, unit) = split_rate(bytes_per_second);
    format!("{value} {unit}/s")
}

fn network_max(download: &VecDeque<f64>, upload: &VecDeque<f64>) -> f64 {
    let peak = download
        .iter()
        .chain(upload.iter())
        .copied()
        .fold(0.0_f64, f64::max);
    (peak * 1.25).max(1024.0)
}

/// The detail sheet is large; keep a shared drawing helper here for its plot.
pub fn paint_plot_frame(ui: &Ui, rect: Rect, palette: Palette) {
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), palette.field);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
}

/// Elided helpers are re-exported for dialogs that need the same typography.
pub fn clipped(text: &str, ui: &Ui, font: egui::FontId, width: f32) -> String {
    elide(ui, text, font, width)
}
