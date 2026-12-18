//! Application state and the eframe update loop.
//!
//! The UI is a pure function of `PulseApp` + the latest `MetricsSnapshot`; the
//! sampling thread owns all I/O and only publishes finished snapshots.

use crate::config::Config;
use crate::metrics::{MetricsEngine, MetricsSnapshot};
use crate::processes::{ProcessInfo, ProcessManager, ProcessSort, TerminateOutcome};
use crate::theme::{self, AccentColor, Palette};
use crate::ui;
use egui::{Context, ViewportCommand};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Overview,
    Processes,
    System,
}

impl Screen {
    pub const ALL: [Self; 3] = [Self::Overview, Self::Processes, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::System => "System",
        }
    }

    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Overview => "Ctrl+1",
            Self::Processes => "Ctrl+2",
            Self::System => "Ctrl+3",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Overview => 0,
            Self::Processes => 1,
            Self::System => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailView {
    Cpu,
    Memory,
    Storage,
    Network,
}

impl DetailView {
    pub fn title(self) -> &'static str {
        match self {
            Self::Cpu => "Processor",
            Self::Memory => "Memory",
            Self::Storage => "Storage",
            Self::Network => "Network",
        }
    }

    pub fn eyebrow(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "MEMORY",
            Self::Storage => "STORAGE",
            Self::Network => "NETWORK",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub shown_at: Instant,
}

pub struct PulseApp {
    pub config: Config,
    pub palette: Palette,
    pub engine: MetricsEngine,
    pub processes: Arc<Mutex<ProcessManager>>,
    pub snapshot: MetricsSnapshot,
    pub process_rows: Vec<ProcessInfo>,
    pub process_total: usize,
    pub process_refresh_age: Option<Duration>,
    pub screen: Screen,
    pub detail: Option<DetailView>,
    pub settings_open: bool,
    pub inspected: Option<ProcessInfo>,
    pub pending_kill: Option<ProcessInfo>,
    pub process_search: String,
    pub process_sort: ProcessSort,
    pub process_sort_descending: bool,
    pub process_auto_refresh: bool,
    pub focus_search: bool,
    pub toast: Option<Toast>,
    pub minimize_applied: bool,
    pub style_key: (bool, AccentColor),
    /// When the current screen became visible, used for the page transition.
    pub screen_changed_at: Instant,
}

impl PulseApp {
    pub fn new(ctx: &Context, config: Config) -> Self {
        let config = config.normalized();
        let palette = Palette::for_accent(config.theme.dark_mode, config.theme.accent_color);
        theme::setup_fonts(ctx);
        theme::apply_style(ctx, palette);

        let repaint_ctx = ctx.clone();
        let engine = MetricsEngine::start(
            config.refresh_interval(),
            config.metrics.graph_history_seconds,
            move || repaint_ctx.request_repaint(),
        );
        let processes = engine.processes();
        let snapshot = engine.snapshot();
        let process_rows = processes
            .lock()
            .map(|manager| manager.rows("", ProcessSort::Cpu, true))
            .unwrap_or_default();
        let process_total = processes
            .lock()
            .map(|manager| manager.process_count())
            .unwrap_or(0);

        Self {
            style_key: (config.theme.dark_mode, config.theme.accent_color),
            config,
            palette,
            engine,
            processes,
            snapshot,
            process_rows,
            process_total,
            process_refresh_age: None,
            screen: Screen::Overview,
            detail: None,
            settings_open: false,
            inspected: None,
            pending_kill: None,
            process_search: String::new(),
            process_sort: ProcessSort::Cpu,
            process_sort_descending: true,
            process_auto_refresh: true,
            focus_search: false,
            toast: None,
            minimize_applied: false,
            screen_changed_at: Instant::now(),
        }
    }

    pub fn set_screen(&mut self, screen: Screen) {
        if self.screen != screen {
            self.screen = screen;
            self.screen_changed_at = Instant::now();
        }
    }

    pub fn open_detail(&mut self, detail: DetailView) {
        self.detail = Some(detail);
    }

    pub fn inspect(&mut self, process: ProcessInfo) {
        self.inspected = Some(process);
    }

