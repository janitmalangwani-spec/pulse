//! System screen: real distribution, kernel, hardware, battery and GPU data.

use crate::app::PulseApp;
use crate::format::{
    format_bytes, format_bytes_precise, format_duration_short, format_frequency, format_percent,
    format_rate, format_temperature, format_uptime,
};
use crate::metrics::{BlockDeviceInfo, GpuMetrics, MetricsSnapshot};
use crate::theme::{self, space, Palette};
use crate::ui::components::controls::progress_bar;
use crate::ui::components::typography::stat_row;
use egui::{RichText, Ui};

pub fn show(app: &mut PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    let snapshot = app.snapshot.clone();
    let use_celsius = app.config.temperature_celsius();
    crate::ui::page_frame(
        ui,
        palette,
        |ui| header(ui, &snapshot, palette),
        |ui| {
            if ui.available_width() >= 900.0 {
                ui.columns(2, |columns| {
                    os_card(&mut columns[0], &snapshot, palette);
                    columns[0].add_space(space::CARD_GAP);
                    processor_card(&mut columns[0], &snapshot, palette, use_celsius);
                    columns[0].add_space(space::CARD_GAP);
                    memory_card(&mut columns[0], &snapshot, palette);

                    graphics_card(&mut columns[1], &snapshot, palette, use_celsius);
                    columns[1].add_space(space::CARD_GAP);
                    storage_card(&mut columns[1], &snapshot, palette);
                    columns[1].add_space(space::CARD_GAP);
                    power_card(&mut columns[1], &snapshot, palette);
                });
            } else {
                os_card(ui, &snapshot, palette);
                ui.add_space(space::CARD_GAP);
                processor_card(ui, &snapshot, palette, use_celsius);
                ui.add_space(space::CARD_GAP);
                memory_card(ui, &snapshot, palette);
                ui.add_space(space::CARD_GAP);
                graphics_card(ui, &snapshot, palette, use_celsius);
                ui.add_space(space::CARD_GAP);
                storage_card(ui, &snapshot, palette);
                ui.add_space(space::CARD_GAP);
                power_card(ui, &snapshot, palette);
            }
        },
    );
}

fn header(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            crate::ui::components::title(ui, "System", palette.text_primary);
            ui.add_space(4.0);
            let hostname = if snapshot.system.hostname.is_empty() {
                "localhost".to_owned()
            } else {
                snapshot.system.hostname.clone()
            };
            ui.label(
                RichText::new(format!(
                    "{} · {} · {}",
                    snapshot.system.os_label(),
                    hostname,
                    snapshot.system.architecture
                ))
                .font(theme::sans(13.0))
                .color(palette.text_secondary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
            if !snapshot.system.kernel_version.is_empty() {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(190.0, 30.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, egui::CornerRadius::same(9), palette.field);
                painter.rect_stroke(
                    rect,
                    egui::CornerRadius::same(9),
                    egui::Stroke::new(1.0_f32, palette.border),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    egui::Pos2::new(rect.left() + 13.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "KERNEL",
                    theme::display(9.0),
                    palette.text_tertiary,
                );
                painter.text(
                    egui::Pos2::new(rect.right() - 13.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    &snapshot.system.kernel_version,
                    theme::mono(10.5),
                    palette.text_secondary,
                );
            }
        });
    });
}

fn os_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    crate::ui::info_card(ui, palette, "Operating system", None, |ui| {
        stat_row(ui, "Distribution", &snapshot.system.os_label(), palette);
        stat_row(
            ui,
            "Kernel",
            &format!(
                "{} {}",
                snapshot.system.kernel_name, snapshot.system.kernel_version
            ),
            palette,
        );
        stat_row(ui, "Architecture", &snapshot.system.architecture, palette);
        stat_row(ui, "Hostname", &snapshot.system.hostname, palette);
        let session = match (&snapshot.system.desktop, &snapshot.system.session_type) {
            (Some(desktop), Some(session_type)) => format!("{desktop} · {session_type}"),
            (Some(desktop), None) => desktop.clone(),
            (None, Some(session_type)) => session_type.clone(),
            (None, None) => "—".to_owned(),
        };
        stat_row(ui, "Session", &session, palette);

        divider(ui, palette);
        stat_row(
            ui,
            "Uptime",
            &format_uptime(snapshot.system.uptime_seconds),
            palette,
        );
        stat_row(ui, "Booted", &snapshot.system.boot_time_label(), palette);
        if let Some(load) = snapshot.system.load_average {
            stat_row(
                ui,
                "Load average",
                &format!("{:.2} · {:.2} · {:.2}", load[0], load[1], load[2]),
                palette,
            );
        }
    });
}

