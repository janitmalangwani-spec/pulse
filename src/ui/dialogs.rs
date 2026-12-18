//! Modal surfaces: metric detail sheets, the process inspector and the
//! termination confirmation. Nothing destructive happens without the third.

use crate::app::{DetailView, PulseApp};
use crate::format::{
    format_bytes, format_bytes_precise, format_duration_short, format_frequency, format_percent,
    format_rate, format_temperature, split_bytes,
};
use crate::metrics::MetricsSnapshot;
use crate::processes::ProcessInfo;
use crate::theme::{self, space, Palette};
use crate::ui::components::controls::{button, ButtonKind};
use crate::ui::components::typography::{eyebrow, muted, stat_row};
use egui::{
    Align2, Context, CornerRadius, Frame, Id, Margin, Modal, Pos2, Rect, ScrollArea, Sense, Stroke,
    Ui, Vec2,
};
use egui_plot::{Line, Plot, PlotPoints};

const SHEET_WIDTH: f32 = 720.0;

pub fn detail_sheet(app: &mut PulseApp, ctx: &Context) {
    let Some(detail) = app.detail else {
        return;
    };
    let palette = app.palette;
    let snapshot = app.snapshot.clone();
    let use_celsius = app.config.temperature_celsius();
    let mut close = false;
    let sheet_width = responsive_width(ctx, SHEET_WIDTH);

    let modal = Modal::new(Id::new("pulse-detail"))
        .backdrop_color(palette.dim)
        .frame(sheet_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(sheet_width);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    eyebrow(ui, detail.eyebrow(), palette.accent);
                    ui.add_space(3.0);
                    crate::ui::components::title(ui, detail.title(), palette.text_primary);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Close", ButtonKind::Ghost, palette).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(14.0);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(540.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match detail {
                        DetailView::Cpu => cpu_body(ui, &snapshot, palette, use_celsius),
                        DetailView::Memory => memory_body(ui, &snapshot, palette),
                        DetailView::Storage => storage_body(ui, &snapshot, palette),
                        DetailView::Network => network_body(ui, &snapshot, palette),
                    }
                });
        });

    if modal.should_close() || close {
        app.detail = None;
    }
}

pub fn process_inspector(app: &mut PulseApp, ctx: &Context) {
    let Some(process) = app.inspected.clone() else {
        return;
    };
    let palette = app.palette;
    let mut close = false;
    let mut terminate = false;
    let sheet_width = responsive_width(ctx, 520.0);

    let modal = Modal::new(Id::new("pulse-inspector"))
        .backdrop_color(palette.dim)
        .frame(sheet_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(sheet_width);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    eyebrow(ui, "Process", palette.accent);
                    ui.add_space(3.0);
                    crate::ui::components::title(ui, process.display_name(), palette.text_primary);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Close", ButtonKind::Ghost, palette).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(6.0);
            status_line(ui, &process, palette);
            ui.add_space(14.0);

            stat_row(ui, "PID", &process.pid.to_string(), palette);
            stat_row(ui, "User", &process.user, palette);
            stat_row(ui, "Status", &process.status, palette);
            stat_row(
                ui,
                "CPU (whole machine)",
                &format!("{:.1}%", process.cpu_percent),
                palette,
            );
            stat_row(
                ui,
                "Memory",
                &format!(
                    "{} · {}",
                    format_bytes(process.memory_bytes),
                    format_percent(process.memory_percent)
                ),
                palette,
            );
            stat_row(
                ui,
                "Running for",
                &format_duration_short(process.runtime_seconds),
                palette,
            );
            if let Some(parent) = process.parent_pid {
                stat_row(ui, "Parent PID", &parent.to_string(), palette);
            }

            ui.add_space(12.0);
            eyebrow(ui, "Command", palette.text_tertiary);
            ui.add_space(6.0);
            Frame::new()
                .fill(palette.field)
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(11, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new(if process.command.is_empty() {
                            "command line unavailable"
                        } else {
                            &process.command
                        })
                        .font(theme::mono(10.5))
                        .color(palette.text_secondary),
                    );
                });

            if let Some(reason) = &process.blocked_reason {
                ui.add_space(14.0);
                Frame::new()
                    .fill(palette.warning.gamma_multiply(0.10))
                    .stroke(Stroke::new(1.0_f32, palette.warning.gamma_multiply(0.35)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(format!("Protected: {reason}"))
                                .font(theme::sans(11.8))
                                .color(palette.warning),
                        );
                    });
            }

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                let enabled = process.can_terminate();
                let terminate_button = ui.add_enabled_ui(enabled, |ui| {
                    button(ui, "Terminate", ButtonKind::Danger, palette)
                });
                if terminate_button.inner.clicked() {
                    terminate = true;
                }
                if !enabled {
                    terminate_button
                        .response
                        .on_hover_text(process.blocked_reason.as_deref().unwrap_or("Protected"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    muted(ui, "Termination sends SIGTERM only.", palette);
                });
            });
        });

    if modal.should_close() || close {
        app.inspected = None;
    }
    if terminate {
        app.request_terminate(process);
    }
}

