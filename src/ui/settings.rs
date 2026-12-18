//! Settings sheet.
//!
//! Everything is applied live and written to
//! `$XDG_CONFIG_HOME/pulse/pulse.toml` immediately, so a user who closes the
//! window without pressing anything has still kept the change.

use crate::app::PulseApp;
use crate::config::TemperatureUnit;
use crate::theme::{self, AccentColor, Palette};
use crate::ui::components::controls::{button, segmented, swatch, toggle, ButtonKind};
use egui::{Context, CornerRadius, Frame, Id, Margin, Modal, Stroke, Ui};

pub fn show(app: &mut PulseApp, ctx: &Context) {
    let palette = app.palette;
    let mut changed = false;
    let mut close = false;
    let viewport = ctx.input(|input| input.viewport_rect());
    let sheet_width = 540.0_f32.min((viewport.width() - 40.0).max(260.0));

    let modal = Modal::new(Id::new("pulse-settings"))
        .backdrop_color(palette.dim)
        .frame(
            Frame::new()
                .fill(palette.surface_elevated)
                .stroke(Stroke::new(1.0_f32, palette.border_strong))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(Margin::same(24)),
        )
        .show(ctx, |ui| {
            ui.set_width(sheet_width);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    crate::ui::components::eyebrow(ui, "Preferences", palette.accent);
                    ui.add_space(4.0);
                    crate::ui::components::heading(ui, "Settings", palette.text_primary);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if button(ui, "Done", ButtonKind::Primary, palette).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(18.0);

            section(ui, "Appearance", palette);
            row(
                ui,
                "Theme",
                "Dark surfaces or a light paper theme.",
                palette,
                |ui| {
                    let options = [(true, "Dark"), (false, "Light")];
                    if let Some(value) = segmented(
                        ui,
                        "settings-theme",
                        &options,
                        app.config.theme.dark_mode,
                        palette,
                    ) {
                        app.config.theme.dark_mode = value;
                        changed = true;
                    }
                },
            );
            row(
                ui,
                "Accent",
                "One signal colour, used sparingly.",
                palette,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for accent in AccentColor::ALL {
                            let color = accent.color(app.config.theme.dark_mode);
                            let selected = app.config.theme.accent_color == accent;
                            if swatch(ui, color, selected, palette)
                                .on_hover_text(accent.label())
                                .clicked()
                            {
                                app.config.theme.accent_color = accent;
                                changed = true;
                            }
                        }
                    });
                },
            );

            ui.add_space(8.0);
            section(ui, "Sampling", palette);
            row(
                ui,
                "Refresh interval",
                "How often /proc and /sys are sampled.",
                palette,
                |ui| {
                    let options = [(0.5, "0.5s"), (1.0, "1s"), (2.0, "2s"), (5.0, "5s")];
                    if let Some(value) = segmented(
                        ui,
                        "settings-interval",
                        &options,
                        app.config.metrics.refresh_interval_seconds,
                        palette,
                    ) {
                        app.config.metrics.refresh_interval_seconds = value;
                        changed = true;
                    }
                },
            );
            row(
                ui,
                "Graph history",
                "Length of the bounded history buffers.",
                palette,
                |ui| {
                    let options = [
                        (60_u64, "1 min"),
                        (300, "5 min"),
                        (600, "10 min"),
                        (1800, "30 min"),
                    ];
                    if let Some(value) = segmented(
                        ui,
                        "settings-history",
                        &options,
                        app.config.metrics.graph_history_seconds,
                        palette,
                    ) {
                        app.config.metrics.graph_history_seconds = value;
                        changed = true;
                    }
                },
            );
            row(
                ui,
                "Temperature",
                "Applies to every sensor readout.",
                palette,
                |ui| {
                    let options = [
                        (TemperatureUnit::Celsius, "°C"),
                        (TemperatureUnit::Fahrenheit, "°F"),
                    ];
                    if let Some(value) = segmented(
                        ui,
                        "settings-temperature",
                        &options,
                        app.config.metrics.temperature_unit,
                        palette,
                    ) {
                        app.config.metrics.temperature_unit = value;
                        changed = true;
                    }
                },
            );

            ui.add_space(8.0);
            section(ui, "Overview", palette);
            toggle_row(
                ui,
                "CPU card",
                "Overall utilisation and temperature.",
                &mut app.config.display.show_cpu_card,
                palette,
                &mut changed,
            );
            toggle_row(
                ui,
                "Memory card",
                "Used, available and cached memory.",
                &mut app.config.display.show_memory_card,
                palette,
                &mut changed,
            );
            toggle_row(
                ui,
                "Storage card",
                "Root filesystem usage.",
                &mut app.config.display.show_storage_card,
                palette,
                &mut changed,
            );
            toggle_row(
                ui,
                "Network card",
                "Throughput on the active interface.",
                &mut app.config.display.show_network_card,
                palette,
                &mut changed,
            );
            toggle_row(
                ui,
                "Sparklines",
                "Draw the mini history graphs inside cards.",
                &mut app.config.display.show_graphs,
                palette,
                &mut changed,
            );

            ui.add_space(8.0);
            section(ui, "Startup", palette);
            toggle_row(
                ui,
                "Start minimized",
                "Open the window in the taskbar.",
                &mut app.config.display.start_minimized,
                palette,
                &mut changed,
            );

            ui.add_space(8.0);
            section(ui, "Input", palette);
            row(
                ui,
                "Scroll speed",
                "Wheel and trackpad scrolling. 1× is the system default.",
                palette,
                |ui| {
                    let options = [(1.0_f32, "1×"), (1.5, "1.5×"), (2.5, "2.5×"), (4.0, "4×")];
                    let speed = app.config.display.scroll_speed;
                    let nearest = options
                        .iter()
                        .map(|(value, _)| *value)
                        .min_by(|a, b| (a - speed).abs().total_cmp(&(b - speed).abs()))
                        .unwrap_or(2.5);
                    if let Some(value) =
                        segmented(ui, "settings-scroll-speed", &options, nearest, palette)
                    {
                        app.config.display.scroll_speed = value;
                        changed = true;
                    }
                },
            );

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                crate::ui::components::muted(
                    ui,
                    format!(
                        "Saved automatically · {}",
                        crate::config::Config::config_path().display()
                    ),
                    palette,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    crate::ui::components::keycap(ui, "Esc", palette);
                });
            });
        });

    if modal.should_close() {
        close = true;
    }
    if changed {
        app.apply_settings(ctx);
    }
    if close {
        app.settings_open = false;
        app.apply_settings(ctx);
    }
}

