//! Process manager screen: search, sort, inspect and guarded termination.

use crate::app::PulseApp;
use crate::format::{format_bytes, format_percent_one_decimal};
use crate::processes::{ProcessInfo, ProcessSort};
use crate::theme::{self, space, Palette};
use crate::ui::components::controls::{button, toggle, ButtonKind};
use crate::ui::components::typography::elide;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2,
};

const ROW_HEIGHT: f32 = 46.0;
const HEADER_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 34.0;
const TABLE_PAD: f32 = 16.0;

pub fn show(app: &mut PulseApp, ui: &mut Ui) {
    crate::ui::page_margin(ui, |ui| {
        ui.add_space(space::PAGE_TOP);
        crate::ui::centered(ui, space::CONTENT_MAX, |ui| {
            header(app, ui);
            ui.add_space(14.0);
            table(app, ui);
            ui.add_space(space::PAGE_BOTTOM);
        });
    });
}

fn header(app: &mut PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    let wide = ui.available_width() >= 900.0;
    if wide {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                title_block(app, ui);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                controls(app, ui, 280.0);
            });
        });
    } else {
        title_block(app, ui);
        ui.add_space(12.0);
        let available = ui.available_width();
        if available >= 520.0 {
            ui.horizontal(|ui| {
                let search_width = (available - 190.0).clamp(180.0, 300.0);
                controls(app, ui, search_width);
            });
        } else {
            // Phone layout: action row above a full-width search field.
            ui.horizontal(|ui| {
                refresh_and_auto(app, ui);
            });
            ui.add_space(8.0);
            search_box(app, ui, available);
        }
    }
    let _ = palette;
}

fn title_block(app: &PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    crate::ui::components::title(ui, "Processes", palette.text_primary);
    ui.add_space(4.0);
    let sorted_by = format!(
        "{} {}",
        app.process_sort.label(),
        if app.process_sort_descending {
            "descending"
        } else {
            "ascending"
        }
    );
    let subtitle = if app.process_search.trim().is_empty() {
        format!("{} processes · sorted by {sorted_by}", app.process_total)
    } else {
        format!(
            "{} of {} processes match “{}”",
            app.process_rows.len(),
            app.process_total,
            app.process_search.trim()
        )
    };
    ui.label(
        egui::RichText::new(subtitle)
            .font(theme::sans(13.0))
            .color(palette.text_secondary),
    );
}

fn controls(app: &mut PulseApp, ui: &mut Ui, search_width: f32) {
    refresh_and_auto(app, ui);
    ui.add_space(6.0);
    search_box(app, ui, search_width);
}

fn refresh_and_auto(app: &mut PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    if button(ui, "Refresh", ButtonKind::Secondary, palette)
        .on_hover_text("Refresh now  (F5)")
        .clicked()
    {
        app.manual_refresh();
    }
    ui.add_space(2.0);

    let mut auto = app.process_auto_refresh;
    ui.label(
        egui::RichText::new("Auto")
            .font(theme::sans(11.5))
            .color(palette.text_secondary),
    );
    if toggle(ui, &mut auto, palette)
        .on_hover_text("Refresh the process list every sample")
        .changed()
    {
        app.set_auto_refresh(auto);
    }
}

