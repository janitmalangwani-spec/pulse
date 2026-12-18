//! Static and slowly-changing system information.
//!
//! Everything here comes from documented kernel interfaces: `/etc/os-release`,
//! `/proc/sys`, `/proc/uptime`, `/proc/loadavg` and `/sys/class/power_supply`.
//! Values that a machine does not expose remain `None` and are rendered as
//! "N/A" rather than being guessed.

#[cfg(unix)]
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default)]
pub struct SystemMetrics {
    pub os_name: String,
    pub os_version: String,
    pub os_pretty: String,
    pub kernel_name: String,
    pub kernel_version: String,
    pub hostname: String,
    pub architecture: String,
    pub desktop: Option<String>,
    pub session_type: Option<String>,
    pub uptime_seconds: u64,
    pub boot_time_epoch: u64,
    pub load_average: Option<[f64; 3]>,
    pub battery: Option<BatteryInfo>,
    pub ac_online: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct BatteryInfo {
    pub name: String,
    pub status: BatteryStatus,
    pub capacity_percent: Option<f64>,
    pub energy_now_wh: Option<f64>,
    pub energy_full_wh: Option<f64>,
    pub design_wh: Option<f64>,
    pub power_w: Option<f64>,
    pub time_remaining_minutes: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryStatus {
    Charging,
    Discharging,
    Full,
    NotCharging,
    Unknown,
}

impl BatteryStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Charging => "Charging",
            Self::Discharging => "Discharging",
            Self::Full => "Fully charged",
            Self::NotCharging => "Not charging",
            Self::Unknown => "Unknown",
        }
    }
}

impl SystemMetrics {
    pub fn collect() -> Self {
        #[cfg(unix)]
        {
            let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
            let (os_name, os_version, os_pretty) = parse_os_release(&os_release);
            let kernel_version = read_trimmed(Path::new("/proc/sys/kernel/osrelease"))
                .unwrap_or_else(|| "Unknown".to_owned());
            let kernel_name = read_trimmed(Path::new("/proc/sys/kernel/ostype"))
                .unwrap_or_else(|| "Linux".into());
            let hostname = read_trimmed(Path::new("/proc/sys/kernel/hostname"))
                .unwrap_or_else(|| "localhost".to_owned());

            let (battery, ac_online) = collect_power(Path::new("/sys/class/power_supply"));

            let mut system = Self {
                os_name,
                os_version,
                os_pretty,
                kernel_name,
                kernel_version,
                hostname,
                architecture: std::env::consts::ARCH.to_owned(),
                desktop: std::env::var("XDG_CURRENT_DESKTOP")
                    .ok()
                    .filter(|value| !value.trim().is_empty()),
                session_type: std::env::var("XDG_SESSION_TYPE")
                    .ok()
                    .filter(|value| !value.trim().is_empty()),
                uptime_seconds: 0,
                boot_time_epoch: 0,
                load_average: None,
                battery,
                ac_online,
            };
            system.refresh_dynamic();
            system
        }
        #[cfg(not(unix))]
        {
            let os_name = sysinfo::System::name().unwrap_or_else(|| "Windows".to_owned());
            let os_version = sysinfo::System::os_version().unwrap_or_default();
            let os_pretty = sysinfo::System::long_os_version()
                .unwrap_or_else(|| format!("{os_name} {os_version}").trim().to_owned());
            let mut system = Self {
                os_name,
                os_version,
                os_pretty,
                kernel_name: os_label_for_platform().to_owned(),
                kernel_version: sysinfo::System::kernel_version()
                    .unwrap_or_else(|| "Unknown".to_owned()),
                hostname: sysinfo::System::host_name().unwrap_or_else(|| "localhost".to_owned()),
                architecture: std::env::consts::ARCH.to_owned(),
                desktop: None,
                session_type: None,
                uptime_seconds: 0,
                boot_time_epoch: 0,
                load_average: None,
                battery: None,
                ac_online: None,
            };
            system.refresh_dynamic();
            system
        }
    }