pub fn confirm_termination(app: &mut PulseApp, ctx: &Context) {
    let Some(process) = app.pending_kill.clone() else {
        return;
    };
    let palette = app.palette;
    let mut confirmed = false;
    let mut cancelled = false;
    let confirm_width = responsive_width(ctx, 430.0);
    let mechanism = crate::platform::graceful_termination_label();
    let action_label = if cfg!(unix) {
        "Send SIGTERM"
    } else {
        "End task"
    };
    let explanation = if cfg!(unix) {
        "The process is asked to exit and may finish its work or save state first. It does not receive SIGKILL."
    } else {
        "Windows asks the process to close gracefully, so it can finish its work or save state first."
    };

    let modal = Modal::new(Id::new("pulse-confirm-terminate"))
        .backdrop_color(palette.dim)
        .frame(sheet_frame(palette))
        .show(ctx, |ui| {
            ui.set_width(confirm_width);
            eyebrow(ui, "Confirm", palette.danger);
            ui.add_space(4.0);
            crate::ui::components::heading(ui, "Terminate process?", palette.text_primary);
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!(
                    "PULSE will send {mechanism} to {} (PID {}).",
                    process.display_name(),
                    process.pid
                ))
                .font(theme::sans(13.0))
                .color(palette.text_secondary),
            );
            ui.add_space(8.0);
            muted(ui, explanation, palette);

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                if button(ui, "Cancel", ButtonKind::Secondary, palette).clicked() {
                    cancelled = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, action_label, ButtonKind::Danger, palette).clicked() {
                        confirmed = true;
                    }
                });
            });
        });

    if modal.should_close() || cancelled {
        app.cancel_termination();
    }
    if confirmed {
        app.confirm_termination();
    }
}

/// Clamp a modal's preferred width to the current viewport so dialogs stay
/// usable on phones and narrow windows.
fn responsive_width(ctx: &Context, preferred: f32) -> f32 {
    let viewport = ctx.input(|input| input.viewport_rect());
    preferred.min((viewport.width() - 40.0).max(240.0))
}

fn sheet_frame(palette: Palette) -> Frame {
    Frame::new()
        .fill(palette.surface_elevated)
        .stroke(Stroke::new(1.0_f32, palette.border_strong))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(24))
}

fn status_line(ui: &mut Ui, process: &ProcessInfo, palette: Palette) {
    let color = match process.status.as_str() {
        "Running" => palette.success,
        "Sleeping" | "Idle" => palette.text_tertiary,
        "Zombie" | "Dead" => palette.danger,
        _ => palette.warning,
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 4.0, rect.center().y), 3.0, color);
    ui.painter().text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!(
            "{} · {} · PID {}",
            process.status, process.user, process.pid
        ),
        theme::sans(11.5),
        palette.text_secondary,
    );
}

