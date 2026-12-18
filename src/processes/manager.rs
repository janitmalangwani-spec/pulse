//! Process listing, sorting, inspection and guarded termination.
//!
//! `sysinfo` supplies the process table. Termination is performed with
//! `kill(2)` after a set of safety checks so PULSE can never take down the
//! kernel, itself, its own parent chain or the display server from a stray
//! click. A graceful `SIGTERM` is used; PULSE never escalates to `SIGKILL` on
//! its own.

use std::collections::HashSet;
use std::time::{Duration, Instant};
use sysinfo::{
    Pid, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate, System, ThreadKind, UpdateKind,
    Users,
};

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub user: String,
    /// Share of the whole machine's CPU, 0–100. `sysinfo` reports per-core
    /// percentages, which are divided by the logical core count here so the
    /// process table adds up to the CPU card.
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub memory_percent: f64,
    pub status: String,
    pub command: String,
    pub runtime_seconds: u64,
    pub start_time: u64,
    pub parent_pid: Option<u32>,
    pub is_kernel_thread: bool,
    pub owned_by_user: bool,
    /// `Some` when PULSE refuses to terminate the process.
    pub blocked_reason: Option<String>,
}

impl ProcessInfo {
    pub fn can_terminate(&self) -> bool {
        self.blocked_reason.is_none()
    }

    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            "unknown"
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessSort {
    Cpu,
    Memory,
    Name,
    Pid,
    User,
}

impl ProcessSort {
    pub const ALL: [Self; 5] = [Self::Cpu, Self::Memory, Self::Name, Self::Pid, Self::User];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "Memory",
            Self::Name => "Name",
            Self::Pid => "PID",
            Self::User => "User",
        }
    }

    pub fn default_descending(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminateOutcome {
    Sent { pid: u32, name: String },
    Blocked { reason: String },
    PermissionDenied,
    NotFound,
    Failed(String),
}

pub struct ProcessManager {
    system: System,
    users: Users,
    processes: Vec<ProcessInfo>,
    core_count: f64,
    self_pid: u32,
    #[cfg(unix)]
    euid: u32,
    ancestors: HashSet<u32>,
    total_memory: u64,
    last_refresh: Option<Instant>,
}

impl ProcessManager {
    pub fn new() -> Self {
        let mut system = System::new();
        system.refresh_memory();
        let total_memory = system.total_memory();
        let self_pid = std::process::id();
        #[cfg(unix)]
        let euid = current_euid();
        let mut manager = Self {
            system,
            users: Users::new_with_refreshed_list(),
            processes: Vec::new(),
            core_count: available_cores() as f64,
            self_pid,
            #[cfg(unix)]
            euid,
            ancestors: HashSet::new(),
            total_memory,
            last_refresh: None,
        };
        manager.refresh();
        manager
    }

    /// Refresh the process table. Never panics: a transient `/proc` read
    /// failure leaves the previous table in place.
    pub fn refresh(&mut self) {
        self.system.refresh_memory();
        self.total_memory = self.system.total_memory();
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_cpu()
                .with_disk_usage()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::Always)
                .with_user(UpdateKind::Always),
        );
        self.ancestors = self.collect_ancestors();
        self.processes = self.build_processes();
        self.last_refresh = Some(Instant::now());
    }

    fn collect_ancestors(&self) -> HashSet<u32> {
        let mut ancestors = HashSet::new();
        let mut current = Some(Pid::from_u32(self.self_pid));
        while let Some(pid) = current {
            if !ancestors.insert(pid.as_u32()) {
                break;
            }
            current = self
                .system
                .process(pid)
                .and_then(|process| process.parent());
        }
        ancestors
    }

    fn build_processes(&self) -> Vec<ProcessInfo> {
        let core_count = self.core_count.max(1.0);
        let total_memory = self.total_memory.max(1);
        let mut processes = Vec::with_capacity(self.system.processes().len());

        for (pid, process) in self.system.processes() {
            let uid_ref = process.user_id();
            #[cfg(unix)]
            let uid = uid_ref.map(|uid| **uid);
            #[cfg(not(unix))]
            let _uid: Option<()> = None;
            #[cfg(unix)]
            let user = uid_ref
                .and_then(|uid| self.users.get_user_by_id(uid))
                .map(|user| user.name().to_owned())
                .or_else(|| uid.map(|uid| uid.to_string()))
                .unwrap_or_else(|| "—".to_owned());
            #[cfg(not(unix))]
            let user = uid_ref
                .and_then(|uid| self.users.get_user_by_id(uid))
                .map(|user| user.name().to_owned())
                .unwrap_or_else(|| "—".to_owned());

            let name = process.name().to_string_lossy().to_string();
            let exe = process
                .exe()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().to_string());
            let command = {
                let joined = process
                    .cmd()
                    .iter()
                    .map(|arg| arg.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                if joined.trim().is_empty() {
                    process
                        .exe()
                        .map(|path| path.to_string_lossy().to_string())
                        .unwrap_or_default()
                } else {
                    joined
                }
            };
            let is_kernel_thread = process.thread_kind() == Some(ThreadKind::Kernel);

            #[cfg(unix)]
            let owned_by_user = uid == Some(self.euid);
            #[cfg(not(unix))]
            let owned_by_user = true;

            let mut info = ProcessInfo {
                pid: pid.as_u32(),
                name: exe.unwrap_or(name),
                user,
                cpu_percent: (process.cpu_usage() as f64 / core_count).clamp(0.0, 100.0),
                memory_bytes: process.memory(),
                memory_percent: (process.memory() as f64 / total_memory as f64 * 100.0)
                    .clamp(0.0, 100.0),
                status: status_label(process.status()),
                command,
                runtime_seconds: process.run_time(),
                start_time: process.start_time(),
                parent_pid: process.parent().map(|pid| pid.as_u32()),
                is_kernel_thread,
                owned_by_user,
                blocked_reason: None,
            };
            info.blocked_reason = protection_reason(
                &info,
                self.self_pid,
                &self.ancestors,
                Some(process.status()),
            );
            processes.push(info);
        }

        processes.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.pid.cmp(&b.pid))
        });
        processes
    }

    pub fn rows(&self, query: &str, sort: ProcessSort, descending: bool) -> Vec<ProcessInfo> {
        sort_and_filter(&self.processes, query, sort, descending)
    }

    pub fn process_count(&self) -> usize {
        self.processes.len()
    }

    pub fn refresh_age(&self) -> Option<Duration> {
        self.last_refresh.map(|instant| instant.elapsed())
    }

    /// Send a graceful termination request after re-validating the process
    /// identity: `SIGTERM` on Unix, `taskkill` (without `/F`, so the process
    /// gets a chance to close cleanly) on Windows.
    pub fn terminate(&mut self, pid: u32, expected_start_time: u64) -> TerminateOutcome {
        let Some(process) = self.processes.iter().find(|process| process.pid == pid) else {
            return TerminateOutcome::NotFound;
        };
        if process.start_time != expected_start_time {
            // The PID was recycled between rendering and confirming.
            return TerminateOutcome::NotFound;
        }
        if let Some(reason) = &process.blocked_reason {
            return TerminateOutcome::Blocked {
                reason: reason.clone(),
            };
        }
        if process.status == "Zombie" || process.status == "Dead" {
            return TerminateOutcome::NotFound;
        }
        if pid > i32::MAX as u32 {
            return TerminateOutcome::Failed("invalid PID".to_owned());
        }

        #[cfg(unix)]
        {
            let result = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
            if result == 0 {
                TerminateOutcome::Sent {
                    pid,
                    name: process.name.clone(),
                }
            } else {
                let error = std::io::Error::last_os_error();
                match error.raw_os_error() {
                    Some(libc::EPERM) | Some(libc::EACCES) => TerminateOutcome::PermissionDenied,
                    Some(libc::ESRCH) => TerminateOutcome::NotFound,
                    _ => TerminateOutcome::Failed(error.to_string()),
                }
            }
        }

        #[cfg(not(unix))]
        {
            let output = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string()])
                .output();
            match output {
                Ok(output) if output.status.success() => TerminateOutcome::Sent {
                    pid,
                    name: process.name.clone(),
                },
                Ok(output) => match output.status.code() {
                    Some(5) => TerminateOutcome::PermissionDenied,
                    Some(128) => TerminateOutcome::NotFound,
                    Some(code) => TerminateOutcome::Failed(format!("taskkill exited with {code}")),
                    None => TerminateOutcome::Failed("taskkill was terminated".to_owned()),
                },
                Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
                    TerminateOutcome::PermissionDenied
                }
                Err(error) => TerminateOutcome::Failed(error.to_string()),
            }
        }
    }

    pub fn inspect(&self, pid: u32) -> Option<ProcessInfo> {
        self.processes
            .iter()
            .find(|process| process.pid == pid)
            .cloned()
    }
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(unix)]
fn current_euid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