fn search_box(app: &mut PulseApp, ui: &mut Ui, width: f32) {
    let palette = app.palette;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    let focused = ui.memory(|memory| memory.has_focus(Id::new("process-search")));
    let border = if focused {
        palette.accent
    } else if response.hovered() {
        palette.border_strong
    } else {
        palette.border
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(9), palette.field);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let inner = rect.shrink2(Vec2::new(11.0, 4.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner));
    child.spacing_mut().item_spacing.x = 7.0;
    child.horizontal_centered(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        let painter = ui.painter();
        let center = icon_rect.center() - Vec2::new(1.0, 1.0);
        painter.circle_stroke(center, 4.6, Stroke::new(1.2_f32, palette.text_tertiary));
        painter.line_segment(
            [center + Vec2::new(3.0, 3.0), center + Vec2::new(6.0, 6.0)],
            Stroke::new(1.2_f32, palette.text_tertiary),
        );

        let search_id = Id::new("process-search");
        let response = ui.add(
            TextEdit::singleline(&mut app.process_search)
                .id(search_id)
                .frame(false)
                .hint_text("Search name, PID, user")
                .hint_text_font(theme::sans(12.0))
                .font(theme::sans(12.5))
                .desired_width(inner.width() - 32.0)
                .text_color(palette.text_primary),
        );
        if response.changed() {
            app.reload_processes();
        }
    });

    if app.focus_search {
        ui.ctx()
            .memory_mut(|memory| memory.request_focus(Id::new("process-search")));
        app.focus_search = false;
    }
    let _ = response.on_hover_text("Search by process name, PID, user or command  (Ctrl+F)");
}

fn table(app: &mut PulseApp, ui: &mut Ui) {
    let palette = app.palette;
    let width = ui.available_width();
    let height = (ui.available_height() - 6.0).max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(space::CARD_RADIUS),
        palette.glass_fill,
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(space::CARD_RADIUS),
        Stroke::new(1.0_f32, palette.glass_border),
        StrokeKind::Inside,
    );

    let inner = rect.shrink(1.0);
    let header_rect = Rect::from_min_size(
        Pos2::new(inner.left(), inner.top()),
        Vec2::new(inner.width(), HEADER_HEIGHT),
    );
    let footer_rect = Rect::from_min_size(
        Pos2::new(inner.left(), inner.bottom() - FOOTER_HEIGHT),
        Vec2::new(inner.width(), FOOTER_HEIGHT),
    );
    let body_rect = Rect::from_min_max(
        Pos2::new(inner.left(), header_rect.bottom()),
        Pos2::new(inner.right(), footer_rect.top()),
    );

    ui.painter().line_segment(
        [
            Pos2::new(inner.left(), header_rect.bottom() - 0.5),
            Pos2::new(inner.right(), header_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, palette.border),
    );
    ui.painter().line_segment(
        [
            Pos2::new(inner.left(), footer_rect.top() + 0.5),
            Pos2::new(inner.right(), footer_rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, palette.border),
    );

    // Header labels are sort controls.
    let header_area = Rect::from_min_max(
        Pos2::new(header_rect.left() + TABLE_PAD, header_rect.top()),
        Pos2::new(header_rect.right() - TABLE_PAD, header_rect.bottom()),
    );
    let columns = Columns::new(header_area);
    sort_header(ui, columns.name, "Name", ProcessSort::Name, app, palette);
    sort_header(ui, columns.pid, "PID", ProcessSort::Pid, app, palette);
    if columns.show_user {
        sort_header(ui, columns.user, "User", ProcessSort::User, app, palette);
    }
    sort_header(ui, columns.cpu, "CPU", ProcessSort::Cpu, app, palette);
    sort_header(
        ui,
        columns.memory,
        "Memory",
        ProcessSort::Memory,
        app,
        palette,
    );

    let rows = app.process_rows.clone();
    let inspected_pid = app.inspected.as_ref().map(|process| process.pid);
    let mut clicked_row = None;

    let body_inner = body_rect.shrink2(Vec2::new(TABLE_PAD - 2.0, 0.0));
    ui.scope_builder(UiBuilder::new().max_rect(body_inner), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        if rows.is_empty() {
            let message = if app.process_search.trim().is_empty() {
                "No processes to display."
            } else {
                "No process matches this search."
            };
            ui.painter().text(
                body_inner.center(),
                Align2::CENTER_CENTER,
                message,
                theme::sans(12.5),
                palette.text_tertiary,
            );
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("process-table-scroll")
            .show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
                for index in range {
                    let process = &rows[index];
                    if draw_row(ui, process, inspected_pid == Some(process.pid), palette) {
                        clicked_row = Some(index);
                    }
                }
            });
    });

    if let Some(index) = clicked_row {
        if let Some(process) = rows.get(index) {
            app.inspect(process.clone());
        }
    }

    // Footer: counts, cadence and safety reminder.
    let left = format!("{} of {} processes", rows.len(), app.process_total);
    let age = app
        .process_refresh_age
        .map(|age| format!("{:.1}s ago", age.as_secs_f64()))
        .unwrap_or_else(|| "not sampled".to_owned());
    let narrow = footer_rect.width() < 620.0;
    let right = if narrow {
        if app.process_auto_refresh {
            format!("Auto · {age}")
        } else {
            format!("Paused · {age}")
        }
    } else if app.process_auto_refresh {
        format!("Auto-refresh · updated {age} · SIGTERM only")
    } else {
        format!("Paused · updated {age} · SIGTERM only")
    };
    // On narrow screens the long left label would collide with the right one.
    if !narrow {
        ui.painter().text(
            Pos2::new(footer_rect.left() + TABLE_PAD, footer_rect.center().y),
            Align2::LEFT_CENTER,
            left,
            theme::sans(10.8),
            palette.text_tertiary,
        );
    }
    ui.painter().text(
        Pos2::new(footer_rect.right() - TABLE_PAD, footer_rect.center().y),
        Align2::RIGHT_CENTER,
        right,
        theme::sans(10.8),
        palette.text_tertiary,
    );
}