fn cpu_body(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette, use_celsius: bool) {
    let cpu = &snapshot.cpu;
    big_value(
        ui,
        &format!("{:.0}", cpu.overall_percent.clamp(0.0, 100.0)),
        "%",
        "CPU utilisation",
        palette,
    );
    ui.add_space(12.0);
    stat_row(ui, "Model", &cpu.model, palette);
    stat_row(
        ui,
        "Cores",
        &format!(
            "{} logical{}",
            cpu.logical_cores,
            cpu.physical_cores
                .map(|physical| format!(" · {physical} physical"))
                .unwrap_or_default()
        ),
        palette,
    );
    stat_row(
        ui,
        "Frequency",
        &format!(
            "{} current · {} max",
            format_frequency(cpu.current_freq_mhz),
            format_frequency(cpu.max_freq_mhz)
        ),
        palette,
    );
    if let Some(temperature) = snapshot.cpu_temperature() {
        stat_row(
            ui,
            "Temperature",
            &format_temperature(temperature, use_celsius),
            palette,
        );
    }
    if let Some(load) = snapshot.system.load_average {
        stat_row(
            ui,
            "Load average",
            &format!("{:.2} · {:.2} · {:.2}", load[0], load[1], load[2]),
            palette,
        );
    }

    ui.add_space(14.0);
    eyebrow(ui, "Usage history", palette.text_tertiary);
    ui.add_space(6.0);
    history_plot(
        ui,
        "cpu-detail-plot",
        &snapshot.history.cpu,
        100.0,
        "%",
        palette.accent,
        palette,
        210.0,
    );

    if !cpu.per_core.is_empty() {
        ui.add_space(16.0);
        eyebrow(ui, "Per core", palette.text_tertiary);
        ui.add_space(8.0);
        for core in &cpu.per_core {
            core_row(ui, core, palette);
        }
    }

    if !snapshot.temperatures.readings.is_empty() {
        ui.add_space(16.0);
        eyebrow(ui, "Temperature sensors", palette.text_tertiary);
        ui.add_space(8.0);
        for reading in snapshot.temperatures.readings.iter().take(8) {
            stat_row(
                ui,
                &format!("{} · {}", reading.sensor_name, reading.label),
                &reading.display(use_celsius),
                palette,
            );
        }
    }
}

fn core_row(ui: &mut Ui, core: &crate::metrics::CpuCore, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("C{}", core.id))
                .font(theme::mono(10.0))
                .color(palette.text_tertiary),
        );
        let width = ui.available_width() - 120.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width.max(80.0), 6.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.field);
        let fraction = (core.usage_percent / 100.0).clamp(0.0, 1.0) as f32;
        if fraction > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height())),
                CornerRadius::same(3),
                palette.accent,
            );
        }
        ui.label(
            egui::RichText::new(format!("{:.1}%", core.usage_percent))
                .font(theme::mono(10.0))
                .color(palette.text_secondary),
        );
        if let Some(frequency) = core.frequency_mhz {
            ui.label(
                egui::RichText::new(format!("{frequency:.0} MHz"))
                    .font(theme::mono(9.5))
                    .color(palette.text_tertiary),
            );
        }
    });
}

