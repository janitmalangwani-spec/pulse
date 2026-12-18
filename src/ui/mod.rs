//! UI orchestration: the persistent top bar, screen routing and overlays.

pub mod components;
pub mod dialogs;
pub mod overview;
pub mod processes;
pub mod settings;
pub mod system;

use crate::app::{PulseApp, ToastKind};
use crate::theme::{self, space, Palette};
use egui::{
    Align2, Area, Color32, Context, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, Stroke, Ui,
    UiBuilder, Vec2,
};

pub fn top_bar(app: &mut PulseApp, ctx: &Context) {
    let palette = app.palette;
    let viewport_width = ctx.input(|input| input.viewport_rect().width());
    let wide = viewport_width >= 640.0;
    let bar_height = if wide { space::NAV_H } else { 104.0 };
    egui::TopBottomPanel::top("pulse-top-bar")
        .exact_height(bar_height)
        .frame(Frame::new().fill(palette.background))
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(rect.left(), rect.bottom() - 0.5),
                    Pos2::new(rect.right(), rect.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, palette.border),
            );

            if wide {
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(27.0), egui::Sense::hover());
                    theme::paint_logo(ui, logo_rect, palette);
                    ui.add_space(9.0);
                    ui.label(
                        egui::RichText::new("PULSE")
                            .font(theme::display(15.5))
                            .color(palette.text_primary),
                    );
                    ui.add_space(30.0);

                    if let Some(screen) = components::navigation::top_nav(ui, app.screen, palette) {
                        app.set_screen(screen);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(18.0);
                        if components::navigation::settings_button(ui, palette) {
                            app.settings_open = true;
                        }
                        if viewport_width >= 400.0 {
                            ui.add_space(10.0);
                            components::navigation::live_indicator(
                                ui,
                                palette,
                                app.snapshot.sample_age().map(|age| age.as_secs_f64()),
                                app.config.metrics.refresh_interval_seconds,
                            );
                        }
                    });
                });
                return;
            }

            // Phone layout: brand row on top, primary navigation directly below
            // it inside the same top panel (never a bottom bar).
            let row1 = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 56.0));
            let row2 = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + 56.0),
                Vec2::new(rect.width(), rect.height() - 56.0),
            );
            ui.scope_builder(UiBuilder::new().max_rect(row1), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(14.0);
                    let (logo_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::hover());
                    theme::paint_logo(ui, logo_rect, palette);
                    ui.add_space(9.0);
                    ui.label(
                        egui::RichText::new("PULSE")
                            .font(theme::display(15.0))
                            .color(palette.text_primary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(12.0);
                        if components::navigation::settings_button(ui, palette) {
                            app.settings_open = true;
                        }
                        if viewport_width >= 400.0 {
                            ui.add_space(6.0);
                            components::navigation::live_indicator(
                                ui,
                                palette,
                                app.snapshot.sample_age().map(|age| age.as_secs_f64()),
                                app.config.metrics.refresh_interval_seconds,
                            );
                        }
                    });
                });
            });
            ui.scope_builder(UiBuilder::new().max_rect(row2), |ui| {
                if let Some(screen) = components::navigation::compact_nav(ui, app.screen, palette) {
                    app.set_screen(screen);
                }
            });
        });
}

pub fn central(app: &mut PulseApp, ctx: &Context) {
    let palette = app.palette;
    // Short, eased fade-in whenever the active screen changes.
    let elapsed = app.screen_changed_at.elapsed().as_secs_f32();
    let progress = (elapsed / 0.24).clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - progress).powi(3);
    if progress < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
    egui::CentralPanel::default()
        .frame(Frame::new().fill(palette.background))
        .show(ctx, |ui| {
            paint_ambient_backdrop(ui, palette);
            ui.multiply_opacity(0.2 + 0.8 * eased);
            match app.screen {
                crate::app::Screen::Overview => overview::show(app, ui),
                crate::app::Screen::Processes => processes::show(app, ui),
                crate::app::Screen::System => system::show(app, ui),
            }
        });
}

/// Soft coloured light behind the translucent cards. egui has no backdrop
/// blur, so layered low-alpha circles give the glass surfaces something to
/// sit on without any per-frame allocation of textures.
fn paint_ambient_backdrop(ui: &Ui, palette: Palette) {
    let rect = ui.max_rect();
    if rect.width() < 16.0 || rect.height() < 16.0 {
        return;
    }
    let painter = ui.painter();
    let accent_center = Pos2::new(
        rect.right() - rect.width() * 0.12,
        rect.top() + rect.height() * 0.05,
    );
    paint_glow(
        painter,
        accent_center,
        rect.width().min(620.0) * 0.52,
        palette.accent,
        if palette.dark { 54 } else { 38 },
    );
    let cool_center = Pos2::new(
        rect.left() + rect.width() * 0.06,
        rect.bottom() - rect.height() * 0.08,
    );
    paint_glow(
        painter,
        cool_center,
        rect.width().min(520.0) * 0.46,
        palette.graph_secondary,
        if palette.dark { 34 } else { 24 },
    );
}

fn paint_glow(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32, alpha: u8) {
    const STEPS: usize = 12;
    let step_alpha = (alpha / STEPS as u8).max(1);
    let tint = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), step_alpha);
    for step in (1..=STEPS).rev() {
        let fraction = step as f32 / STEPS as f32;
        painter.circle_filled(center, radius * fraction, tint);
    }
}