    /// Refresh uptime, boot time, load average and battery state. The battery
    /// is re-read because charge changes continuously; the rest is cheap.
    pub fn refresh_dynamic(&mut self) {
        #[cfg(unix)]
        {
            self.uptime_seconds = read_uptime_seconds();
            self.boot_time_epoch = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs().saturating_sub(self.uptime_seconds))
                .unwrap_or(0);
            self.load_average = read_load_average();
            let (battery, ac_online) = collect_power(Path::new("/sys/class/power_supply"));
            self.battery = battery;
            self.ac_online = ac_online;
        }
        #[cfg(not(unix))]
        {
            self.uptime_seconds = sysinfo::System::uptime();
            let boot = sysinfo::System::boot_time();
            self.boot_time_epoch = if boot > 0 {
                boot
            } else {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_secs().saturating_sub(self.uptime_seconds))
                    .unwrap_or(0)
            };
            let load = sysinfo::System::load_average();
            self.load_average = if load.one > 0.0 || load.five > 0.0 || load.fifteen > 0.0 {
                Some([load.one, load.five, load.fifteen])
            } else {
                None
            };
        }
    }

    pub fn uptime_label(&self) -> String {
        crate::format::format_uptime(self.uptime_seconds)
    }

    pub fn boot_time_label(&self) -> String {
        local_time_label(self.boot_time_epoch)
    }

    pub fn os_label(&self) -> String {
        if self.os_pretty.is_empty() {
            "Linux".to_owned()
        } else {
            self.os_pretty.clone()
        }
    }
}

/// Parse freedesktop `os-release`. Returns `(name, version, pretty)`.
pub fn parse_os_release(content: &str) -> (String, String, String) {
    let mut name = String::new();
    let mut version = String::new();
    let mut pretty = String::new();
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'').to_owned();
        match key.trim() {
            "NAME" => name = value,
            "VERSION_ID" => version = value,
            "PRETTY_NAME" => pretty = value,
            _ => {}
        }
    }
    if name.is_empty() {
        name = "Linux".to_owned();
    }
    if pretty.is_empty() {
        pretty = if version.is_empty() {
            name.clone()
        } else {
            format!("{name} {version}")
        };
    }
    (name, version, pretty)
}

#[cfg(not(unix))]
fn os_label_for_platform() -> &'static str {
    crate::platform::platform_name()
}

#[cfg(unix)]
fn read_uptime_seconds() -> u64 {
    std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|content| {
            content
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<f64>().ok())
        })
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| value as u64)
        .unwrap_or(0)
}

#[cfg(unix)]
fn read_load_average() -> Option<[f64; 3]> {
    let content = std::fs::read_to_string("/proc/loadavg").ok()?;
    let mut values = content.split_whitespace();
    let one = values.next()?.parse::<f64>().ok()?;
    let five = values.next()?.parse::<f64>().ok()?;
    let fifteen = values.next()?.parse::<f64>().ok()?;
    Some([one, five, fifteen])
}

/// Enumerate power supplies. Mains supplies only contribute AC state; the
/// first real battery is presented.
#[cfg(unix)]
fn collect_power(root: &Path) -> (Option<BatteryInfo>, Option<bool>) {
    let mut battery = None;
    let mut ac_online = None;
    let Ok(entries) = std::fs::read_dir(root) else {
        return (None, None);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(kind) = read_trimmed(&path.join("type")) else {
            continue;
        };
        match kind.as_str() {
            "Battery" if battery.is_none() => {
                battery = read_battery(&path);
            }
            "Mains" | "USB" if ac_online.is_none() => {
                ac_online = read_trimmed(&path.join("online"))
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(|value| value == 1);
            }
            _ => {}
        }
    }
    (battery, ac_online)
}

#[cfg(unix)]
fn read_battery(path: &Path) -> Option<BatteryInfo> {
    let name = read_trimmed(&path.join("model_name"))
        .filter(|model| !model.is_empty())
        .or_else(|| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "Battery".to_owned());
    let status = match read_trimmed(&path.join("status"))
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "charging" => BatteryStatus::Charging,
        "discharging" => BatteryStatus::Discharging,
        "full" => BatteryStatus::Full,
        "not charging" => BatteryStatus::NotCharging,
        _ => BatteryStatus::Unknown,
    };

    let capacity_percent =
        read_number(&path.join("capacity")).filter(|value| (0.0..=100.0).contains(value));

    // Energy is reported in microwatt-hours on Linux; charge-based batteries
    // expose microamp-hours plus voltage, which we convert to watt-hours.
    let voltage = read_number(&path.join("voltage_min_design"))
        .or_else(|| read_number(&path.join("voltage_now")));
    let energy_now_wh = read_energy_wh(path, "energy_now", voltage);
    let energy_full_wh = read_energy_wh(path, "energy_full", voltage);
    let design_wh = read_energy_wh(path, "energy_full_design", voltage);

    let power_w = read_number(&path.join("power_now"))
        .map(|microwatts| microwatts / 1_000_000.0)
        .or_else(|| {
            let current = read_number(&path.join("current_now"))?;
            let voltage = voltage?;
            Some(current / 1_000_000.0 * voltage / 1_000_000.0)
        })
        .filter(|value| *value > 0.0);

    let time_remaining_minutes = read_number(&path.join("time_to_empty_now"))
        .filter(|seconds| *seconds > 0.0)
        .map(|seconds| (seconds / 60.0).round() as u32)
        .or_else(|| {
            if status != BatteryStatus::Discharging {
                return None;
            }
            let hours = energy_now_wh? / power_w?;
            Some((hours * 60.0).round() as u32)
        });

    Some(BatteryInfo {
        name,
        status,
        capacity_percent,
        energy_now_wh,
        energy_full_wh,
        design_wh,
        power_w,
        time_remaining_minutes,
    })
}

