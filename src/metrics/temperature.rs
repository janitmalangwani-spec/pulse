//! Temperature sensors exposed by the kernel's hwmon interface.
//!
//! A missing sensor is a normal condition. PULSE never fabricates a
//! temperature, never opens privileged interfaces, and never treats a
//! package temperature as "the CPU" unless the chip is actually a CPU sensor.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SensorKind {
    Cpu,
    Gpu,
    Other,
}

impl SensorKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Gpu => "GPU",
            Self::Other => "Other",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TemperatureReading {
    pub sensor_name: String,
    pub label: String,
    pub temp_celsius: f64,
    pub temp_max: Option<f64>,
    pub temp_crit: Option<f64>,
    pub is_critical: bool,
    pub kind: SensorKind,
}

impl TemperatureReading {
    pub fn fahrenheit(&self) -> f64 {
        self.temp_celsius * 9.0 / 5.0 + 32.0
    }

    pub fn display(&self, celsius: bool) -> String {
        crate::format::format_temperature(self.temp_celsius, celsius)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TemperatureSnapshot {
    pub readings: Vec<TemperatureReading>,
    pub cpu_temperature_celsius: Option<f64>,
    pub gpu_temperature_celsius: Option<f64>,
}

#[cfg(unix)]
pub fn collect_temperatures() -> TemperatureSnapshot {
    collect_temperatures_from(Path::new("/sys/class/hwmon"))
}

/// Windows / non-Unix path: thermal sensors exposed by `sysinfo`'s native
/// component API. Labels vary by firmware, so classification is keyword-based.
#[cfg(not(unix))]
pub fn collect_temperatures() -> TemperatureSnapshot {
    let components = sysinfo::Components::new_with_refreshed_list();
    let mut readings = Vec::new();
    for component in components.list() {
        let Some(temp) = component.temperature() else {
            continue;
        };
        let label = component.label().to_owned();
        if !temp.is_finite() || !(-100.0..=300.0).contains(&temp) {
            continue;
        }
        let lower = label.to_ascii_lowercase();
        let kind = if lower.contains("cpu")
            || lower.contains("core")
            || lower.contains("package")
            || lower.contains("processor")
        {
            SensorKind::Cpu
        } else if lower.contains("gpu")
            || lower.contains("graphics")
            || lower.contains("nvidia")
            || lower.contains("radeon")
        {
            SensorKind::Gpu
        } else {
            SensorKind::Other
        };
        let temp_celsius = temp as f64;
        let temp_max = component.max().map(|value| value as f64);
        let temp_crit = component.critical().map(|value| value as f64);
        let threshold = temp_crit.or(temp_max);
        let is_critical = threshold
            .map(|threshold| temp_celsius >= threshold)
            .unwrap_or(false);
        readings.push(TemperatureReading {
            sensor_name: label.clone(),
            label,
            temp_celsius,
            temp_max,
            temp_crit,
            is_critical,
            kind,
        });
    }
    readings.sort_by(|a, b| {
        kind_order(a.kind)
            .cmp(&kind_order(b.kind))
            .then_with(|| a.sensor_name.cmp(&b.sensor_name))
    });
    let cpu_temperature_celsius = choose_cpu_temperature(&readings);
    let gpu_temperature_celsius = readings
        .iter()
        .find(|r| r.kind == SensorKind::Gpu)
        .map(|r| r.temp_celsius);
    TemperatureSnapshot {
        readings,
        cpu_temperature_celsius,
        gpu_temperature_celsius,
    }
}

/// Read every `tempN_input` below the hwmon root. Permission failures are
/// skipped silently (with no invented fallback value).
pub fn collect_temperatures_from(root: &Path) -> TemperatureSnapshot {
    let mut readings = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return TemperatureSnapshot::default();
    };

    for entry in entries.flatten() {
        let hwmon_path = entry.path();
        if !hwmon_path.is_dir() {
            continue;
        }
        let sensor_name = read_trimmed(&hwmon_path.join("name")).unwrap_or_else(|| {
            hwmon_path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "hwmon".to_owned())
        });
        let kind = classify_chip(&sensor_name);

        let Ok(files) = std::fs::read_dir(&hwmon_path) else {
            continue;
        };
        for file in files.flatten() {
            let fname = file.file_name().to_string_lossy().to_string();
            if !fname.starts_with("temp") || !fname.ends_with("_input") {
                continue;
            }
            let Some(index) = fname
                .trim_start_matches("temp")
                .trim_end_matches("_input")
                .parse::<u32>()
                .ok()
            else {
                continue;
            };
            let Some(raw) = read_trimmed(&file.path()).and_then(|s| s.parse::<f64>().ok()) else {
                continue;
            };
            let temp_celsius = raw / 1000.0;
            // hwmon also reports other millivolt / current channels under
            // unrelated prefixes; reject obvious garbage rather than display
            // it. Normal CPU/GPU sensors live far inside this range.
            if !(-100.0..=300.0).contains(&temp_celsius) {
                continue;
            }

            let label = read_trimmed(&hwmon_path.join(format!("temp{index}_label")))
                .unwrap_or_else(|| format!("temp{index}"));
            let temp_max = read_trimmed(&hwmon_path.join(format!("temp{index}_max")))
                .and_then(|s| s.parse::<f64>().ok())
                .map(|v| v / 1000.0);
            let temp_crit = read_trimmed(&hwmon_path.join(format!("temp{index}_crit")))
                .and_then(|s| s.parse::<f64>().ok())
                .map(|v| v / 1000.0);
            let threshold = temp_crit.or(temp_max);
            let is_critical = threshold.map(|t| temp_celsius >= t).unwrap_or(false);

            readings.push(TemperatureReading {
                sensor_name: sensor_name.clone(),
                label,
                temp_celsius,
                temp_max,
                temp_crit,
                is_critical,
                kind,
            });
        }
    }