fn memory_body(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    let memory = &snapshot.memory;
    if !memory.is_available() {
        muted(
            ui,
            "Memory information is not available on this system.",
            palette,
        );
        return;
    }
    big_value(
        ui,
        &format_bytes_precise(memory.used_bytes),
        "",
        "used of",
        palette,
    );
    ui.label(
        egui::RichText::new(format!(
            "{} total · {} available",
            format_bytes(memory.total_bytes),
            format_bytes(memory.available_bytes)
        ))
        .font(theme::sans(12.0))
        .color(palette.text_secondary),
    );

    ui.add_space(14.0);
    eyebrow(ui, "Usage history", palette.text_tertiary);
    ui.add_space(6.0);
    history_plot(
        ui,
        "memory-detail-plot",
        &snapshot.history.memory,
        100.0,
        "%",
        palette.accent,
        palette,
        210.0,
    );

    ui.add_space(16.0);
    stat_row(
        ui,
        "Total",
        &format_bytes_precise(memory.total_bytes),
        palette,
    );
    stat_row(
        ui,
        "Used",
        &format_bytes_precise(memory.used_bytes),
        palette,
    );
    stat_row(
        ui,
        "Available",
        &format_bytes_precise(memory.available_bytes),
        palette,
    );
    stat_row(
        ui,
        "Free",
        &format_bytes_precise(memory.free_bytes),
        palette,
    );
    stat_row(
        ui,
        "Cached",
        &format_bytes_precise(memory.cached_bytes),
        palette,
    );
    stat_row(
        ui,
        "Buffers",
        &format_bytes_precise(memory.buffers_bytes),
        palette,
    );
    ui.add_space(8.0);
    stat_row(
        ui,
        "Swap used",
        &format!(
            "{} of {}",
            format_bytes(memory.swap_used_bytes),
            format_bytes(memory.swap_total_bytes)
        ),
        palette,
    );
    ui.add_space(10.0);
    muted(
        ui,
        "Used is MemTotal − MemAvailable, matching free(1). Page cache is reclaimable and is reported as available, not as application memory.",
        palette,
    );
}

fn storage_body(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    let storage = &snapshot.storage;
    let Some(primary) = &storage.primary else {
        muted(ui, "No mounted filesystem detected.", palette);
        return;
    };
    let (value, unit) = split_bytes(primary.used_bytes as f64);
    big_value(ui, &value, unit, "used on", palette);
    ui.label(
        egui::RichText::new(format!(
            "{} · {} of {}",
            primary.mount_point,
            format_percent(primary.used_percent()),
            format_bytes(primary.total_bytes)
        ))
        .font(theme::sans(12.0))
        .color(palette.text_secondary),
    );

    ui.add_space(14.0);
    eyebrow(ui, "Usage history", palette.text_tertiary);
    ui.add_space(6.0);
    history_plot(
        ui,
        "storage-detail-plot",
        &snapshot.history.storage,
        100.0,
        "%",
        palette.accent,
        palette,
        210.0,
    );

    ui.add_space(16.0);
    eyebrow(ui, "Mounted filesystems", palette.text_tertiary);
    ui.add_space(8.0);
    for filesystem in storage.filesystems.iter().take(8) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&filesystem.mount_point)
                    .font(theme::sans(12.0))
                    .color(palette.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} free · {}",
                        format_bytes(filesystem.available_bytes),
                        format_percent(filesystem.used_percent())
                    ))
                    .font(theme::mono(10.0))
                    .color(palette.text_tertiary),
                );
            });
        });
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(3), palette.field);
        let fraction = (filesystem.used_percent() / 100.0).clamp(0.0, 1.0) as f32;
        if fraction > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height())),
                CornerRadius::same(3),
                if filesystem.used_percent() >= 90.0 {
                    palette.danger
                } else {
                    palette.accent
                },
            );
        }
        ui.add_space(8.0);
    }

    if storage.io_available {
        ui.add_space(8.0);
        stat_row(
            ui,
            "Disk read",
            &format_rate(storage.read_bytes_per_sec),
            palette,
        );
        stat_row(
            ui,
            "Disk write",
            &format_rate(storage.write_bytes_per_sec),
            palette,
        );
    }
    if !storage.devices.is_empty() {
        ui.add_space(10.0);
        eyebrow(ui, "Physical devices", palette.text_tertiary);
        ui.add_space(8.0);
        for device in &storage.devices {
            stat_row(
                ui,
                &format!("{} · {}", device.name, device.media_kind()),
                &format_bytes(device.size_bytes),
                palette,
            );
        }
    }
}