    pub fn request_terminate(&mut self, process: ProcessInfo) {
        self.pending_kill = Some(process);
    }

    pub fn confirm_termination(&mut self) {
        let Some(process) = self.pending_kill.take() else {
            return;
        };
        let outcome = self
            .processes
            .lock()
            .map(|mut manager| manager.terminate(process.pid, process.start_time))
            .unwrap_or_else(|_| TerminateOutcome::Failed("process table unavailable".to_owned()));
        match outcome {
            TerminateOutcome::Sent { pid, name } => {
                self.inspected = None;
                self.set_toast(
                    format!(
                        "Sent {} to {name} ({pid}).",
                        crate::platform::graceful_termination_label()
                    ),
                    ToastKind::Success,
                );
            }
            TerminateOutcome::Blocked { reason } => {
                self.set_toast(format!("Not allowed: {reason}."), ToastKind::Error);
            }
            TerminateOutcome::PermissionDenied => {
                self.set_toast(
                    "Permission denied. This process belongs to another user.".to_owned(),
                    ToastKind::Error,
                );
            }
            TerminateOutcome::NotFound => {
                self.inspected = None;
                self.set_toast(
                    "The process has already exited.".to_owned(),
                    ToastKind::Info,
                );
            }
            TerminateOutcome::Failed(message) => {
                self.set_toast(format!("Could not terminate: {message}."), ToastKind::Error);
            }
        }
        self.reload_processes();
    }

    pub fn cancel_termination(&mut self) {
        self.pending_kill = None;
    }

    pub fn set_toast(&mut self, message: String, kind: ToastKind) {
        self.toast = Some(Toast {
            message,
            kind,
            shown_at: Instant::now(),
        });
    }

    pub fn set_sort(&mut self, sort: ProcessSort) {
        if self.process_sort == sort {
            self.process_sort_descending = !self.process_sort_descending;
        } else {
            self.process_sort = sort;
            self.process_sort_descending = sort.default_descending();
        }
        self.reload_processes();
    }

    pub fn set_auto_refresh(&mut self, enabled: bool) {
        self.process_auto_refresh = enabled;
        self.engine.set_process_auto_refresh(enabled);
        self.reload_processes();
    }

    pub fn manual_refresh(&mut self) {
        self.engine.refresh_now();
        self.reload_processes();
    }

    pub fn reload_processes(&mut self) {
        let inspected_pid = self.inspected.as_ref().map(|process| process.pid);
        let (rows, total, age, inspected_now) = match self.processes.lock() {
            Ok(manager) => (
                manager.rows(
                    &self.process_search,
                    self.process_sort,
                    self.process_sort_descending,
                ),
                manager.process_count(),
                manager.refresh_age(),
                inspected_pid.and_then(|pid| manager.inspect(pid)),
            ),
            Err(_) => (Vec::new(), 0, None, None),
        };
        self.process_rows = rows;
        self.process_total = total;
        self.process_refresh_age = age;
        if let Some(pid) = inspected_pid {
            if let Some(process) = inspected_now {
                self.inspected = Some(process);
            } else if self
                .pending_kill
                .as_ref()
                .map(|pending| pending.pid != pid)
                .unwrap_or(true)
            {
                self.inspected = None;
                self.set_toast("The process has exited.".to_owned(), ToastKind::Info);
            }
        }
    }

    /// Persist settings, apply the new palette and update the engine cadence.
    pub fn apply_settings(&mut self, ctx: &Context) {
        self.config = self.config.clone().normalized();
        self.palette =
            Palette::for_accent(self.config.theme.dark_mode, self.config.theme.accent_color);
        theme::apply_style(ctx, self.palette);
        self.engine.set_interval(self.config.refresh_interval());
        self.engine
            .set_history_seconds(self.config.metrics.graph_history_seconds);
        self.style_key = (self.config.theme.dark_mode, self.config.theme.accent_color);
        if let Err(error) = self.config.save() {
            self.set_toast(
                format!("Could not save settings: {error}"),
                ToastKind::Error,
            );
        }
    }