fn processor_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette, use_celsius: bool) {
    crate::ui::info_card(ui, palette, "Processor", None, |ui| {
        if snapshot.cpu.model.is_empty() {
            muted(ui, "CPU model unavailable.", palette);
        } else {
            ui.label(
                RichText::new(&snapshot.cpu.model)
                    .font(theme::sans(13.5))
                    .color(palette.text_primary),
            );
        }
        ui.add_space(12.0);

        let physical = snapshot
            .cpu
            .physical_cores
            .map(|cores| cores.to_string())
            .unwrap_or_else(|| "N/A".to_owned());
        stat_row(
            ui,
            "Logical cores",
            &snapshot.cpu.logical_cores.to_string(),
            palette,
        );
        stat_row(ui, "Physical cores", &physical, palette);
        stat_row(
            ui,
            "Max frequency",
            &format_frequency(snapshot.cpu.max_freq_mhz),
            palette,
        );
        stat_row(
            ui,
            "Current frequency",
            &format_frequency(snapshot.cpu.current_freq_mhz),
            palette,
        );
        stat_row(
            ui,
            "Temperature",
            &snapshot
                .cpu_temperature()
                .map(|temperature| format_temperature(temperature, use_celsius))
                .unwrap_or_else(|| "N/A".to_owned()),
            palette,
        );
        if let Some(load) = snapshot.system.load_average {
            stat_row(
                ui,
                "Load 1m / 5m / 15m",
                &format!("{:.2} / {:.2} / {:.2}", load[0], load[1], load[2]),
                palette,
            );
        }

        if !snapshot.cpu.per_core.is_empty() {
            divider(ui, palette);
            ui.add_space(2.0);
            let cores = &snapshot.cpu.per_core;
            let columns = if cores.len() >= 8 { 2 } else { 1 };
            egui::Grid::new("core-utilisation-grid")
                .num_columns(columns * 3)
                .spacing(egui::vec2(10.0, 6.0))
                .show(ui, |ui| {
                    for (index, core) in cores.iter().enumerate() {
                        let width = if columns == 2 { 60.0 } else { 150.0 };
                        ui.label(
                            RichText::new(format!("C{}", core.id))
                                .font(theme::mono(9.5))
                                .color(palette.text_tertiary),
                        );
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(width, 5.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(rect, egui::CornerRadius::same(3), palette.field);
                        let fraction = (core.usage_percent / 100.0).clamp(0.0, 1.0) as f32;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                rect.min,
                                egui::vec2(rect.width() * fraction, rect.height()),
                            ),
                            egui::CornerRadius::same(3),
                            palette.accent,
                        );
                        ui.label(
                            RichText::new(format!("{:.0}%", core.usage_percent))
                                .font(theme::mono(9.5))
                                .color(palette.text_secondary),
                        );
                        if (columns == 2 && index % 2 == 1) || columns == 1 {
                            ui.end_row();
                        }
                    }
                });
        }
    });
}

fn memory_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    let memory = &snapshot.memory;
    crate::ui::info_card(ui, palette, "Memory", None, |ui| {
        if !memory.is_available() {
            muted(ui, "Memory information is not available.", palette);
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format_bytes_precise(memory.used_bytes))
                    .font(theme::display(26.0))
                    .color(palette.text_primary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} used", format_percent(memory.used_percent())))
                        .font(theme::sans(11.5))
                        .color(palette.text_tertiary),
                );
            });
        });
        ui.add_space(8.0);
        progress_bar(
            ui,
            (memory.used_percent() / 100.0) as f32,
            if memory.used_percent() >= 90.0 {
                palette.danger
            } else {
                palette.accent
            },
            palette.field,
        );
        ui.add_space(12.0);
        stat_row(ui, "Total", &format_bytes(memory.total_bytes), palette);
        stat_row(
            ui,
            "Used",
            &format!(
                "{} · {}",
                format_bytes(memory.used_bytes),
                format_percent(memory.used_percent())
            ),
            palette,
        );
        stat_row(
            ui,
            "Available",
            &format_bytes(memory.available_bytes),
            palette,
        );
        stat_row(ui, "Cached", &format_bytes(memory.cached_bytes), palette);
        stat_row(ui, "Buffers", &format_bytes(memory.buffers_bytes), palette);
        let swap = if memory.swap_total_bytes == 0 {
            "not configured".to_owned()
        } else {
            format!(
                "{} / {}",
                format_bytes(memory.swap_used_bytes),
                format_bytes(memory.swap_total_bytes)
            )
        };
        stat_row(ui, "Swap", &swap, palette);
        ui.add_space(10.0);
        ui.label(
            RichText::new("Used is total minus available, matching free(1). Reclaimable page cache is counted as available, not as application memory.")
                .font(theme::sans(10.5))
                .color(palette.text_tertiary),
        );
    });
}