#[cfg(unix)]
fn read_energy_wh(path: &Path, field: &str, voltage: Option<f64>) -> Option<f64> {
    if let Some(energy) = read_number(&path.join(field)) {
        return Some(energy / 1_000_000.0);
    }
    let charge_field = field.replace("energy", "charge");
    let charge = read_number(&path.join(charge_field))?;
    let voltage = voltage?;
    Some(charge / 1_000_000.0 * voltage / 1_000_000.0)
}

#[cfg(unix)]
fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(unix)]
fn read_number(path: &Path) -> Option<f64> {
    read_trimmed(path)?
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

/// Format a UNIX timestamp in the user's local timezone using libc.
#[cfg(unix)]
fn local_time_label(epoch: u64) -> String {
    if epoch == 0 {
        return "N/A".to_owned();
    }
    let timestamp = epoch.min(i64::MAX as u64) as libc::time_t;
    // SAFETY: localtime_r initializes the supplied tm on success and does not
    // retain any pointer to it. The timestamp and tm live for the whole call.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::localtime_r(&timestamp, &mut tm) };
    if result.is_null() {
        return "N/A".to_owned();
    }
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months
        .get(tm.tm_mon.clamp(0, 11) as usize)
        .copied()
        .unwrap_or("Jan");
    format!(
        "{} {} · {:02}:{:02}",
        month, tm.tm_mday, tm.tm_hour, tm.tm_min
    )
}

#[cfg(not(unix))]
fn local_time_label(_epoch: u64) -> String {
    "N/A".to_owned()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn parses_arch_and_omarchy_style_os_release() {
        let (name, version, pretty) = parse_os_release(
            "NAME=\"Omarchy\"\nPRETTY_NAME=\"Omarchy\"\nID=omarchy\nVERSION_ID=\"4.6.1\"\n",
        );
        assert_eq!(name, "Omarchy");
        assert_eq!(version, "4.6.1");
        assert_eq!(pretty, "Omarchy");
    }

    #[test]
    fn builds_a_pretty_name_when_missing() {
        let (_, _, pretty) = parse_os_release("NAME=\"Arch Linux\"\nVERSION_ID=\"2026.12\"\n");
        assert_eq!(pretty, "Arch Linux 2026.12");
        let (name, _, pretty) = parse_os_release("NAME=Linux\n");
        assert_eq!(name, "Linux");
        assert_eq!(pretty, "Linux");
    }

    #[test]
    fn reads_battery_capacity_status_and_energy() {
        let base = temp_dir("battery");
        let battery = base.join("BAT0");
        fs::create_dir_all(&battery).unwrap();
        fs::write(battery.join("type"), "Battery\n").unwrap();
        fs::write(battery.join("model_name"), "Test Cell\n").unwrap();
        fs::write(battery.join("status"), "Discharging\n").unwrap();
        fs::write(battery.join("capacity"), "72\n").unwrap();
        fs::write(battery.join("energy_now"), "30000000\n").unwrap();
        fs::write(battery.join("energy_full"), "50000000\n").unwrap();
        fs::write(battery.join("power_now"), "10000000\n").unwrap();

        let ac = base.join("AC");
        fs::create_dir_all(&ac).unwrap();
        fs::write(ac.join("type"), "Mains\n").unwrap();
        fs::write(ac.join("online"), "0\n").unwrap();

        let (battery, ac_online) = collect_power(&base);
        let battery = battery.unwrap();
        assert_eq!(battery.name, "Test Cell");
        assert_eq!(battery.status, BatteryStatus::Discharging);
        assert_eq!(battery.capacity_percent, Some(72.0));
        assert_eq!(battery.energy_now_wh, Some(30.0));
        assert_eq!(battery.energy_full_wh, Some(50.0));
        assert_eq!(battery.power_w, Some(10.0));
        assert_eq!(battery.time_remaining_minutes, Some(180));
        assert_eq!(ac_online, Some(false));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn absent_power_supply_is_not_an_error() {
        let base = temp_dir("no-battery");
        let (battery, ac) = collect_power(&base);
        assert!(battery.is_none());
        assert!(ac.is_none());
    }

    fn temp_dir(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "pulse-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
}
