//! CPU metrics from `/proc/stat` and cpufreq sysfs.
//!
//! Usage is computed from the delta between two `/proc/stat` samples. We parse
//! the kernel's counters directly rather than sampling only a single value:
//! the first sample of a process is not a meaningful utilization figure.

#[cfg(unix)]
use std::collections::HashMap;
#[cfg(unix)]
use std::collections::HashSet;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct CpuMetrics {
    pub overall_percent: f64,
    pub model: String,
    pub logical_cores: usize,
    pub physical_cores: Option<usize>,
    pub current_freq_mhz: Option<f64>,
    pub max_freq_mhz: Option<f64>,
    pub per_core: Vec<CpuCore>,
    pub temperature_celsius: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct CpuCore {
    pub id: usize,
    pub usage_percent: f64,
    pub frequency_mhz: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub total: u64,
    pub idle: u64,
}

#[cfg(unix)]
#[derive(Debug, Clone)]
struct CpuStatic {
    model: String,
    logical_cores: usize,
    physical_cores: Option<usize>,
    max_freq_mhz: Option<f64>,
}

/// Stateful CPU sampler. Constructing it primes the first `/proc/stat` read so
/// the first real snapshot (a fraction of a second later) already carries a
/// meaningful utilization value.
#[cfg(unix)]
pub struct CpuCollector {
    static_info: CpuStatic,
    previous: HashMap<String, CpuTimes>,
}

#[cfg(unix)]
impl CpuCollector {
    pub fn new() -> Self {
        let static_info = read_cpu_static();
        let previous = read_usage_times().into_iter().collect::<HashMap<_, _>>();
        Self {
            static_info,
            previous,
        }
    }

    /// Construct from explicit paths (fixtures / tests).
    pub fn from_dirs(proc_root: &Path, sys_cpu_root: &Path) -> Self {
        let static_info = read_cpu_static_from(proc_root, sys_cpu_root);
        let previous =
            parse_proc_stat(&std::fs::read_to_string(proc_root.join("stat")).unwrap_or_default())
                .into_iter()
                .collect();
        Self {
            static_info,
            previous,
        }
    }

    pub fn sample(&mut self) -> CpuMetrics {
        let content = std::fs::read_to_string("/proc/stat").unwrap_or_default();
        let current: Vec<(String, CpuTimes)> = parse_proc_stat(&content);
        let mut per_core = Vec::new();
        let mut overall = 0.0;

        for (key, times) in current {
            let usage = if let Some(previous) = self.previous.get(&key) {
                usage_from_delta(*previous, times)
            } else {
                0.0
            };
            if key == "all" {
                overall = usage;
            } else if let Ok(id) = key.parse::<usize>() {
                per_core.push(CpuCore {
                    id,
                    usage_percent: usage,
                    frequency_mhz: read_core_frequency(id),
                });
            }
            self.previous.insert(key, times);
        }

        // Drop stale cores if a CPU disappears (hotplug / VM resize).
        self.previous
            .retain(|key, _| current_key_exists(key, &per_core));

        per_core.sort_by_key(|c| c.id);
        let logical_cores = per_core.len().max(self.static_info.logical_cores);
        let frequencies: Vec<f64> = per_core.iter().filter_map(|c| c.frequency_mhz).collect();
        let current_freq_mhz = if frequencies.is_empty() {
            None
        } else {
            Some(frequencies.iter().sum::<f64>() / frequencies.len() as f64)
        };

        CpuMetrics {
            overall_percent: overall,
            model: self.static_info.model.clone(),
            logical_cores,
            physical_cores: self.static_info.physical_cores,
            current_freq_mhz,
            max_freq_mhz: self.static_info.max_freq_mhz,
            per_core,
            temperature_celsius: None,
        }
    }
}

/// Native CPU sampler for Windows and other non-Unix targets. Uses `sysinfo`
/// (which wraps the OS performance counters) instead of `/proc/stat`.
#[cfg(not(unix))]
pub struct CpuCollector {
    system: sysinfo::System,
    model: String,
    physical_cores: Option<usize>,
}

#[cfg(not(unix))]
impl CpuCollector {
    pub fn new() -> Self {
        use sysinfo::{CpuRefreshKind, RefreshKind, System};
        let mut system = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::everything()),
        );
        system.refresh_cpu_usage();
        let model = system
            .cpus()
            .first()
            .map(|cpu| cpu.brand().trim().to_owned())
            .unwrap_or_default();
        let physical_cores = system.physical_core_count();
        Self {
            system,
            model,
            physical_cores,
        }
    }

    /// Present for API parity with the Unix collector (tests / fixtures).
    pub fn from_dirs(_proc_root: &Path, _sys_cpu_root: &Path) -> Self {
        Self::new()
    }

    pub fn sample(&mut self) -> CpuMetrics {
        use sysinfo::CpuRefreshKind;
        self.system.refresh_cpu_usage();
        self.system.refresh_cpu_list(CpuRefreshKind::everything());
        let overall = f64::from(self.system.global_cpu_usage()).clamp(0.0, 100.0);
        let mut per_core = Vec::with_capacity(self.system.cpus().len());
        let mut frequencies = Vec::new();
        for (id, cpu) in self.system.cpus().iter().enumerate() {
            let frequency = if cpu.frequency() > 0 {
                let mhz = cpu.frequency() as f64;
                frequencies.push(mhz);
                Some(mhz)
            } else {
                None
            };
            per_core.push(CpuCore {
                id,
                usage_percent: f64::from(cpu.cpu_usage()).clamp(0.0, 100.0),
                frequency_mhz: frequency,
            });
        }
        let current_freq_mhz = if frequencies.is_empty() {
            None
        } else {
            Some(frequencies.iter().sum::<f64>() / frequencies.len() as f64)
        };
        let max_freq_mhz = frequencies
            .iter()
            .copied()
            .fold(None, |acc: Option<f64>, value| {
                Some(acc.map_or(value, |current| current.max(value)))
            });
        CpuMetrics {
            overall_percent: overall,
            model: self.model.clone(),
            logical_cores: self.system.cpus().len().max(1),
            physical_cores: self.physical_cores,
            current_freq_mhz,
            max_freq_mhz,
            per_core,
            temperature_celsius: None,
        }
    }
}