    readings.sort_by(|a, b| {
        kind_order(a.kind)
            .cmp(&kind_order(b.kind))
            .then_with(|| a.sensor_name.cmp(&b.sensor_name))
            .then_with(|| a.label.cmp(&b.label))
    });

    let cpu_temperature_celsius = choose_cpu_temperature(&readings);
    let gpu_temperature_celsius = readings
        .iter()
        .find(|r| r.kind == SensorKind::Gpu)
        .map(|r| r.temp_celsius);

    TemperatureSnapshot {
        readings,
        cpu_temperature_celsius,
        gpu_temperature_celsius,
    }
}

fn kind_order(kind: SensorKind) -> u8 {
    match kind {
        SensorKind::Cpu => 0,
        SensorKind::Gpu => 1,
        SensorKind::Other => 2,
    }
}

pub fn classify_chip(name: &str) -> SensorKind {
    let name = name.to_ascii_lowercase();
    if name.contains("coretemp")
        || name.contains("k10temp")
        || name.contains("zenpower")
        || name.contains("k8temp")
        || name.contains("cpu_thermal")
        || name.contains("cpu-thermal")
        || name.contains("soc_thermal")
    {
        SensorKind::Cpu
    } else if name.contains("amdgpu")
        || name.contains("radeon")
        || name.contains("nouveau")
        || name.contains("nvidia")
        || name.contains("i915")
        || name.contains("xe")
    {
        SensorKind::Gpu
    } else {
        SensorKind::Other
    }
}

fn choose_cpu_temperature(readings: &[TemperatureReading]) -> Option<f64> {
    let cpu: Vec<&TemperatureReading> = readings
        .iter()
        .filter(|r| r.kind == SensorKind::Cpu)
        .collect();
    if cpu.is_empty() {
        return None;
    }

    // Package / Tctl / Tdie are the most representative single CPU readings.
    for needle in ["package", "tctl", "tdie"] {
        if let Some(reading) = cpu
            .iter()
            .find(|r| r.label.to_ascii_lowercase().contains(needle))
        {
            return Some(reading.temp_celsius);
        }
    }
    cpu.first().map(|r| r.temp_celsius)
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// Convenience for callers that only need a path-like display label.
pub fn sensor_source(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

#[allow(dead_code)]
fn hwmon_path_from(root: &Path, name: &str, index: u32) -> PathBuf {
    root.join(name).join(format!("temp{index}_input"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "pulse-hwmon-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let coretemp = base.join("hwmon0");
        fs::create_dir_all(&coretemp).unwrap();
        fs::write(coretemp.join("name"), "coretemp\n").unwrap();
        fs::write(coretemp.join("temp1_input"), "57000\n").unwrap();
        fs::write(coretemp.join("temp1_label"), "Package id 0\n").unwrap();
        fs::write(coretemp.join("temp1_crit"), "100000\n").unwrap();
        fs::write(coretemp.join("temp2_input"), "52000\n").unwrap();
        fs::write(coretemp.join("temp2_label"), "Core 0\n").unwrap();
        fs::write(coretemp.join("temp2_max"), "90000\n").unwrap();

        let acpi = base.join("hwmon1");
        fs::create_dir_all(&acpi).unwrap();
        fs::write(acpi.join("name"), "acpitz\n").unwrap();
        fs::write(acpi.join("temp1_input"), "27800\n").unwrap();
        base
    }

    #[test]
    fn reads_real_hwmon_readings_and_prefers_package() {
        let root = fixture();
        let snapshot = collect_temperatures_from(&root);
        assert_eq!(snapshot.readings.len(), 3);
        assert_eq!(snapshot.cpu_temperature_celsius, Some(57.0));
        let package = snapshot
            .readings
            .iter()
            .find(|r| r.label == "Package id 0")
            .unwrap();
        assert_eq!(package.kind, SensorKind::Cpu);
        assert_eq!(package.temp_crit, Some(100.0));
        assert!(!package.is_critical);
        assert_eq!(snapshot.gpu_temperature_celsius, None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn no_sensors_is_a_valid_state() {
        let root = std::env::temp_dir().join(format!("pulse-hwmon-empty-{}", std::process::id()));
        let snapshot = collect_temperatures_from(&root);
        assert!(snapshot.readings.is_empty());
        assert_eq!(snapshot.cpu_temperature_celsius, None);
    }

    #[test]
    fn classifies_gpu_chips_without_claiming_them_as_cpu() {
        assert_eq!(classify_chip("amdgpu"), SensorKind::Gpu);
        assert_eq!(classify_chip("coretemp"), SensorKind::Cpu);
        assert_eq!(classify_chip("acpitz"), SensorKind::Other);
    }
}
