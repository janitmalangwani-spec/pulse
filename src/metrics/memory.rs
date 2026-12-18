//! Linux memory semantics.
//!
//! `used` is `MemTotal - MemAvailable`, matching the "used" column of `free`.
//! Reclaimable page cache is *not* silently counted as application memory;
//! cached and buffered pages are exposed separately and are part of available
//! memory. This is the distinction that makes Linux memory figures honest.

use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct MemoryMetrics {
    pub total_bytes: u64,
    pub used_bytes: u64,
    pub available_bytes: u64,
    pub free_bytes: u64,
    pub cached_bytes: u64,
    pub buffers_bytes: u64,
    pub swap_total_bytes: u64,
    pub swap_used_bytes: u64,
    pub swap_cached_bytes: u64,
}

impl MemoryMetrics {
    pub fn used_percent(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        self.used_bytes as f64 / self.total_bytes as f64 * 100.0
    }

    pub fn available_percent(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        self.available_bytes as f64 / self.total_bytes as f64 * 100.0
    }

    pub fn swap_percent(&self) -> f64 {
        if self.swap_total_bytes == 0 {
            return 0.0;
        }
        self.swap_used_bytes as f64 / self.swap_total_bytes as f64 * 100.0
    }

    pub fn is_available(&self) -> bool {
        self.total_bytes > 0
    }
}

#[cfg(unix)]
pub fn collect_memory() -> MemoryMetrics {
    let content = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
    parse_meminfo(&content)
}

/// Native memory figures on platforms without `/proc/meminfo` (Windows).
#[cfg(not(unix))]
pub fn collect_memory() -> MemoryMetrics {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let total = system.total_memory();
    let available = system.available_memory().min(total);
    let used = system.used_memory().min(total);
    MemoryMetrics {
        total_bytes: total,
        used_bytes: used,
        available_bytes: available,
        free_bytes: available,
        cached_bytes: 0,
        buffers_bytes: 0,
        swap_total_bytes: system.total_swap(),
        swap_used_bytes: system.used_swap(),
        swap_cached_bytes: 0,
    }
}

/// Parse a `/proc/meminfo` document. Values are exposed in bytes.
pub fn parse_meminfo(content: &str) -> MemoryMetrics {
    let mut raw: HashMap<&str, u64> = HashMap::new();
    for line in content.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let mut fields = value.split_whitespace();
        let Some(number) = fields.next().and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        // All documented /proc/meminfo values are in kB on Linux. Keep the
        // parser tolerant of a unit-less value for synthetic fixtures.
        let bytes = match fields.next() {
            Some("kB") => number.saturating_mul(1024),
            _ => number,
        };
        raw.insert(key.trim(), bytes);
    }

    let get = |key: &str| raw.get(key).copied().unwrap_or(0);
    let total = get("MemTotal");
    let free = get("MemFree");
    let buffers = get("Buffers");
    let cached = get("Cached")
        .saturating_add(get("SReclaimable"))
        .saturating_sub(get("Shmem"));
    let available = if raw.contains_key("MemAvailable") {
        get("MemAvailable")
    } else {
        // Older kernels: approximate available memory as free + cache.
        free.saturating_add(buffers).saturating_add(cached)
    }
    .min(total);

    let swap_total = get("SwapTotal");
    let swap_free = get("SwapFree");
    let swap_used = swap_total.saturating_sub(swap_free);

    MemoryMetrics {
        total_bytes: total,
        used_bytes: total.saturating_sub(available),
        available_bytes: available,
        free_bytes: free,
        cached_bytes: cached,
        buffers_bytes: buffers,
        swap_total_bytes: swap_total,
        swap_used_bytes: swap_used,
        swap_cached_bytes: get("SwapCached"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEMINFO: &str = "\
MemTotal:        7852568 kB
MemFree:         1228180 kB
MemAvailable:    3735476 kB
Buffers:              44 kB
Cached:          3820444 kB
SReclaimable:     210000 kB
Shmem:             894000 kB
SwapTotal:      15705208 kB
SwapFree:       15550672 kB
SwapCached:         288 kB
";

    #[test]
    fn parses_linux_memory_semantics() {
        let memory = parse_meminfo(MEMINFO);
        assert_eq!(memory.total_bytes, 7_852_568 * 1024);
        assert_eq!(memory.available_bytes, 3_735_476 * 1024);
        assert_eq!(memory.used_bytes, (7_852_568 - 3_735_476) * 1024);
        assert_eq!(memory.cached_bytes, (3_820_444 + 210_000 - 894_000) * 1024);
        assert_eq!(memory.swap_used_bytes, (15_705_208 - 15_550_672) * 1024);
        assert!(memory.used_percent() > 0.0 && memory.used_percent() < 100.0);
    }

    #[test]
    fn missing_mem_available_falls_back_to_free_and_cache() {
        let memory =
            parse_meminfo("MemTotal: 1000 kB\nMemFree: 100 kB\nBuffers: 20 kB\nCached: 300 kB\n");
        assert_eq!(memory.available_bytes, 420 * 1024);
        assert_eq!(memory.used_bytes, 580 * 1024);
    }

    #[test]
    fn cache_does_not_become_application_usage() {
        let memory = parse_meminfo(
            "MemTotal: 1000 kB\nMemFree: 100 kB\nMemAvailable: 700 kB\nCached: 600 kB\n",
        );
        assert_eq!(memory.used_bytes, 300 * 1024);
        assert_eq!(memory.available_bytes, 700 * 1024);
    }
}