fn section(ui: &mut Ui, title: &str, palette: Palette) {
    crate::ui::components::eyebrow(ui, title, palette.text_tertiary);
    ui.add_space(2.0);
    hairline(ui, palette);
    ui.add_space(4.0);
}

fn hairline(ui: &mut Ui, palette: Palette) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, 0, palette.border.gamma_multiply(0.75));
}

fn row(
    ui: &mut Ui,
    label: &str,
    description: &str,
    palette: Palette,
    add_control: impl FnOnce(&mut Ui),
) {
    ui.add_space(7.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(theme::sans(13.0))
                    .color(palette.text_primary),
            );
            ui.label(
                egui::RichText::new(description)
                    .font(theme::sans(10.8))
                    .color(palette.text_tertiary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_control(ui);
        });
    });
    ui.add_space(7.0);
}

fn toggle_row(
    ui: &mut Ui,
    label: &str,
    description: &str,
    value: &mut bool,
    palette: Palette,
    changed: &mut bool,
) {
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new(label)
                    .font(theme::sans(12.8))
                    .color(palette.text_primary),
            );
            ui.label(
                egui::RichText::new(description)
                    .font(theme::sans(10.6))
                    .color(palette.text_tertiary),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if toggle(ui, value, palette).changed() {
                *changed = true;
            }
        });
    });
    ui.add_space(5.0);
}