impl Default for CpuCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(unix)]
fn current_key_exists(key: &String, per_core: &[CpuCore]) -> bool {
    key == "all"
        || key
            .parse::<usize>()
            .map(|id| per_core.iter().any(|c| c.id == id))
            .unwrap_or(false)
}

/// Parse `/proc/stat` CPU rows into ("all" | "0" | "1" ..., times).
pub fn parse_proc_stat(content: &str) -> Vec<(String, CpuTimes)> {
    let mut rows = Vec::new();
    for line in content.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        if !name.starts_with("cpu") {
            continue;
        }
        let key = if name == "cpu" {
            "all".to_owned()
        } else {
            match name[3..].parse::<usize>() {
                Ok(id) => id.to_string(),
                Err(_) => continue,
            }
        };

        let values: Vec<u64> = fields
            .take(8) // user, nice, system, idle, iowait, irq, softirq, steal
            .filter_map(|v| v.parse::<u64>().ok())
            .collect();
        if values.len() < 4 {
            continue;
        }

        // guest time is already accounted for in user/nice, so it is excluded.
        let total = values.iter().sum();
        let idle = values[3] + values.get(4).copied().unwrap_or(0);
        rows.push((key, CpuTimes { total, idle }));
    }
    rows
}

pub fn usage_from_delta(previous: CpuTimes, current: CpuTimes) -> f64 {
    let total_delta = current.total.saturating_sub(previous.total);
    if total_delta == 0 {
        return 0.0;
    }
    let idle_delta = current.idle.saturating_sub(previous.idle).min(total_delta);
    ((total_delta - idle_delta) as f64 / total_delta as f64 * 100.0).clamp(0.0, 100.0)
}

#[cfg(unix)]
fn read_usage_times() -> Vec<(String, CpuTimes)> {
    let content = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    parse_proc_stat(&content)
}

#[cfg(unix)]
fn read_cpu_static() -> CpuStatic {
    let model = std::fs::read_to_string("/proc/cpuinfo")
        .map(|content| parse_cpuinfo_model(&content))
        .unwrap_or_default();
    let logical_cores = std::fs::read_to_string("/proc/stat")
        .map(|content| {
            parse_proc_stat(&content)
                .iter()
                .filter(|(key, _)| key != "all")
                .count()
        })
        .unwrap_or(1)
        .max(1);
    let physical_cores = read_physical_core_count(Path::new("/sys/devices/system/cpu"));
    let max_freq_mhz = read_max_frequency();
    CpuStatic {
        model,
        logical_cores,
        physical_cores,
        max_freq_mhz,
    }
}