fn network_body(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    let network = &snapshot.network;
    let (down_value, down_unit) = split_bytes(network.download_bytes_per_sec);
    big_value(
        ui,
        &down_value,
        &format!("{down_unit}/s"),
        "downloading",
        palette,
    );
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!(
                "↑ {} · {} total received",
                format_rate(network.upload_bytes_per_sec),
                format_bytes(network.total_received_bytes)
            ))
            .font(theme::sans(12.0))
            .color(palette.text_secondary),
        );
    });

    ui.add_space(14.0);
    eyebrow(ui, "Throughput", palette.text_tertiary);
    ui.add_space(6.0);
    let peak = snapshot
        .history
        .network_download
        .iter()
        .chain(snapshot.history.network_upload.iter())
        .copied()
        .fold(0.0_f64, f64::max);
    let max = (peak * 1.25).max(1024.0);
    dual_plot(
        ui,
        "network-detail-plot",
        &snapshot.history.network_download,
        &snapshot.history.network_upload,
        max,
        palette,
    );

    ui.add_space(16.0);
    eyebrow(ui, "Interfaces", palette.text_tertiary);
    ui.add_space(8.0);
    for interface in &network.interfaces {
        let active = network.active_interface.as_deref() == Some(interface.name.as_str());
        Frame::new()
            .fill(if active {
                palette.surface_hover
            } else {
                palette.field
            })
            .stroke(Stroke::new(
                1.0_f32,
                if active {
                    palette.accent.gamma_multiply(0.4)
                } else {
                    palette.border
                },
            ))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&interface.name)
                            .font(theme::mono(11.5))
                            .color(if active {
                                palette.accent
                            } else {
                                palette.text_primary
                            }),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {}",
                            interface.kind_label(),
                            interface.state_label()
                        ))
                        .font(theme::sans(10.8))
                        .color(palette.text_tertiary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "↓ {}  ↑ {}",
                                format_rate(interface.download_bytes_per_sec),
                                format_rate(interface.upload_bytes_per_sec)
                            ))
                            .font(theme::mono(10.2))
                            .color(palette.text_secondary),
                        );
                    });
                });
                let detail = match (&interface.speed_mbps, &interface.mac_address) {
                    (Some(speed), Some(mac)) => format!("{speed} Mbps · {mac}"),
                    (Some(speed), None) => format!("{speed} Mbps"),
                    (None, Some(mac)) => mac.clone(),
                    (None, None) => String::new(),
                };
                if !detail.is_empty() {
                    ui.add_space(2.0);
                    muted(ui, &detail, palette);
                }
            });
        ui.add_space(6.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn history_plot(
    ui: &mut Ui,
    id: &str,
    series: &std::collections::VecDeque<f64>,
    max: f64,
    unit: &'static str,
    accent: egui::Color32,
    palette: Palette,
    height: f32,
) {
    if series.len() < 2 {
        placeholder(ui, "Collecting history…", palette, height);
        return;
    }
    let len = series.len();
    let points: Vec<[f64; 2]> = series
        .iter()
        .enumerate()
        .map(|(index, value)| {
            [
                index as f64 - (len.saturating_sub(1) as f64),
                (*value).clamp(0.0, max),
            ]
        })
        .collect();

    Frame::new()
        .fill(palette.field)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            Plot::new(id)
                .height(height)
                .default_y_bounds(0.0, max)
                .include_y(0.0)
                .include_y(max)
                .allow_zoom(false)
                .allow_drag(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .allow_double_click_reset(false)
                .show_grid(false)
                .show_axes([true, true])
                .x_axis_formatter(|mark, _| {
                    if mark.value >= -0.5 {
                        "now".to_owned()
                    } else {
                        format!("{:.0}s", mark.value)
                    }
                })
                .y_axis_formatter(move |mark, _| format!("{:.0}{unit}", mark.value))
                .show(ui, |plot_ui| {
                    plot_ui.line(
                        Line::new("", PlotPoints::from(points.clone()))
                            .stroke(Stroke::new(1.8_f32, accent))
                            .fill(0.0_f32)
                            .fill_alpha(0.12_f32),
                    );
                });
        });
}