fn graphics_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette, use_celsius: bool) {
    crate::ui::info_card(ui, palette, "Graphics", None, |ui| {
        if snapshot.gpus.is_empty() {
            muted(ui, "No GPU detected through DRM or nvidia-smi.", palette);
            return;
        }
        for (index, gpu) in snapshot.gpus.iter().enumerate() {
            if index > 0 {
                divider(ui, palette);
            }
            gpu_block(ui, gpu, palette, use_celsius);
        }
    });
}

fn gpu_block(ui: &mut Ui, gpu: &GpuMetrics, palette: Palette, use_celsius: bool) {
    let model = gpu
        .model
        .replace("Intel Corporation ", "")
        .replace("Advanced Micro Devices, Inc. ", "")
        .replace("NVIDIA Corporation ", "");
    ui.label(
        RichText::new(if model.is_empty() {
            "Graphics device"
        } else {
            &model
        })
        .font(theme::sans(13.5))
        .color(palette.text_primary),
    );
    ui.add_space(8.0);
    stat_row(ui, "Vendor", gpu.vendor.label(), palette);
    stat_row(
        ui,
        "Driver",
        if gpu.driver.is_empty() {
            "N/A"
        } else {
            &gpu.driver
        },
        palette,
    );
    if let Some(pci) = &gpu.pci_id {
        stat_row(ui, "PCI ID", pci, palette);
    }
    stat_row(
        ui,
        "Utilisation",
        &gpu.utilization_percent
            .map(format_percent)
            .unwrap_or_else(|| "N/A".to_owned()),
        palette,
    );
    stat_row(
        ui,
        "Frequency",
        &format_frequency(gpu.frequency_mhz),
        palette,
    );
    let vram = match (gpu.memory_used_bytes, gpu.memory_total_bytes) {
        (Some(used), Some(total)) => format!("{} / {}", format_bytes(used), format_bytes(total)),
        (None, Some(total)) => format!("{} total", format_bytes(total)),
        _ => "N/A".to_owned(),
    };
    stat_row(ui, "Memory", &vram, palette);
    stat_row(
        ui,
        "Temperature",
        &gpu.temperature_celsius
            .map(|temperature| format_temperature(temperature, use_celsius))
            .unwrap_or_else(|| "N/A".to_owned()),
        palette,
    );
    if let Some(source) = &gpu.telemetry_source {
        ui.add_space(6.0);
        muted(ui, &format!("Telemetry source: {source}"), palette);
    }
}

fn storage_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    let storage = &snapshot.storage;
    crate::ui::info_card(ui, palette, "Storage", None, |ui| {
        if let Some(primary) = &storage.primary {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format_bytes_precise(primary.used_bytes))
                        .font(theme::display(26.0))
                        .color(palette.text_primary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} of {}",
                            format_percent(primary.used_percent()),
                            format_bytes(primary.total_bytes)
                        ))
                        .font(theme::sans(11.0))
                        .color(palette.text_tertiary),
                    );
                });
            });
            ui.add_space(8.0);
            progress_bar(
                ui,
                (primary.used_percent() / 100.0) as f32,
                if primary.used_percent() >= 90.0 {
                    palette.danger
                } else {
                    palette.accent
                },
                palette.field,
            );
            ui.add_space(12.0);
            stat_row(ui, "Mount", &primary.mount_point, palette);
            stat_row(ui, "Filesystem", &primary.filesystem_type, palette);
            stat_row(ui, "Device", &primary.device, palette);
            stat_row(ui, "Free", &format_bytes(primary.available_bytes), palette);
        } else {
            muted(ui, "No mounted filesystem detected.", palette);
        }

        if storage.io_available {
            divider(ui, palette);
            stat_row(
                ui,
                "Read",
                &format_rate(storage.read_bytes_per_sec),
                palette,
            );
            stat_row(
                ui,
                "Write",
                &format_rate(storage.write_bytes_per_sec),
                palette,
            );
        }

        if !storage.devices.is_empty() {
            divider(ui, palette);
            crate::ui::components::eyebrow(ui, "Physical devices", palette.text_tertiary);
            ui.add_space(8.0);
            for device in &storage.devices {
                block_device_row(ui, device, palette);
            }
        }

        if storage.filesystems.len() > 1 {
            divider(ui, palette);
            crate::ui::components::eyebrow(ui, "Mounted filesystems", palette.text_tertiary);
            ui.add_space(8.0);
            for filesystem in storage.filesystems.iter().take(6) {
                stat_row(
                    ui,
                    &filesystem.mount_point,
                    &format!(
                        "{} free · {}",
                        format_bytes(filesystem.available_bytes),
                        format_percent(filesystem.used_percent())
                    ),
                    palette,
                );
            }
        }
    });
}

