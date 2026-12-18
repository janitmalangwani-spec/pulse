//! Metrics collection and the background sampling engine.
//!
//! Every collector reads a documented Linux interface and degrades to `None`
//! when the machine does not expose it. The engine samples off the UI thread
//! into an `Arc<RwLock<MetricsSnapshot>>`; the UI never blocks on I/O and the
//! history buffers are strictly bounded.

pub mod cpu;
pub mod gpu;
pub mod memory;
pub mod network;
pub mod storage;
pub mod system;
pub mod temperature;

pub use cpu::{CpuCollector, CpuCore, CpuMetrics};
pub use gpu::{GpuCollector, GpuMetrics, GpuVendor};
pub use memory::{collect_memory, MemoryMetrics};
pub use network::{NetworkCollector, NetworkMetrics};
pub use storage::{BlockDeviceInfo, FilesystemInfo, StorageCollector, StorageMetrics};
pub use system::{BatteryInfo, BatteryStatus, SystemMetrics};
pub use temperature::{TemperatureReading, TemperatureSnapshot};

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::processes::ProcessManager;

/// Longest graph history accepted, regardless of configuration.
const MAX_HISTORY_POINTS: usize = 7200;

#[derive(Debug, Clone, Default)]
pub struct MetricsSnapshot {
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub storage: StorageMetrics,
    pub network: NetworkMetrics,
    pub gpus: Vec<GpuMetrics>,
    pub temperatures: TemperatureSnapshot,
    pub system: SystemMetrics,
    pub history: MetricsHistory,
    pub interval: Duration,
    pub sampled_at: Option<Instant>,
    pub sample_count: u64,
}

impl MetricsSnapshot {
    pub fn has_data(&self) -> bool {
        self.sample_count > 0
    }

    /// Age of the most recent sample, for the subtle "live" indicator.
    pub fn sample_age(&self) -> Option<Duration> {
        self.sampled_at.map(|instant| instant.elapsed())
    }

    pub fn primary_gpu(&self) -> Option<&GpuMetrics> {
        self.gpus.first()
    }

    pub fn cpu_temperature(&self) -> Option<f64> {
        self.temperatures.cpu_temperature_celsius
    }
}

#[derive(Debug, Clone, Default)]
pub struct MetricsHistory {
    pub cpu: VecDeque<f64>,
    pub memory: VecDeque<f64>,
    pub storage: VecDeque<f64>,
    pub network_download: VecDeque<f64>,
    pub network_upload: VecDeque<f64>,
    pub gpu: VecDeque<f64>,
    pub cpu_temperature: VecDeque<f64>,
    capacity: usize,
}