/// Mix two colours; `t` is clamped to 0..=1.
pub fn mix_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

pub fn modals(app: &mut PulseApp, ctx: &Context) {
    if app.detail.is_some() {
        dialogs::detail_sheet(app, ctx);
    }
    if app.inspected.is_some() {
        dialogs::process_inspector(app, ctx);
    }
    if app.pending_kill.is_some() {
        dialogs::confirm_termination(app, ctx);
    }
    if app.settings_open {
        settings::show(app, ctx);
    }
}

pub fn toast(app: &mut PulseApp, ctx: &Context) {
    let Some(toast) = app.toast.clone() else {
        return;
    };
    let lifetime = std::time::Duration::from_millis(4200);
    let age = toast.shown_at.elapsed();
    if age >= lifetime {
        app.toast = None;
        return;
    }
    let palette = app.palette;
    let (accent, icon) = match toast.kind {
        ToastKind::Success => (palette.success, "✓"),
        ToastKind::Error => (palette.danger, "!"),
        ToastKind::Info => (palette.accent, "·"),
    };
    let remaining = lifetime.saturating_sub(age);
    // Slide/fade in at the start and fade out near the end of the lifetime.
    let enter = (age.as_secs_f32() / 0.22).clamp(0.0, 1.0);
    let enter_eased = 1.0 - (1.0 - enter).powi(3);
    let leave = (remaining.as_secs_f32() / 0.28).clamp(0.0, 1.0);
    let opacity = enter_eased.min(leave);
    if enter < 1.0 || leave < 1.0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    } else {
        ctx.request_repaint_after(remaining);
    }
    let offset_x = -22.0 + (1.0 - enter_eased) * 28.0;
    let offset_y = -20.0 + (1.0 - enter_eased) * 12.0;

    Area::new(Id::new("pulse-toast"))
        .order(Order::Tooltip)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(offset_x, offset_y))
        .show(ctx, |ui| {
            ui.multiply_opacity(opacity);
            Frame::new()
                .fill(palette.surface_elevated)
                .stroke(Stroke::new(1.0_f32, palette.border_strong))
                .corner_radius(CornerRadius::same(11))
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (dot_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            9.0,
                            accent.gamma_multiply(0.16),
                        );
                        ui.painter().text(
                            dot_rect.center(),
                            Align2::CENTER_CENTER,
                            icon,
                            theme::sans(11.0),
                            accent,
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(toast.message)
                                .font(theme::sans(12.5))
                                .color(palette.text_primary),
                        );
                    });
                });
        });
}

/// Horizontal gutter for page content: tighter on phones, roomier on desktop.
pub fn page_padding(viewport_width: f32) -> f32 {
    if viewport_width < 640.0 {
        16.0
    } else {
        space::PAGE_X
    }
}

/// Wrap page content in the responsive horizontal gutter so text, cards and
/// controls never touch the screen edge (important for rounded phone corners
/// and display cutouts).
pub fn page_margin<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pad = page_padding(ui.available_width()) as i8;
    Frame::new()
        .inner_margin(Margin::symmetric(pad, 0))
        .show(ui, |ui| add(ui))
        .inner
}

/// Center a column of content with a maximum readable width.
pub fn centered<R>(ui: &mut Ui, max_width: f32, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let available = ui.available_rect_before_wrap();
    let width = available.width().min(max_width);
    let left = available.left() + (available.width() - width) / 2.0;
    let rect = Rect::from_min_size(
        Pos2::new(left, available.top()),
        Vec2::new(width, available.height()),
    );
    ui.scope_builder(UiBuilder::new().max_rect(rect), add_contents)
        .inner
}

/// Shared page scaffold: scrollable, padded, centered, with a header slot.
pub fn page_frame(
    ui: &mut Ui,
    palette: Palette,
    add_header: impl FnOnce(&mut Ui),
    add_body: impl FnOnce(&mut Ui),
) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            page_margin(ui, |ui| {
                ui.add_space(space::PAGE_TOP);
                centered(ui, space::CONTENT_MAX, |ui| {
                    add_header(ui);
                    ui.add_space(space::SECTION_GAP);
                    add_body(ui);
                    ui.add_space(space::PAGE_BOTTOM);
                });
            });
        });
    let _ = palette;
}

pub fn section_label(ui: &mut Ui, text: &str, palette: Palette) {
    components::eyebrow(ui, text, palette.text_tertiary);
    ui.add_space(6.0);
}

pub fn info_card(
    ui: &mut Ui,
    palette: Palette,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let response = Frame::new()
        .fill(palette.glass_fill)
        .stroke(Stroke::new(1.0_f32, palette.glass_border))
        .corner_radius(CornerRadius::same(space::CARD_RADIUS))
        .inner_margin(Margin::same(space::CARD_PAD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            components::eyebrow(ui, title, palette.text_tertiary);
            if let Some(subtitle) = subtitle {
                ui.add_space(3.0);
                components::muted(ui, subtitle, palette);
            }
            ui.add_space(14.0);
            add_contents(ui);
        });
    let rect = response.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 18.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 18.0, rect.top() + 1.0),
        ],
        Stroke::new(1.0_f32, palette.glass_highlight),
    );
}

pub fn status_bar_fill(ui: &Ui, rect: Rect, palette: Palette) {
    ui.painter()
        .rect_filled(rect.shrink(0.5), CornerRadius::same(9), palette.field);
}

pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