fn block_device_row(ui: &mut Ui, device: &BlockDeviceInfo, palette: Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&device.name)
                .font(theme::mono(10.5))
                .color(palette.text_secondary),
        );
        ui.label(
            RichText::new(device.media_kind())
                .font(theme::sans(10.5))
                .color(palette.text_tertiary),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format_bytes(device.size_bytes))
                    .font(theme::mono(10.0))
                    .color(palette.text_tertiary),
            );
        });
    });
    if !device.model.is_empty() && device.model != device.name {
        ui.label(
            RichText::new(&device.model)
                .font(theme::sans(10.5))
                .color(palette.text_tertiary),
        );
    }
}

fn power_card(ui: &mut Ui, snapshot: &MetricsSnapshot, palette: Palette) {
    crate::ui::info_card(ui, palette, "Power", None, |ui| {
        let Some(battery) = &snapshot.system.battery else {
            muted(ui, "No battery detected.", palette);
            if let Some(online) = snapshot.system.ac_online {
                stat_row(
                    ui,
                    "AC power",
                    if online { "Connected" } else { "Disconnected" },
                    palette,
                );
            }
            return;
        };

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(
                    battery
                        .capacity_percent
                        .map(format_percent)
                        .unwrap_or_else(|| "N/A".to_owned()),
                )
                .font(theme::display(26.0))
                .color(
                    if battery
                        .capacity_percent
                        .map(|capacity| capacity <= 15.0)
                        .unwrap_or(false)
                    {
                        palette.danger
                    } else {
                        palette.text_primary
                    },
                ),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(battery.status.label())
                        .font(theme::sans(11.5))
                        .color(palette.text_secondary),
                );
            });
        });
        if let Some(capacity) = battery.capacity_percent {
            ui.add_space(8.0);
            progress_bar(
                ui,
                (capacity / 100.0) as f32,
                if capacity <= 15.0 {
                    palette.danger
                } else if battery.status == crate::metrics::BatteryStatus::Charging {
                    palette.success
                } else {
                    palette.accent
                },
                palette.field,
            );
        }
        ui.add_space(12.0);
        stat_row(ui, "Battery", &battery.name, palette);
        if let Some(minutes) = battery.time_remaining_minutes {
            stat_row(
                ui,
                if battery.status == crate::metrics::BatteryStatus::Charging {
                    "Time to full"
                } else {
                    "Time remaining"
                },
                &format_duration_short(minutes as u64 * 60),
                palette,
            );
        }
        if let (Some(now), Some(full)) = (battery.energy_now_wh, battery.energy_full_wh) {
            let health = battery
                .design_wh
                .filter(|design| *design > 0.0)
                .map(|design| format!(" · {} health", format_percent(full / design * 100.0)))
                .unwrap_or_default();
            stat_row(
                ui,
                "Energy",
                &format!("{now:.1} / {full:.1} Wh{health}"),
                palette,
            );
        }
        if let Some(power) = battery.power_w {
            stat_row(ui, "Draw", &format!("{power:.1} W"), palette);
        }
        if let Some(online) = snapshot.system.ac_online {
            stat_row(
                ui,
                "AC power",
                if online { "Connected" } else { "Disconnected" },
                palette,
            );
        }
    });
}

fn divider(ui: &mut Ui, palette: Palette) {
    ui.add_space(10.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 0, palette.border.gamma_multiply(0.7));
    ui.add_space(10.0);
}

fn muted(ui: &mut Ui, text: &str, palette: Palette) {
    ui.label(
        RichText::new(text)
            .font(theme::sans(11.5))
            .color(palette.text_tertiary),
    );
}
