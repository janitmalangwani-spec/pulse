//! Optional GPU telemetry.
//!
//! Intel and AMD are read from the kernel's DRM/sysfs interfaces. NVIDIA uses
//! `nvidia-smi` when it is installed. Every metric is optional: a missing
//! sensor, driver file or utility results in `None` (rendered as N/A), never in
//! a fabricated reading. GPU detection happens once; a GPU failure can never
//! prevent the rest of PULSE from starting.

use crate::metrics::temperature::TemperatureSnapshot;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GpuVendor {
    Intel,
    Amd,
    Nvidia,
    #[default]
    Unknown,
}

impl GpuVendor {
    pub fn label(self) -> &'static str {
        match self {
            Self::Intel => "Intel",
            Self::Amd => "AMD",
            Self::Nvidia => "NVIDIA",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GpuMetrics {
    pub model: String,
    pub vendor: GpuVendor,
    pub driver: String,
    pub pci_id: Option<String>,
    pub utilization_percent: Option<f64>,
    pub frequency_mhz: Option<f64>,
    pub memory_total_bytes: Option<u64>,
    pub memory_used_bytes: Option<u64>,
    pub temperature_celsius: Option<f64>,
    /// Human-readable origin of the dynamic values, e.g. "amdgpu sysfs".
    pub telemetry_source: Option<String>,
}

impl GpuMetrics {
    pub fn has_telemetry(&self) -> bool {
        self.utilization_percent.is_some()
            || self.frequency_mhz.is_some()
            || self.memory_total_bytes.is_some()
            || self.temperature_celsius.is_some()
    }

    pub fn memory_used_percent(&self) -> Option<f64> {
        match (self.memory_used_bytes, self.memory_total_bytes) {
            (Some(used), Some(total)) if total > 0 => {
                Some((used as f64 / total as f64 * 100.0).clamp(0.0, 100.0))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct GpuDevice {
    vendor: GpuVendor,
    model: String,
    driver: String,
    pci_id: Option<String>,
    card_path: Option<PathBuf>,
    nvidia_index: Option<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct NvidiaSample {
    name: String,
    utilization_percent: Option<f64>,
    memory_total_bytes: Option<u64>,
    memory_used_bytes: Option<u64>,
    temperature_celsius: Option<f64>,
    driver: String,
}

pub struct GpuCollector {
    devices: Vec<GpuDevice>,
    nvidia_available: bool,
    nvidia_samples: Vec<NvidiaSample>,
}

impl GpuCollector {
    pub fn new() -> Self {
        Self::with_sysfs_root(Path::new("/sys/class/drm"), true)
    }

    /// Test/inspection constructor. Set `probe_nvidia_smi` to false to keep a
    /// unit test entirely offline.
    pub fn with_sysfs_root(drm_root: &Path, probe_nvidia_smi: bool) -> Self {
        let pci_names = PciNames::load();
        let mut devices = detect_drm_devices(drm_root, &pci_names);

        let mut nvidia_samples = Vec::new();
        let mut nvidia_available = false;
        if probe_nvidia_smi && nvidia_smi_installed() {
            if let Some(samples) = query_nvidia_smi() {
                nvidia_available = true;
                nvidia_samples = samples;
            }
        }

        // Attach nvidia-smi GPUs to Drm devices where possible. Additional SMI
        // entries (multi-GPU machines, PRIME setups) are represented too.
        if !nvidia_samples.is_empty() {
            let mut unused: Vec<usize> = (0..nvidia_samples.len()).collect();
            for device in &mut devices {
                if device.vendor == GpuVendor::Nvidia && !unused.is_empty() {
                    let index = unused.remove(0);
                    device.nvidia_index = Some(index);
                    if let Some(sample) = nvidia_samples.get(index) {
                        if !sample.name.is_empty() {
                            device.model = sample.name.clone();
                        }
                        if !sample.driver.is_empty() {
                            device.driver = sample.driver.clone();
                        }
                    }
                }
            }
            for index in unused {
                if let Some(sample) = nvidia_samples.get(index) {
                    devices.push(GpuDevice {
                        vendor: GpuVendor::Nvidia,
                        model: sample.name.clone(),
                        driver: sample.driver.clone(),
                        pci_id: None,
                        card_path: None,
                        nvidia_index: Some(index),
                    });
                }
            }
        }

        Self {
            devices,
            nvidia_available,
            nvidia_samples,
        }
    }

    pub fn sample(&mut self, temperatures: &TemperatureSnapshot) -> Vec<GpuMetrics> {
        if self.nvidia_available
            && self
                .devices
                .iter()
                .any(|device| device.nvidia_index.is_some())
        {
            if let Some(samples) = query_nvidia_smi() {
                self.nvidia_samples = samples;
            }
        }

        let mut metrics = Vec::with_capacity(self.devices.len());
        for device in &self.devices {
            let mut gpu = GpuMetrics {
                model: device.model.clone(),
                vendor: device.vendor,
                driver: device.driver.clone(),
                pci_id: device.pci_id.clone(),
                ..Default::default()
            };

            if let Some(card_path) = &device.card_path {
                fill_sysfs_telemetry(&mut gpu, card_path);
            }

            if let Some(index) = device.nvidia_index {
                if let Some(sample) = self.nvidia_samples.get(index) {
                    if gpu.model.is_empty() {
                        gpu.model = sample.name.clone();
                    }
                    if sample.utilization_percent.is_some() {
                        gpu.utilization_percent = sample.utilization_percent;
                    }
                    if gpu.memory_total_bytes.is_none() {
                        gpu.memory_total_bytes = sample.memory_total_bytes;
                    }
                    if gpu.memory_used_bytes.is_none() {
                        gpu.memory_used_bytes = sample.memory_used_bytes;
                    }
                    if sample.temperature_celsius.is_some() {
                        gpu.temperature_celsius = sample.temperature_celsius;
                    }
                    if gpu.telemetry_source.is_none() {
                        gpu.telemetry_source = Some("nvidia-smi".to_owned());
                    }
                }
            }

            // If a kernel hwmon GPU sensor exists, it is a valid fallback for
            // a temperature that the driver-specific interface did not expose.
            if gpu.temperature_celsius.is_none() {
                gpu.temperature_celsius = temperatures.gpu_temperature_celsius;
            }

            metrics.push(gpu);
        }
        metrics
    }

    pub fn detected_count(&self) -> usize {
        self.devices.len()
    }
}

impl Default for GpuCollector {
    fn default() -> Self {
        Self::new()
    }
}

fn detect_drm_devices(root: &Path, pci_names: &PciNames) -> Vec<GpuDevice> {
    let mut devices = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return devices;
    };

    let mut cards: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
                .map(|name| {
                    name.strip_prefix("card")
                        .map(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        })
        .collect();
    cards.sort();

    for card in cards {
        let device = card.join("device");
        let vendor_id = read_trimmed(&device.join("vendor"));
        let device_id = read_trimmed(&device.join("device"));
        let Some(vendor_id) = vendor_id else { continue };
        let Some(device_id) = device_id else { continue };

        let vendor = vendor_from_id(&vendor_id);
        // Skip display-only virtual connectors with no PCI device.
        if vendor == GpuVendor::Unknown && !device.exists() {
            continue;
        }
        let driver = device_driver(&device).unwrap_or_else(|| default_driver(vendor).to_owned());
        let pci_id = Some(format!("{vendor_id}:{device_id}"));
        let model = pci_names
            .lookup(&vendor_id, &device_id)
            .unwrap_or_else(|| fallback_model(vendor, &vendor_id, &device_id));

        // Do not show the same PCI device twice if the kernel exposes multiple
        // DRM cards for it.
        if devices
            .iter()
            .any(|existing: &GpuDevice| existing.pci_id == pci_id)
        {
            continue;
        }

        devices.push(GpuDevice {
            vendor,
            model,
            driver,
            pci_id,
            card_path: Some(card),
            nvidia_index: None,
        });
    }

    // Prefer discrete GPUs first, then stable device order.
    devices.sort_by_key(|device| match device.vendor {
        GpuVendor::Nvidia => 0,
        GpuVendor::Amd => 1,
        GpuVendor::Intel => 2,
        GpuVendor::Unknown => 3,
    });
    devices
}

fn fill_sysfs_telemetry(gpu: &mut GpuMetrics, card_path: &Path) {
    let device = card_path.join("device");
    let mut source = None;

    if let Some(value) = read_number(&device.join("gpu_busy_percent")) {
        gpu.utilization_percent = Some(value.clamp(0.0, 100.0));
        source = Some("amdgpu sysfs".to_owned());
    }
    if let Some(bytes) = read_number_u64(&device.join("mem_info_vram_total")) {
        gpu.memory_total_bytes = Some(bytes);
        source = Some("amdgpu sysfs".to_owned());
    }
    if let Some(bytes) = read_number_u64(&device.join("mem_info_vram_used")) {
        gpu.memory_used_bytes = Some(bytes);
        source = Some("amdgpu sysfs".to_owned());
    }

    for candidate in [
        card_path.join("gt/gt0/rps_act_freq_mhz"),
        card_path.join("gt/gt0/rps_cur_freq_mhz"),
        device.join("gt_cur_freq_mhz"),
        device.join("tile0/gt0/freq0/cur_freq"),
        card_path.join("device/tile0/gt0/freq0/cur_freq"),
    ] {
        if let Some(value) = read_number(&candidate).filter(|value| *value > 0.0) {
            gpu.frequency_mhz = Some(value);
            source = Some("DRM sysfs".to_owned());
            break;
        }
    }

    if gpu.utilization_percent.is_none() {
        if let Some(value) = read_radeon_sclk(&device.join("pp_dpm_sclk")) {
            gpu.frequency_mhz = Some(value);
            source = Some("amdgpu sysfs".to_owned());
        }
    }

    if gpu.temperature_celsius.is_none() {
        gpu.temperature_celsius = read_hwmon_temperature(&device);
        if gpu.temperature_celsius.is_some() {
            source = Some("hwmon".to_owned());
        }
    }

    if gpu.telemetry_source.is_none() {
        gpu.telemetry_source = source;
    }
}

fn read_hwmon_temperature(device: &Path) -> Option<f64> {
    let hwmon_entries = std::fs::read_dir(device.join("hwmon")).ok()?;
    for entry in hwmon_entries.flatten() {
        let base = entry.path();
        if let Some(raw) = read_number(&base.join("temp1_input")) {
            return Some(raw / 1000.0);
        }
    }
    None
}

fn read_radeon_sclk(path: &Path) -> Option<f64> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if line.contains('*') {
            let value = line.split_whitespace().last()?;
            let mhz = value.trim_end_matches("Mhz").trim_end_matches("MHz");
            if let Ok(mhz) = mhz.parse::<f64>() {
                return Some(mhz);
            }
        }
    }
    None
}

fn read_number(path: &Path) -> Option<f64> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn read_number_u64(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn read_trimmed(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn device_driver(device: &Path) -> Option<String> {
    let link = std::fs::read_link(device.join("driver")).ok()?;
    link.file_name()
        .map(|name| name.to_string_lossy().to_string())
}

pub fn vendor_from_id(vendor_id: &str) -> GpuVendor {
    match vendor_id
        .trim()
        .trim_start_matches("0x")
        .to_ascii_lowercase()
        .as_str()
    {
        "8086" => GpuVendor::Intel,
        "1002" | "1022" => GpuVendor::Amd,
        "10de" => GpuVendor::Nvidia,
        _ => GpuVendor::Unknown,
    }
}

fn default_driver(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Intel => "i915 / xe",
        GpuVendor::Amd => "amdgpu",
        GpuVendor::Nvidia => "nvidia",
        GpuVendor::Unknown => "unknown",
    }
}

fn fallback_model(vendor: GpuVendor, vendor_id: &str, device_id: &str) -> String {
    match vendor {
        GpuVendor::Intel => format!("Intel Graphics ({vendor_id}:{device_id})"),
        GpuVendor::Amd => format!("AMD Radeon Graphics ({vendor_id}:{device_id})"),
        GpuVendor::Nvidia => format!("NVIDIA GPU ({vendor_id}:{device_id})"),
        GpuVendor::Unknown => format!("Graphics device ({vendor_id}:{device_id})"),
    }
}

/// Minimal parser for the local pci.ids database. If the database is absent we
/// show the PCI ID rather than guessing a marketing name.
#[derive(Debug, Default)]
struct PciNames {
    entries: Vec<(String, String, String)>,
}

impl PciNames {
    fn load() -> Self {
        for path in [
            "/usr/share/hwdata/pci.ids",
            "/usr/share/misc/pci.ids",
            "/usr/share/pci.ids",
            "/var/lib/pciutils/pci.ids",
        ] {
            if let Ok(content) = std::fs::read_to_string(path) {
                return Self::parse(&content);
            }
        }
        Self::default()
    }

    fn parse(content: &str) -> Self {
        let mut entries = Vec::new();
        let mut vendor: Option<(String, String)> = None;
        for line in content.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            if !line.starts_with('\t') && !line.starts_with(' ') {
                if line.starts_with("C ") {
                    vendor = None;
                    continue;
                }
                let mut fields = line.splitn(2, char::is_whitespace);
                let Some(id) = fields.next() else { continue };
                let Some(name) = fields.next() else { continue };
                if id.len() == 4 && id.chars().all(|c| c.is_ascii_hexdigit()) {
                    vendor = Some((id.to_ascii_lowercase(), name.trim().to_owned()));
                } else {
                    vendor = None;
                }
            } else if let Some((vendor_id, vendor_name)) = &vendor {
                let trimmed = line.trim_start();
                let mut fields = trimmed.splitn(2, char::is_whitespace);
                let Some(id) = fields.next() else { continue };
                let Some(name) = fields.next() else { continue };
                if id.len() == 4 && id.chars().all(|c| c.is_ascii_hexdigit()) {
                    entries.push((
                        vendor_id.clone(),
                        id.to_ascii_lowercase(),
                        format!("{vendor_name} {}", name.trim()),
                    ));
                }
            }
        }
        Self { entries }
    }

    fn lookup(&self, vendor_id: &str, device_id: &str) -> Option<String> {
        let vendor_id = vendor_id
            .trim()
            .trim_start_matches("0x")
            .to_ascii_lowercase();
        let device_id = device_id
            .trim()
            .trim_start_matches("0x")
            .to_ascii_lowercase();
        self.entries
            .iter()
            .find(|(vendor, device, _)| *vendor == vendor_id && *device == device_id)
            .map(|(_, _, name)| name.clone())
    }
}

fn nvidia_smi_installed() -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join("nvidia-smi");
        candidate.is_file()
    })
}

fn query_nvidia_smi() -> Option<Vec<NvidiaSample>> {
    let output = std::process::Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,utilization.gpu,memory.total,memory.used,temperature.gpu,driver_version",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        tracing::debug!(status = ?output.status, "nvidia-smi query failed");
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let samples = parse_nvidia_smi_output(&text);
    if samples.is_empty() {
        None
    } else {
        Some(samples)
    }
}

pub fn parse_nvidia_smi_output(text: &str) -> Vec<NvidiaSample> {
    let mut samples = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() < 6 {
            continue;
        }
        let parse_f64 = |value: &str| value.parse::<f64>().ok().filter(|v| v.is_finite());
        let parse_mib = |value: &str| {
            value
                .parse::<u64>()
                .ok()
                .map(|mib| mib.saturating_mul(1024 * 1024))
        };
        samples.push(NvidiaSample {
            name: fields[0].to_owned(),
            utilization_percent: parse_f64(fields[1]).map(|v| v.clamp(0.0, 100.0)),
            memory_total_bytes: parse_mib(fields[2]),
            memory_used_bytes: parse_mib(fields[3]),
            temperature_celsius: parse_f64(fields[4]),
            driver: fields[5].to_owned(),
        });
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    const NVIDIA_CSV: &str = "\
NVIDIA GeForce RTX 3060, 14, 12288, 512, 42, 550.54
NVIDIA GeForce RTX 3060, [N/A], [N/A], [N/A], [N/A], 550.54
";

    #[test]
    fn parses_nvidia_smi_csv_and_preserves_missing_values() {
        let samples = parse_nvidia_smi_output(NVIDIA_CSV);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].name, "NVIDIA GeForce RTX 3060");
        assert_eq!(samples[0].utilization_percent, Some(14.0));
        assert_eq!(samples[0].memory_total_bytes, Some(12288 * 1024 * 1024));
        assert_eq!(samples[0].temperature_celsius, Some(42.0));
        assert_eq!(samples[1].utilization_percent, None);
        assert_eq!(samples[1].memory_used_bytes, None);
    }