fn dual_plot(
    ui: &mut Ui,
    id: &str,
    download: &std::collections::VecDeque<f64>,
    upload: &std::collections::VecDeque<f64>,
    max: f64,
    palette: Palette,
) {
    if download.len() < 2 && upload.len() < 2 {
        placeholder(ui, "Collecting history…", palette, 210.0);
        return;
    }
    let build_points = |series: &std::collections::VecDeque<f64>| -> Vec<[f64; 2]> {
        let len = series.len();
        series
            .iter()
            .enumerate()
            .map(|(index, value)| {
                [
                    index as f64 - (len.saturating_sub(1) as f64),
                    (*value).clamp(0.0, max),
                ]
            })
            .collect()
    };
    let down_points = build_points(download);
    let up_points = build_points(upload);

    Frame::new()
        .fill(palette.field)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            Plot::new(id)
                .height(210.0)
                .default_y_bounds(0.0, max)
                .include_y(0.0)
                .include_y(max)
                .allow_zoom(false)
                .allow_drag(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .allow_double_click_reset(false)
                .show_grid(false)
                .show_axes([true, true])
                .x_axis_formatter(|mark, _| {
                    if mark.value >= -0.5 {
                        "now".to_owned()
                    } else {
                        format!("{:.0}s", mark.value)
                    }
                })
                .y_axis_formatter(|mark, _| format_rate(mark.value))
                .show(ui, |plot_ui| {
                    if up_points.len() >= 2 {
                        plot_ui.line(
                            Line::new("Upload", PlotPoints::from(up_points.clone()))
                                .stroke(Stroke::new(1.4_f32, palette.graph_secondary)),
                        );
                    }
                    if down_points.len() >= 2 {
                        plot_ui.line(
                            Line::new("Download", PlotPoints::from(down_points.clone()))
                                .stroke(Stroke::new(1.8_f32, palette.accent))
                                .fill(0.0_f32)
                                .fill_alpha(0.12_f32),
                        );
                    }
                });
        });
    ui.add_space(6.0);
    legend(ui, palette);
}

fn legend(ui: &mut Ui, palette: Palette) {
    ui.horizontal(|ui| {
        ui.painter()
            .circle_filled(ui.cursor().min + Vec2::new(4.0, 8.0), 3.0, palette.accent);
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Download")
                .font(theme::sans(10.5))
                .color(palette.text_secondary),
        );
        ui.painter().circle_filled(
            ui.cursor().min + Vec2::new(4.0, 8.0),
            3.0,
            palette.graph_secondary,
        );
        ui.add_space(12.0);
        ui.label(
            egui::RichText::new("Upload")
                .font(theme::sans(10.5))
                .color(palette.text_secondary),
        );
    });
}

fn placeholder(ui: &mut Ui, text: &str, palette: Palette, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(12), palette.field);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0_f32, palette.border),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        theme::sans(11.5),
        palette.text_tertiary,
    );
}

fn big_value(ui: &mut Ui, value: &str, unit: &str, label: &str, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(value)
                .font(theme::display(40.0))
                .color(palette.text_primary),
        );
        if !unit.is_empty() {
            ui.label(
                egui::RichText::new(unit)
                    .font(theme::display(15.0))
                    .color(palette.text_tertiary),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM), |ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(theme::sans(11.5))
                    .color(palette.text_tertiary),
            );
        });
    });
}

// Keep the spacing token referenced so sheets and pages share one rhythm.
const _: f32 = space::CARD_GAP;