fn available_cores() -> usize {
    std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
}

pub fn status_label(status: ProcessStatus) -> String {
    match status {
        ProcessStatus::Idle => "Idle",
        ProcessStatus::Run => "Running",
        ProcessStatus::Sleep => "Sleeping",
        ProcessStatus::Stop => "Stopped",
        ProcessStatus::Zombie => "Zombie",
        ProcessStatus::Tracing => "Tracing",
        ProcessStatus::Dead => "Dead",
        ProcessStatus::Wakekill => "Wakekill",
        ProcessStatus::Waking => "Waking",
        ProcessStatus::Parked => "Parked",
        ProcessStatus::LockBlocked => "Locked",
        ProcessStatus::UninterruptibleDiskSleep => "Disk sleep",
        ProcessStatus::Unknown(_) => "Unknown",
    }
    .to_owned()
}

/// Reason PULSE refuses to signal a process, if any. `status` allows the
/// zombie case to be rejected without another process-table lookup.
pub fn protection_reason(
    info: &ProcessInfo,
    self_pid: u32,
    ancestors: &HashSet<u32>,
    status: Option<ProcessStatus>,
) -> Option<String> {
    if info.is_kernel_thread {
        return Some("Kernel thread".to_owned());
    }
    if info.pid <= 2 {
        return Some("Critical system process".to_owned());
    }
    if info.pid == self_pid {
        return Some("PULSE itself".to_owned());
    }
    if ancestors.contains(&info.pid) {
        return Some("Parent of PULSE".to_owned());
    }
    if matches!(
        status,
        Some(ProcessStatus::Zombie) | Some(ProcessStatus::Dead)
    ) || matches!(info.status.as_str(), "Zombie" | "Dead")
    {
        return Some("Process has already exited".to_owned());
    }
    if is_critical_name(info.display_name()) {
        return Some("Critical system service".to_owned());
    }
    if is_display_server(info.display_name()) {
        return Some("Display server".to_owned());
    }
    if !info.owned_by_user {
        return Some("Owned by another user".to_owned());
    }
    None
}