    #[test]
    fn maps_pci_vendor_ids() {
        assert_eq!(vendor_from_id("0x8086"), GpuVendor::Intel);
        assert_eq!(vendor_from_id("1002"), GpuVendor::Amd);
        assert_eq!(vendor_from_id("10de"), GpuVendor::Nvidia);
        assert_eq!(vendor_from_id("1234"), GpuVendor::Unknown);
    }

    #[test]
    fn parses_the_pci_database() {
        let content = "\
8086  Intel Corporation
\t9a78  Tiger Lake-LP GT2 [UHD Graphics G4]
\t9b21  Comet Lake-U GT2 [UHD Graphics 620]
C 03  Display controller
\t00  VGA compatible controller
";
        let names = PciNames::parse(content);
        assert_eq!(
            names.lookup("8086", "9a78").unwrap(),
            "Intel Corporation Tiger Lake-LP GT2 [UHD Graphics G4]"
        );
        assert_eq!(names.lookup("8086", "ffff"), None);
    }

    #[test]
    fn gpu_memory_percentage_is_optional_and_correct() {
        let gpu = GpuMetrics {
            vendor: GpuVendor::Amd,
            memory_total_bytes: Some(1000),
            memory_used_bytes: Some(250),
            ..Default::default()
        };
        assert_eq!(gpu.memory_used_percent(), Some(25.0));
        assert_eq!(GpuMetrics::default().memory_used_percent(), None);
        assert!(!GpuMetrics::default().has_telemetry());
    }
}