fn sort_header(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    sort: ProcessSort,
    app: &mut PulseApp,
    palette: Palette,
) {
    let response = ui.interact(
        rect,
        Id::new(("process-sort", sort.label())),
        Sense::click(),
    );
    let active = app.process_sort == sort;
    let color = if active {
        palette.text_primary
    } else if response.hovered() {
        palette.text_secondary
    } else {
        palette.text_tertiary
    };
    let text = if active {
        format!(
            "{} {}",
            label.to_uppercase(),
            if app.process_sort_descending {
                "↓"
            } else {
                "↑"
            }
        )
    } else {
        label.to_uppercase()
    };
    let right = matches!(sort, ProcessSort::Cpu | ProcessSort::Memory);
    let pos = if right {
        Pos2::new(rect.right(), rect.center().y)
    } else {
        Pos2::new(rect.left(), rect.center().y)
    };
    let align = if right {
        Align2::RIGHT_CENTER
    } else {
        Align2::LEFT_CENTER
    };
    ui.painter()
        .text(pos, align, text, theme::display(10.0), color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if response.clicked() {
        app.set_sort(sort);
    }
    let _ = response.on_hover_text(format!("Sort by {}", sort.label()));
}

/// Returns true when the row should open the inspector.
fn draw_row(ui: &mut Ui, process: &ProcessInfo, inspected: bool, palette: Palette) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            }));

    let hover = response.hovered();
    if hover || inspected {
        let fill = if inspected {
            palette.accent_soft(16)
        } else {
            palette.surface_hover
        };
        ui.painter().rect_filled(
            rect.shrink2(Vec2::new(2.0, 2.0)),
            CornerRadius::same(8),
            fill,
        );
    }

    let columns = Columns::new(rect.shrink2(Vec2::new(4.0, 0.0)));
    let painter = ui.painter();

    // Status dot + name + command.
    painter.circle_filled(
        Pos2::new(columns.name.left() + 8.0, rect.center().y - 8.0),
        2.4,
        status_color(&process.status, palette),
    );
    let name = elide(
        ui,
        process.display_name(),
        theme::sans(12.6),
        columns.name.width() - 20.0,
    );
    painter.text(
        Pos2::new(columns.name.left() + 17.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        name,
        theme::sans(12.6),
        palette.text_primary,
    );
    if !process.command.is_empty() && columns.name.width() > 90.0 {
        let command = elide(
            ui,
            &process.command,
            theme::sans(10.0),
            columns.name.width() - 20.0,
        );
        painter.text(
            Pos2::new(columns.name.left() + 17.0, rect.center().y + 8.5),
            Align2::LEFT_CENTER,
            command,
            theme::sans(10.0),
            palette.text_tertiary,
        );
    }

    painter.text(
        Pos2::new(columns.pid.left(), rect.center().y),
        Align2::LEFT_CENTER,
        process.pid.to_string(),
        theme::mono(11.0),
        palette.text_secondary,
    );

    if columns.show_user {
        let user = elide(
            ui,
            &process.user,
            theme::sans(11.2),
            (columns.user.width() - 8.0).max(0.0),
        );
        painter.text(
            Pos2::new(columns.user.left(), rect.center().y),
            Align2::LEFT_CENTER,
            user,
            theme::sans(11.2),
            palette.text_secondary,
        );
    }

    let cpu_color = if process.cpu_percent >= 50.0 {
        palette.accent
    } else if process.cpu_percent >= 20.0 {
        palette.warning
    } else {
        palette.text_primary
    };
    painter.text(
        Pos2::new(columns.cpu.right(), rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{:.1}%", process.cpu_percent),
        theme::mono(11.0),
        cpu_color,
    );

    painter.text(
        Pos2::new(columns.memory.right(), rect.center().y - 7.5),
        Align2::RIGHT_CENTER,
        format_bytes(process.memory_bytes),
        theme::mono(10.8),
        palette.text_primary,
    );
    painter.text(
        Pos2::new(columns.memory.right(), rect.center().y + 8.5),
        Align2::RIGHT_CENTER,
        format_percent_one_decimal(process.memory_percent),
        theme::mono(9.6),
        palette.text_tertiary,
    );

    if hover {
        painter.text(
            Pos2::new(columns.arrow.right(), rect.center().y),
            Align2::RIGHT_CENTER,
            "→",
            theme::sans(12.0),
            palette.accent,
        );
    }

    let tooltip = if process.command.is_empty() {
        format!("{} · PID {}", process.display_name(), process.pid)
    } else {
        format!(
            "{}\nPID {} · {}\n{}",
            process.display_name(),
            process.pid,
            process.user,
            process.command
        )
    };
    let _ = response.on_hover_text(tooltip);
    activated
}

fn status_color(status: &str, palette: Palette) -> Color32 {
    match status {
        "Running" => palette.success,
        "Sleeping" | "Idle" => palette.text_tertiary,
        "Zombie" | "Dead" => palette.danger,
        "Stopped" | "Disk sleep" | "Tracing" => palette.warning,
        _ => palette.text_tertiary,
    }
}

struct Columns {
    name: Rect,
    pid: Rect,
    user: Rect,
    cpu: Rect,
    memory: Rect,
    arrow: Rect,
    show_user: bool,
}

impl Columns {
    fn new(area: Rect) -> Self {
        let show_user = area.width() >= 560.0;
        let (pid_w, user_w, cpu_w, memory_w, arrow_w) = if show_user {
            (70.0, 104.0, 76.0, 92.0, 22.0)
        } else {
            (48.0, 0.0, 56.0, 74.0, 18.0)
        };
        let name_w = (area.width() - pid_w - user_w - cpu_w - memory_w - arrow_w).max(80.0);

        let name = Rect::from_min_size(area.min, Vec2::new(name_w, area.height()));
        let pid = Rect::from_min_size(
            Pos2::new(name.right(), area.top()),
            Vec2::new(pid_w, area.height()),
        );
        let user = Rect::from_min_size(
            Pos2::new(pid.right(), area.top()),
            Vec2::new(user_w, area.height()),
        );
        let cpu = Rect::from_min_size(
            Pos2::new(user.right(), area.top()),
            Vec2::new(cpu_w, area.height()),
        );
        let memory = Rect::from_min_size(
            Pos2::new(cpu.right(), area.top()),
            Vec2::new(memory_w, area.height()),
        );
        let arrow = Rect::from_min_size(
            Pos2::new(memory.right(), area.top()),
            Vec2::new(arrow_w, area.height()),
        );
        Self {
            name,
            pid,
            user,
            cpu,
            memory,
            arrow,
            show_user,
        }
    }
}