    fn sync_theme(&mut self, ctx: &Context) {
        let key = (self.config.theme.dark_mode, self.config.theme.accent_color);
        if key != self.style_key {
            self.palette = Palette::for_accent(key.0, key.1);
            theme::apply_style(ctx, self.palette);
            self.style_key = key;
        }
    }

    fn apply_start_minimized(&mut self, ctx: &Context) {
        if self.minimize_applied {
            return;
        }
        self.minimize_applied = true;
        if self.config.display.start_minimized {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let (overview, processes, system, search, settings, refresh) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Num1),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Num2),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Num3),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::F),
                input.consume_key(egui::Modifiers::CTRL, egui::Key::Comma),
                input.consume_key(egui::Modifiers::NONE, egui::Key::F5),
            )
        });

        if overview {
            self.set_screen(Screen::Overview);
        }
        if processes {
            self.set_screen(Screen::Processes);
        }
        if system {
            self.set_screen(Screen::System);
        }
        if search {
            self.set_screen(Screen::Processes);
            self.focus_search = true;
        }
        if settings {
            self.settings_open = true;
        }
        if refresh {
            self.manual_refresh();
            self.set_toast("Metrics refreshed.".to_owned(), ToastKind::Info);
        }
    }
}

/// Scale wheel and trackpad deltas before egui turns them into scroll
/// offsets. The native step is 40 px, slightly less than one 46 px process
/// row, which made scrolling feel stuck. Ctrl/Cmd + wheel is UI zoom and
/// keeps its fine step.
fn scale_scroll_events(events: &mut [egui::Event], speed: f32) {
    if (speed - 1.0).abs() < f32::EPSILON {
        return;
    }
    for event in events {
        if let egui::Event::MouseWheel {
            delta, modifiers, ..
        } = event
        {
            if modifiers.matches_logically(egui::Modifiers::COMMAND) {
                continue;
            }
            *delta *= speed;
        }
    }
}

impl eframe::App for PulseApp {
    fn raw_input_hook(&mut self, _ctx: &Context, raw_input: &mut egui::RawInput) {
        scale_scroll_events(&mut raw_input.events, self.config.display.scroll_speed);
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.apply_start_minimized(ctx);
        self.sync_theme(ctx);
        self.handle_shortcuts(ctx);
        self.snapshot = self.engine.snapshot();
        self.reload_processes();

        ui::top_bar(self, ctx);
        ui::central(self, ctx);
        ui::modals(self, ctx);
        ui::toast(self, ctx);

        // A cheap fallback wake-up in case the engine callback is ever missed.
        ctx.request_repaint_after(Duration::from_millis(750));
    }
}

#[cfg(test)]
mod tests {
    use super::scale_scroll_events;
    use egui::{Event, Modifiers, MouseWheelUnit, Vec2};

    fn wheel(unit: MouseWheelUnit, y: f32, modifiers: Modifiers) -> Event {
        Event::MouseWheel {
            unit,
            delta: Vec2::new(0.0, y),
            modifiers,
        }
    }

    fn wheel_y(event: &Event) -> f32 {
        match event {
            Event::MouseWheel { delta, .. } => delta.y,
            _ => 0.0,
        }
    }

    #[test]
    fn scroll_speed_scales_wheel_and_trackpad_but_not_zoom() {
        let mut events = vec![
            wheel(MouseWheelUnit::Line, 1.0, Modifiers::NONE),
            wheel(MouseWheelUnit::Point, 15.0, Modifiers::NONE),
            wheel(MouseWheelUnit::Point, 15.0, Modifiers::COMMAND),
        ];
        scale_scroll_events(&mut events, 2.5);
        assert_eq!(wheel_y(&events[0]), 2.5);
        assert_eq!(wheel_y(&events[1]), 37.5);
        assert_eq!(wheel_y(&events[2]), 15.0);
    }

    #[test]
    fn default_scroll_speed_leaves_events_unchanged() {
        let mut events = vec![wheel(MouseWheelUnit::Line, 1.0, Modifiers::NONE)];
        scale_scroll_events(&mut events, 1.0);
        assert_eq!(wheel_y(&events[0]), 1.0);
    }
}