#[cfg(unix)]
fn read_cpu_static_from(proc_root: &Path, sys_cpu_root: &Path) -> CpuStatic {
    let model = std::fs::read_to_string(proc_root.join("cpuinfo"))
        .map(|content| parse_cpuinfo_model(&content))
        .unwrap_or_default();
    let logical_cores = std::fs::read_to_string(proc_root.join("stat"))
        .map(|content| {
            parse_proc_stat(&content)
                .iter()
                .filter(|(key, _)| key != "all")
                .count()
        })
        .unwrap_or(1)
        .max(1);
    CpuStatic {
        model,
        logical_cores,
        physical_cores: read_physical_core_count(sys_cpu_root),
        max_freq_mhz: read_sysfs_khz(
            &sys_cpu_root
                .join("cpu0")
                .join("cpufreq")
                .join("cpuinfo_max_freq"),
        )
        .map(|khz| khz / 1000.0),
    }
}

pub fn parse_cpuinfo_model(content: &str) -> String {
    let mut processor = None;
    let mut hardware = None;
    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = collapse_whitespace(value.trim());
        if value.is_empty() {
            continue;
        }
        match key {
            "model name" | "Model" => return value,
            "Processor" => processor = Some(value),
            "Hardware" => hardware = Some(value),
            _ => {}
        }
    }
    processor.or(hardware).unwrap_or_default()
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(unix)]
fn read_physical_core_count(sys_cpu_root: &Path) -> Option<usize> {
    let mut pairs = HashSet::new();
    let entries = std::fs::read_dir(sys_cpu_root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("cpu") || !name[3..].chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let topology = entry.path().join("topology");
        let package = std::fs::read_to_string(topology.join("physical_package_id"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        let core = std::fs::read_to_string(topology.join("core_id"))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok());
        if let (Some(package), Some(core)) = (package, core) {
            pairs.insert((package, core));
        }
    }
    if pairs.is_empty() {
        None
    } else {
        Some(pairs.len())
    }
}

#[cfg(unix)]
fn read_max_frequency() -> Option<f64> {
    let base = Path::new("/sys/devices/system/cpu/cpu0/cpufreq");
    for file in ["cpuinfo_max_freq", "scaling_max_freq"] {
        if let Some(khz) = read_sysfs_khz(&base.join(file)) {
            return Some(khz / 1000.0);
        }
    }
    None
}

#[cfg(unix)]
fn read_core_frequency(core_id: usize) -> Option<f64> {
    let base = Path::new("/sys/devices/system/cpu")
        .join(format!("cpu{core_id}"))
        .join("cpufreq");
    for file in ["scaling_cur_freq", "cpuinfo_cur_freq"] {
        if let Some(khz) = read_sysfs_khz(&base.join(file)) {
            return Some(khz / 1000.0);
        }
    }
    None
}

#[cfg(unix)]
fn read_sysfs_khz(path: &Path) -> Option<f64> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| *v > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAT: &str = "\
cpu  120 0 40 200 10 0 2 0 0 0
cpu0 60 0 20 100 5 0 1 0 0 0
cpu1 60 0 20 100 5 0 1 0 0 0
intr 12345
";

    #[test]
    fn parses_overall_and_per_core_rows() {
        let rows = parse_proc_stat(STAT);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].0, "all");
        assert_eq!(rows[1].0, "0");
        assert_eq!(rows[1].1.total, 186);
        assert_eq!(rows[1].1.idle, 105);
    }

    #[test]
    fn usage_uses_idle_delta_only() {
        let before = CpuTimes {
            total: 100,
            idle: 40,
        };
        let after = CpuTimes {
            total: 200,
            idle: 90,
        };
        // 50 busy / 100 total = 50%
        assert!((usage_from_delta(before, after) - 50.0).abs() < 0.001);
        assert_eq!(usage_from_delta(after, after), 0.0);
    }

    #[test]
    fn counter_reset_is_not_a_negative_usage() {
        let before = CpuTimes {
            total: 500,
            idle: 200,
        };
        let after = CpuTimes { total: 10, idle: 5 };
        assert_eq!(usage_from_delta(before, after), 0.0);
    }

    #[test]
    fn cpu_model_handles_x86_and_arm_fields() {
        let x86 = "processor : 0\nmodel name : 11th Gen Intel(R) Core(TM) i3-1115G4 @ 3.00GHz\n";
        assert_eq!(
            parse_cpuinfo_model(x86),
            "11th Gen Intel(R) Core(TM) i3-1115G4 @ 3.00GHz"
        );
        let arm = "processor : 0\nProcessor : ARMv8 Processor rev 1\nHardware : Example SoC\n";
        assert_eq!(parse_cpuinfo_model(arm), "ARMv8 Processor rev 1");
    }
}