fn is_critical_name(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    const CRITICAL: &[&str] = &[
        "systemd",
        "init",
        "kthreadd",
        "systemd-journal",
        "systemd-journald",
        "systemd-udevd",
        "systemd-logind",
        "systemd-resolved",
        "systemd-timesyn",
        "dbus-daemon",
        "dbus-broker",
        "polkitd",
        "udisksd",
        "networkmanager",
        "wpa_supplicant",
        "iwd",
        "pipewire",
        "pipewire-pulse",
        "wireplumber",
        "pulseaudio",
        "login",
        "sshd",
        "gdm",
        "gdm-session-wor",
        "sddm",
        "lightdm",
        "greetd",
        "ly",
        "seatd",
    ];
    CRITICAL.contains(&name.as_str())
}

fn is_display_server(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    const SERVERS: &[&str] = &[
        "hyprland",
        "gnome-shell",
        "kwin_wayland",
        "kwin_x11",
        "xorg",
        "xwayland",
        "sway",
        "wayfire",
        "labwc",
        "river",
        "niri",
        "cosmic-comp",
        "plasmashell",
        "xfce4-session",
        "lxsession",
    ];
    SERVERS.contains(&name.as_str())
}

pub fn sort_and_filter(
    processes: &[ProcessInfo],
    query: &str,
    sort: ProcessSort,
    descending: bool,
) -> Vec<ProcessInfo> {
    let query = query.trim().to_lowercase();
    let mut rows: Vec<ProcessInfo> = processes
        .iter()
        .filter(|process| {
            if query.is_empty() {
                return true;
            }
            process.name.to_lowercase().contains(&query)
                || process.pid.to_string().contains(&query)
                || process.user.to_lowercase().contains(&query)
                || process.command.to_lowercase().contains(&query)
        })
        .cloned()
        .collect();

    rows.sort_by(|a, b| {
        let ordering = match sort {
            ProcessSort::Cpu => a
                .cpu_percent
                .partial_cmp(&b.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal),
            ProcessSort::Memory => a.memory_bytes.cmp(&b.memory_bytes),
            ProcessSort::Name => a
                .name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.pid.cmp(&b.pid)),
            ProcessSort::Pid => a.pid.cmp(&b.pid),
            ProcessSort::User => a
                .user
                .to_lowercase()
                .cmp(&b.user.to_lowercase())
                .then_with(|| a.pid.cmp(&b.pid)),
        };
        let ordering = if descending {
            ordering.reverse()
        } else {
            ordering
        };
        // Keep the ordering deterministic when values tie.
        ordering.then_with(|| a.pid.cmp(&b.pid))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(pid: u32, name: &str, cpu: f64, memory: u64, user: &str) -> ProcessInfo {
        ProcessInfo {
            pid,
            name: name.to_owned(),
            user: user.to_owned(),
            cpu_percent: cpu,
            memory_bytes: memory,
            memory_percent: 1.0,
            status: "Sleeping".to_owned(),
            command: format!("{name} --flag"),
            runtime_seconds: 10,
            start_time: 1_000,
            parent_pid: None,
            is_kernel_thread: false,
            owned_by_user: true,
            blocked_reason: None,
        }
    }

    #[test]
    fn filters_by_name_pid_user_and_command() {
        let rows = vec![
            sample(41, "firefox", 5.0, 500, "janit"),
            sample(42, "code", 20.0, 900, "janit"),
            sample(43, "postgres", 1.0, 200, "postgres"),
        ];
        assert_eq!(
            sort_and_filter(&rows, "fire", ProcessSort::Cpu, true).len(),
            1
        );
        assert_eq!(
            sort_and_filter(&rows, "42", ProcessSort::Cpu, true).len(),
            1
        );
        assert_eq!(
            sort_and_filter(&rows, "postgres", ProcessSort::Name, false).len(),
            1
        );
        assert_eq!(
            sort_and_filter(&rows, "flag", ProcessSort::Name, false).len(),
            3
        );
    }

    #[test]
    fn sorts_cpu_and_memory_descending() {
        let rows = vec![
            sample(1, "a", 3.0, 900, "u"),
            sample(2, "b", 30.0, 100, "u"),
            sample(3, "c", 12.0, 500, "u"),
        ];
        let by_cpu = sort_and_filter(&rows, "", ProcessSort::Cpu, true);
        assert_eq!(by_cpu[0].pid, 2);
        assert_eq!(by_cpu[2].pid, 1);
        let by_memory = sort_and_filter(&rows, "", ProcessSort::Memory, true);
        assert_eq!(by_memory[0].pid, 1);
    }

    #[test]
    fn pid_one_and_self_are_protected() {
        let ancestors = HashSet::from([7_u32, 9_u32]);
        let mut info = sample(1, "systemd", 0.0, 0, "root");
        assert_eq!(
            protection_reason(&info, 100, &ancestors, None).as_deref(),
            Some("Critical system process")
        );
        info.pid = 100;
        assert_eq!(
            protection_reason(&info, 100, &ancestors, None).as_deref(),
            Some("PULSE itself")
        );
        info.pid = 9;
        assert_eq!(
            protection_reason(&info, 100, &ancestors, None).as_deref(),
            Some("Parent of PULSE")
        );
    }

    #[test]
    fn kernel_threads_display_servers_and_foreign_processes_are_blocked() {
        let mut kernel = sample(50, "kworker/0:1", 0.0, 0, "root");
        kernel.is_kernel_thread = true;
        assert_eq!(
            protection_reason(&kernel, 100, &HashSet::new(), None).as_deref(),
            Some("Kernel thread")
        );

        let compositor = sample(51, "Hyprland", 2.0, 100, "janit");
        assert_eq!(
            protection_reason(&compositor, 100, &HashSet::new(), None).as_deref(),
            Some("Display server")
        );

        let mut foreign = sample(52, "nginx", 2.0, 100, "root");
        foreign.owned_by_user = false;
        assert_eq!(
            protection_reason(&foreign, 100, &HashSet::new(), None).as_deref(),
            Some("Owned by another user")
        );
    }

    #[test]
    fn terminate_rejects_unknown_pids_without_signalling() {
        let mut manager = ProcessManager::new();
        assert_eq!(
            manager.terminate(0x7FFF_FFF0, 0),
            TerminateOutcome::NotFound
        );
    }

    #[test]
    fn live_manager_exposes_a_plausible_process_table() {
        let manager = ProcessManager::new();
        assert!(manager.process_count() > 1);
        let rows = manager.rows("", ProcessSort::Cpu, true);
        assert!(rows.iter().any(|row| row.pid == 1));
        assert!(rows.iter().all(|row| row.cpu_percent >= 0.0));
    }
}
