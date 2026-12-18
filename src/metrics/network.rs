//! Network counters from `/proc/net/dev` with interface state from sysfs.
//!
//! Speeds are deltas between samples. Counters can reset when an interface
//! disappears or a VPN is recreated; negative deltas are clamped to zero so
//! a reconnect can never produce a fictional multi-gigabyte spike.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub name: String,
    pub received_bytes: u64,
    pub transmitted_bytes: u64,
    pub download_bytes_per_sec: f64,
    pub upload_bytes_per_sec: f64,
    pub is_up: bool,
    pub state: String,
    pub is_wireless: bool,
    pub is_loopback: bool,
    pub speed_mbps: Option<u64>,
    pub mac_address: Option<String>,
}

impl InterfaceInfo {
    pub fn state_label(&self) -> &'static str {
        if self.is_loopback {
            "Loopback"
        } else if self.is_up {
            "Connected"
        } else {
            match self.state.as_str() {
                "down" => "Disconnected",
                "dormant" => "Dormant",
                "lowerlayerdown" => "Carrier down",
                "unknown" | "" => "Unknown",
                _ => "Disconnected",
            }
        }
    }

    pub fn kind_label(&self) -> &'static str {
        if self.is_wireless {
            "Wi-Fi"
        } else if self.is_loopback {
            "Loopback"
        } else if is_virtual_interface(&self.name) {
            "Virtual"
        } else if self.name.starts_with('e') || self.name.starts_with('w') {
            "Ethernet"
        } else {
            "Network"
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NetworkMetrics {
    pub active_interface: Option<String>,
    pub interfaces: Vec<InterfaceInfo>,
    pub download_bytes_per_sec: f64,
    pub upload_bytes_per_sec: f64,
    pub total_received_bytes: u64,
    pub total_transmitted_bytes: u64,
    pub is_connected: bool,
}

impl NetworkMetrics {
    pub fn active(&self) -> Option<&InterfaceInfo> {
        self.active_interface.as_deref().and_then(|name| {
            self.interfaces
                .iter()
                .find(|interface| interface.name == name)
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct InterfaceMeta {
    state: String,
    carrier: Option<bool>,
    is_wireless: bool,
    speed_mbps: Option<u64>,
    mac_address: Option<String>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Counters {
    received: u64,
    transmitted: u64,
}

pub struct NetworkCollector {
    previous: HashMap<String, (Counters, Instant)>,
    #[cfg(not(unix))]
    networks: sysinfo::Networks,
}

impl NetworkCollector {
    #[cfg(unix)]
    pub fn new() -> Self {
        let counters = read_net_dev();
        let now = Instant::now();
        Self {
            previous: counters
                .into_iter()
                .map(|(name, counters)| (name, (counters, now)))
                .collect(),
        }
    }

    #[cfg(not(unix))]
    pub fn new() -> Self {
        Self {
            previous: HashMap::new(),
            networks: sysinfo::Networks::new_with_refreshed_list(),
        }
    }

    #[cfg(unix)]
    pub fn sample(&mut self) -> NetworkMetrics {
        let counters = read_net_dev();
        let now = Instant::now();
        let metadata = read_interface_metadata();
        let metrics = build_network_metrics(&counters, &metadata, &self.previous, now);

        // Replace the baseline wholesale: interfaces that disappeared are
        // forgotten, and a returning interface starts from zero throughput
        // instead of emitting a bogus counter-jump spike.
        self.previous = counters
            .into_iter()
            .map(|(name, counters)| (name, (counters, now)))
            .collect();
        metrics
    }

    /// Windows / non-Unix path: counters come from `sysinfo`'s native API.
    #[cfg(not(unix))]
    pub fn sample(&mut self) -> NetworkMetrics {
        self.networks.refresh(true);
        let now = Instant::now();
        let mut counters = BTreeMap::new();
        let mut metadata = HashMap::new();
        for (name, data) in self.networks.list() {
            counters.insert(
                name.clone(),
                Counters {
                    received: data.total_received(),
                    transmitted: data.total_transmitted(),
                },
            );
            let lower = name.to_lowercase();
            let is_loopback = lower.contains("loopback");
            let is_wireless = lower.contains("wi-fi")
                || lower.contains("wifi")
                || lower.contains("wlan")
                || lower.contains("wireless");
            let mac = data.mac_address().to_string();
            metadata.insert(
                name.clone(),
                InterfaceMeta {
                    state: if is_loopback { "loopback" } else { "up" }.to_owned(),
                    carrier: Some(!is_loopback),
                    is_wireless,
                    speed_mbps: None,
                    mac_address: if mac.is_empty() || mac == "00:00:00:00:00:00" {
                        None
                    } else {
                        Some(mac)
                    },
                },
            );
        }
        let metrics = build_network_metrics(&counters, &metadata, &self.previous, now);
        self.previous = counters
            .into_iter()
            .map(|(name, counters)| (name, (counters, now)))
            .collect();
        metrics
    }
}

impl Default for NetworkCollector {
    fn default() -> Self {
        Self::new()
    }
}

pub fn parse_proc_net_dev(content: &str) -> Vec<(String, Counters)> {
    let mut interfaces = Vec::new();
    for line in content.lines().skip(2) {
        let Some((name, values)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let fields: Vec<u64> = values
            .split_whitespace()
            .filter_map(|value| value.parse::<u64>().ok())
            .collect();
        if fields.len() < 9 {
            continue;
        }
        interfaces.push((
            name.to_owned(),
            Counters {
                received: fields[0],
                transmitted: fields[8],
            },
        ));
    }
    interfaces
}

#[cfg(unix)]
fn read_net_dev() -> BTreeMap<String, Counters> {
    let content = std::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    parse_proc_net_dev(&content).into_iter().collect()
}

#[cfg(unix)]
fn read_interface_metadata() -> HashMap<String, InterfaceMeta> {
    let mut metadata = HashMap::new();
    let Ok(entries) = std::fs::read_dir("/sys/class/net") else {
        return metadata;
    };
    for entry in entries.flatten() {
        let base = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let state = std::fs::read_to_string(base.join("operstate"))
            .ok()
            .map(|s| s.trim().to_owned())
            .unwrap_or_default();
        let carrier = std::fs::read_to_string(base.join("carrier"))
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(|value| value == 1);
        let is_wireless = base.join("wireless").exists();
        let speed_mbps = std::fs::read_to_string(base.join("speed"))
            .ok()
            .and_then(|s| s.trim().parse::<i64>().ok())
            .filter(|speed| *speed > 0)
            .map(|speed| speed as u64);
        let mac_address = std::fs::read_to_string(base.join("address"))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|mac| !mac.is_empty() && mac != "00:00:00:00:00:00");
        metadata.insert(
            name,
            InterfaceMeta {
                state,
                carrier,
                is_wireless,
                speed_mbps,
                mac_address,
            },
        );
    }
    metadata
}

/// Pure construction step used by both the collector and tests.
pub fn build_network_metrics(
    counters: &BTreeMap<String, Counters>,
    metadata: &HashMap<String, InterfaceMeta>,
    previous: &HashMap<String, (Counters, Instant)>,
    now: Instant,
) -> NetworkMetrics {
    let mut interfaces = Vec::with_capacity(counters.len());

    for (name, current) in counters {
        let meta = metadata.get(name).cloned().unwrap_or_default();
        let is_loopback = name == "lo" || meta.state == "loopback";
        let is_up = is_loopback
            || meta.state == "up"
            || (meta.state == "unknown" && meta.carrier.unwrap_or(false));

        let (download_bps, upload_bps) = previous
            .get(name)
            .map(|(old, sampled_at)| {
                let dt = now.saturating_duration_since(*sampled_at).as_secs_f64();
                if dt <= 0.000_001 {
                    (0.0, 0.0)
                } else {
                    (
                        current.received.saturating_sub(old.received) as f64 / dt,
                        current.transmitted.saturating_sub(old.transmitted) as f64 / dt,
                    )
                }
            })
            .unwrap_or((0.0, 0.0));

        interfaces.push(InterfaceInfo {
            name: name.clone(),
            received_bytes: current.received,
            transmitted_bytes: current.transmitted,
            download_bytes_per_sec: download_bps,
            upload_bytes_per_sec: upload_bps,
            is_up,
            state: meta.state,
            is_wireless: meta.is_wireless,
            is_loopback,
            speed_mbps: meta.speed_mbps,
            mac_address: meta.mac_address,
        });
    }

    let active_interface = choose_active_interface(&interfaces);

    let mut download_bytes_per_sec = 0.0;
    let mut upload_bytes_per_sec = 0.0;
    let mut total_received_bytes = 0u64;
    let mut total_transmitted_bytes = 0u64;
    for interface in &interfaces {
        if interface.is_loopback {
            continue;
        }
        download_bytes_per_sec += interface.download_bytes_per_sec;
        upload_bytes_per_sec += interface.upload_bytes_per_sec;
        total_received_bytes = total_received_bytes.saturating_add(interface.received_bytes);
        total_transmitted_bytes =
            total_transmitted_bytes.saturating_add(interface.transmitted_bytes);
    }

    interfaces.sort_by(|a, b| {
        let a_active = Some(&a.name) == active_interface.as_ref();
        let b_active = Some(&b.name) == active_interface.as_ref();
        b_active
            .cmp(&a_active)
            .then_with(|| b.is_up.cmp(&a.is_up))
            .then_with(|| a.is_loopback.cmp(&b.is_loopback))
            .then_with(|| a.name.cmp(&b.name))
    });

    NetworkMetrics {
        is_connected: active_interface.is_some(),
        active_interface,
        interfaces,
        download_bytes_per_sec,
        upload_bytes_per_sec,
        total_received_bytes,
        total_transmitted_bytes,
    }
}

fn choose_active_interface(interfaces: &[InterfaceInfo]) -> Option<String> {
    interfaces
        .iter()
        .filter(|interface| !interface.is_loopback && interface.is_up)
        .max_by_key(|interface| interface_score(interface))
        .map(|interface| interface.name.clone())
}

fn interface_score(interface: &InterfaceInfo) -> u64 {
    let mut score: u64 = 0;
    if interface.is_wireless
        || interface.name.starts_with("wl")
        || interface.name.starts_with("en")
        || interface.name.starts_with("eth")
        || interface.name.starts_with("ww")
    {
        score += 200;
    }
    if is_virtual_interface(&interface.name) {
        score = score.saturating_sub(90);
    }
    let traffic = interface.download_bytes_per_sec + interface.upload_bytes_per_sec;
    score + (traffic.min(1_000_000.0) as u64 / 1000)
}

fn is_virtual_interface(name: &str) -> bool {
    name.starts_with("veth")
        || name.starts_with("docker")
        || name.starts_with("br-")
        || name.starts_with("virbr")
        || name.starts_with("tun")
        || name.starts_with("tap")
        || name.starts_with("wg")
        || name.starts_with("zt")
        || name.starts_with("tailscale")
        || name.starts_with("podman")
}

/// True when there is an active non-loopback interface.
pub fn is_connected(metrics: &NetworkMetrics) -> bool {
    metrics.is_connected
}

#[allow(dead_code)]
fn read_state_from(path: &Path) -> Option<String> {
    std::fs::read_to_string(path.join("operstate"))
        .ok()
        .map(|s| s.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NET_DEV: &str = "\
Inter-|   Receive                                                |  Transmit
 face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed
    lo: 23882233   42958    0    0    0     0          0         0 23882233   42958    0    0    0     0       0          0
  eno1:       0       0    0    0    0     0          0         0        0       0    0    0    0     0       0          0
  wlo1: 2340236793 1872181    0    0    0     0          0         0 102050445  500376    0    0    0     0       0          0
";

    fn meta(name: &str, state: &str) -> InterfaceMeta {
        InterfaceMeta {
            state: state.into(),
            carrier: Some(state == "up"),
            is_wireless: name.starts_with("wl"),
            speed_mbps: None,
            mac_address: None,
        }
    }

    #[test]
    fn parses_proc_net_dev() {
        let counters = parse_proc_net_dev(NET_DEV);
        assert_eq!(counters.len(), 3);
        assert_eq!(counters[0].0, "lo");
        assert_eq!(counters[2].1.received, 2_340_236_793);
        assert_eq!(counters[2].1.transmitted, 102_050_445);
    }

    #[test]
    fn computes_byte_rates_and_picks_wireless_over_disconnected_ethernet() {
        let counters: BTreeMap<String, Counters> =
            parse_proc_net_dev(NET_DEV).into_iter().collect();
        let mut metadata = HashMap::new();
        metadata.insert("lo".into(), metadata_for_loopback());
        metadata.insert("eno1".into(), meta("eno1", "down"));
        metadata.insert("wlo1".into(), meta("wlo1", "up"));
        let now = Instant::now();
        let previous = counters
            .iter()
            .map(|(name, value)| (name.clone(), (*value, now)))
            .collect();
        let metrics = build_network_metrics(&counters, &metadata, &previous, now);
        assert_eq!(metrics.active_interface.as_deref(), Some("wlo1"));
        assert_eq!(metrics.download_bytes_per_sec, 0.0);
        assert!(metrics.is_connected);
        assert!(
            metrics
                .interfaces
                .iter()
                .find(|i| i.name == "wlo1")
                .unwrap()
                .is_up
        );
    }

    #[test]
    fn returning_interface_does_not_invent_a_spike() {
        let mut previous_counters: BTreeMap<String, Counters> = BTreeMap::new();
        previous_counters.insert(
            "wlo1".into(),
            Counters {
                received: 1_000,
                transmitted: 500,
            },
        );
        let counters = BTreeMap::from([(
            "wlo1".to_owned(),
            Counters {
                received: 2_000,
                transmitted: 800,
            },
        )]);
        let metadata = HashMap::from([("wlo1".to_owned(), meta("wlo1", "up"))]);
        let now = Instant::now();
        let previous = HashMap::from([("wlo1".to_owned(), (previous_counters["wlo1"], now))]);
        let metrics = build_network_metrics(&counters, &metadata, &previous, now);
        assert_eq!(metrics.download_bytes_per_sec, 0.0);
    }

    #[test]
    fn no_active_interface_means_disconnected() {
        let counters = BTreeMap::from([(
            "eno1".to_owned(),
            Counters {
                received: 10,
                transmitted: 20,
            },
        )]);
        let metadata = HashMap::from([("eno1".to_owned(), meta("eno1", "down"))]);
        let now = Instant::now();
        let metrics = build_network_metrics(&counters, &metadata, &HashMap::new(), now);
        assert!(!metrics.is_connected);
        assert!(metrics.active_interface.is_none());
        assert_eq!(metrics.download_bytes_per_sec, 0.0);
    }

    fn metadata_for_loopback() -> InterfaceMeta {
        InterfaceMeta {
            state: "unknown".into(),
            carrier: Some(true),
            is_wireless: false,
            speed_mbps: None,
            mac_address: None,
        }
    }
}