impl MetricsHistory {
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            ..Default::default()
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.clamp(1, MAX_HISTORY_POINTS);
        for series in [
            &mut self.cpu,
            &mut self.memory,
            &mut self.storage,
            &mut self.network_download,
            &mut self.network_upload,
            &mut self.gpu,
            &mut self.cpu_temperature,
        ] {
            while series.len() > self.capacity {
                series.pop_front();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        cpu: f64,
        memory: f64,
        storage: f64,
        download: f64,
        upload: f64,
        gpu: Option<f64>,
        cpu_temperature: Option<f64>,
    ) {
        push_bounded(&mut self.cpu, cpu, self.capacity);
        push_bounded(&mut self.memory, memory, self.capacity);
        push_bounded(&mut self.storage, storage, self.capacity);
        push_bounded(&mut self.network_download, download, self.capacity);
        push_bounded(&mut self.network_upload, upload, self.capacity);
        if let Some(gpu) = gpu {
            push_bounded(&mut self.gpu, gpu, self.capacity);
        }
        if let Some(temperature) = cpu_temperature {
            push_bounded(&mut self.cpu_temperature, temperature, self.capacity);
        }
    }

    pub fn len(&self) -> usize {
        self.cpu.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cpu.is_empty()
    }
}

fn push_bounded(series: &mut VecDeque<f64>, value: f64, capacity: usize) {
    let value = if value.is_finite() { value } else { 0.0 };
    series.push_back(value);
    while series.len() > capacity {
        series.pop_front();
    }
}

pub fn history_capacity(interval: Duration, history_seconds: u64) -> usize {
    let interval = interval.as_secs_f64().max(0.1);
    ((history_seconds as f64 / interval).ceil() as usize).clamp(30, MAX_HISTORY_POINTS)
}

enum EngineCommand {
    Shutdown,
    SetInterval(Duration),
    SetHistorySeconds(u64),
    SetProcessAutoRefresh(bool),
    RefreshNow,
}

/// Handle to the sampling thread. Dropping it stops and joins the thread.
pub struct MetricsEngine {
    shared: Arc<RwLock<MetricsSnapshot>>,
    processes: Arc<Mutex<ProcessManager>>,
    tx: Sender<EngineCommand>,
    handle: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
}

impl MetricsEngine {
    pub fn start(
        interval: Duration,
        history_seconds: u64,
        on_update: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let interval = interval.clamp(Duration::from_millis(500), Duration::from_secs(10));
        let shared = Arc::new(RwLock::new(MetricsSnapshot {
            interval,
            ..Default::default()
        }));
        let processes = Arc::new(Mutex::new(ProcessManager::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let on_update = Arc::new(on_update);

        let thread_shared = Arc::clone(&shared);
        let thread_processes = Arc::clone(&processes);
        let thread_stopped = Arc::clone(&stopped);

        let handle = thread::Builder::new()
            .name("pulse-metrics".to_owned())
            .spawn(move || {
                engine_loop(
                    interval,
                    history_seconds,
                    rx,
                    thread_shared,
                    thread_processes,
                    thread_stopped,
                    on_update,
                );
            })
            .ok();

        Self {
            shared,
            processes,
            tx,
            handle,
            stopped,
        }
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        read_shared(&self.shared)
    }

    pub fn shared(&self) -> Arc<RwLock<MetricsSnapshot>> {
        Arc::clone(&self.shared)
    }

    pub fn processes(&self) -> Arc<Mutex<ProcessManager>> {
        Arc::clone(&self.processes)
    }

    pub fn set_interval(&self, interval: Duration) {
        let _ = self.tx.send(EngineCommand::SetInterval(interval));
    }

    pub fn set_history_seconds(&self, seconds: u64) {
        let _ = self.tx.send(EngineCommand::SetHistorySeconds(seconds));
    }

    pub fn set_process_auto_refresh(&self, enabled: bool) {
        let _ = self.tx.send(EngineCommand::SetProcessAutoRefresh(enabled));
    }

    pub fn refresh_now(&self) {
        let _ = self.tx.send(EngineCommand::RefreshNow);
    }

    pub fn is_running(&self) -> bool {
        !self.stopped.load(Ordering::Relaxed)
    }
}

impl Drop for MetricsEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(EngineCommand::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn engine_loop(
    mut interval: Duration,
    mut history_seconds: u64,
    rx: Receiver<EngineCommand>,
    shared: Arc<RwLock<MetricsSnapshot>>,
    processes: Arc<Mutex<ProcessManager>>,
    stopped: Arc<AtomicBool>,
    on_update: Arc<dyn Fn() + Send + Sync>,
) {
    let mut cpu = CpuCollector::new();
    let mut storage = StorageCollector::new();
    let mut network = NetworkCollector::new();
    let mut gpu = GpuCollector::new();
    let mut system = SystemMetrics::collect();
    let mut history = MetricsHistory::with_capacity(history_capacity(interval, history_seconds));
    let mut process_auto_refresh = true;
    let mut sample_count = 0u64;

    // Prime the delta-based collectors: the first sample is taken after a
    // short delay instead of reporting a meaningless 0% immediately.
    let mut next_tick = Instant::now() + Duration::from_millis(220);

    loop {
        let wait = next_tick.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(EngineCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(EngineCommand::SetInterval(new_interval)) => {
                interval = new_interval.clamp(Duration::from_millis(500), Duration::from_secs(10));
                history.set_capacity(history_capacity(interval, history_seconds));
                next_tick = Instant::now();
            }
            Ok(EngineCommand::SetHistorySeconds(seconds)) => {
                history_seconds = seconds.clamp(60, 3600);
                history.set_capacity(history_capacity(interval, history_seconds));
            }
            Ok(EngineCommand::SetProcessAutoRefresh(enabled)) => {
                process_auto_refresh = enabled;
                if enabled {
                    if let Ok(mut manager) = processes.lock() {
                        manager.refresh();
                    }
                    on_update();
                }
            }
            Ok(EngineCommand::RefreshNow) => {
                if let Ok(mut manager) = processes.lock() {
                    manager.refresh();
                }
                next_tick = Instant::now();
                on_update();
            }
            Err(RecvTimeoutError::Timeout) => {
                let temperatures = temperature::collect_temperatures();
                let mut cpu_metrics = cpu.sample();
                cpu_metrics.temperature_celsius = temperatures.cpu_temperature_celsius;
                let memory = collect_memory();
                let storage_metrics = storage.sample();
                let network_metrics = network.sample();
                let gpus = gpu.sample(&temperatures);
                system.refresh_dynamic();

                if process_auto_refresh {
                    if let Ok(mut manager) = processes.lock() {
                        manager.refresh();
                    }
                }

                history.push(
                    cpu_metrics.overall_percent,
                    memory.used_percent(),
                    storage_metrics
                        .primary
                        .as_ref()
                        .map(FilesystemInfo::used_percent)
                        .unwrap_or(0.0),
                    network_metrics.download_bytes_per_sec,
                    network_metrics.upload_bytes_per_sec,
                    gpus.first().and_then(|gpu| gpu.utilization_percent),
                    temperatures.cpu_temperature_celsius,
                );

                sample_count = sample_count.saturating_add(1);
                let snapshot = MetricsSnapshot {
                    cpu: cpu_metrics,
                    memory,
                    storage: storage_metrics,
                    network: network_metrics,
                    gpus,
                    temperatures,
                    system: system.clone(),
                    history: history.clone(),
                    interval,
                    sampled_at: Some(Instant::now()),
                    sample_count,
                };
                write_shared(&shared, snapshot);
                on_update();

                next_tick += interval;
                let now = Instant::now();
                if next_tick < now {
                    next_tick = now + interval;
                }
            }
        }
    }

    stopped.store(true, Ordering::Relaxed);
}

fn read_shared(shared: &Arc<RwLock<MetricsSnapshot>>) -> MetricsSnapshot {
    match shared.read() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn write_shared(shared: &Arc<RwLock<MetricsSnapshot>>, snapshot: MetricsSnapshot) {
    match shared.write() {
        Ok(mut guard) => *guard = snapshot,
        Err(poisoned) => *poisoned.into_inner() = snapshot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_is_bounded_and_trims_oldest_values() {
        let mut history = MetricsHistory::with_capacity(3);
        for value in 1..=5 {
            history.push(
                value as f64,
                value as f64,
                value as f64,
                value as f64,
                value as f64,
                Some(value as f64),
                Some(value as f64),
            );
        }
        assert_eq!(history.len(), 3);
        assert_eq!(history.cpu.front().copied(), Some(3.0));
        assert_eq!(history.cpu.back().copied(), Some(5.0));
        assert_eq!(history.cpu_temperature.len(), 3);
    }

    #[test]
    fn capacity_follows_interval_and_is_clamped() {
        assert_eq!(history_capacity(Duration::from_secs(1), 300), 300);
        assert_eq!(history_capacity(Duration::from_secs(2), 300), 150);
        assert_eq!(history_capacity(Duration::from_millis(500), 60), 120);
        // A hand-edited config cannot make the buffers unbounded.
        assert_eq!(
            history_capacity(Duration::from_millis(500), 1_000_000),
            7200
        );
        assert_eq!(history_capacity(Duration::from_secs(10), 1), 30);
    }

    #[test]
    fn non_finite_samples_are_neutralized() {
        let mut history = MetricsHistory::with_capacity(8);
        history.push(f64::NAN, f64::INFINITY, 10.0, 1.0, 1.0, None, None);
        assert_eq!(history.cpu.back().copied(), Some(0.0));
        assert_eq!(history.memory.back().copied(), Some(0.0));
        assert_eq!(history.storage.back().copied(), Some(10.0));
        assert!(history.gpu.is_empty());
    }

    #[test]
    fn snapshot_without_samples_reports_no_data() {
        let snapshot = MetricsSnapshot::default();
        assert!(!snapshot.has_data());
        assert!(snapshot.sample_age().is_none());
        assert!(snapshot.primary_gpu().is_none());
    }
}
