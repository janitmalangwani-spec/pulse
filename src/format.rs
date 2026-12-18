//! Small, allocation-light formatting helpers used throughout the UI.
//!
//! All storage values use binary units (1 KB = 1024 B) because that is what
//! Linux tools such as `free`, `df` and `/proc` expose.

const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];

/// Split a byte count into a compact value and unit.
///
/// This is used for the large numerals on metric cards, so it deliberately
/// keeps one meaningful decimal place instead of printing long fractions.
pub fn split_bytes(bytes: f64) -> (String, &'static str) {
    split_scaled(bytes.max(0.0), "B")
}

/// Split a bytes-per-second rate into a compact value and unit.
pub fn split_rate(bytes_per_sec: f64) -> (String, &'static str) {
    let (value, unit) = split_scaled(bytes_per_sec.max(0.0), "B");
    (value, unit)
}

/// Format a bytes-per-second rate with its `/s` suffix.
pub fn format_rate(bytes_per_sec: f64) -> String {
    let (value, unit) = split_rate(bytes_per_sec);
    format!("{value} {unit}/s")
}

/// Format a byte count with its IEC-ish unit label (KB/MB/GB).
pub fn format_bytes(bytes: u64) -> String {
    let (value, unit) = split_bytes(bytes as f64);
    format!("{value} {unit}")
}

/// Format a byte count with a guaranteed precision, e.g. for details tables.
pub fn format_bytes_precise(bytes: u64) -> String {
    let bytes = bytes as f64;
    let mut value = bytes.max(0.0);
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn split_scaled(value: f64, zero_unit: &'static str) -> (String, &'static str) {
    if !value.is_finite() || value <= 0.0 {
        return ("0".to_owned(), zero_unit);
    }
    let mut value = value;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    let decimals = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    // Avoid cosmetic noise such as "24.00".
    let mut text = format!("{value:.decimals$}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    (text, UNITS[unit])
}

/// A compact human percentage. `N/A` is never invented here.
pub fn format_percent(value: f64) -> String {
    if !value.is_finite() {
        return "N/A".to_owned();
    }
    if value <= 0.05 {
        "0%".to_owned()
    } else if value >= 99.95 {
        "100%".to_owned()
    } else {
        format!("{value:.0}%")
    }
}

pub fn format_percent_one_decimal(value: f64) -> String {
    if !value.is_finite() {
        "N/A".to_owned()
    } else {
        format!("{value:.1}%")
    }
}

/// Format a CPU frequency in MHz. Frequencies at or above 1 GHz use GHz.
pub fn format_frequency(mhz: Option<f64>) -> String {
    match mhz {
        Some(mhz) if mhz.is_finite() && mhz > 0.0 => {
            if mhz >= 1000.0 {
                format!("{:.2} GHz", mhz / 1000.0)
            } else {
                format!("{:.0} MHz", mhz)
            }
        }
        _ => "N/A".to_owned(),
    }
}

/// Compact frequency used next to per-core numbers.
pub fn format_frequency_compact(mhz: Option<f64>) -> String {
    match mhz {
        Some(mhz) if mhz.is_finite() && mhz > 0.0 => {
            if mhz >= 1000.0 {
                format!("{:.1}G", mhz / 1000.0)
            } else {
                format!("{:.0}M", mhz)
            }
        }
        _ => "N/A".to_owned(),
    }
}

/// Celsius → display unit. The value is always stored in Celsius; conversion
/// only happens at the presentation boundary.
pub fn format_temperature(celsius: f64, use_celsius: bool) -> String {
    if !celsius.is_finite() {
        return "N/A".to_owned();
    }
    if use_celsius {
        format!("{celsius:.1}°C")
    } else {
        format!("{:.1}°F", celsius * 9.0 / 5.0 + 32.0)
    }
}

pub fn format_temperature_short(celsius: f64, use_celsius: bool) -> String {
    if !celsius.is_finite() {
        return "N/A".to_owned();
    }
    if use_celsius {
        format!("{celsius:.0}°C")
    } else {
        format!("{:.0}°F", celsius * 9.0 / 5.0 + 32.0)
    }
}

/// Uptime in a compact, human-friendly form.
pub fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;

    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {secs}s")
    } else {
        format!("{secs}s")
    }
}

/// A short duration for "running for" labels (no seconds after a minute).
pub fn format_duration_short(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

/// Chosen with measured text in the UI: guard against NaN / negative input.
pub fn clamp_percent(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_have_compact_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1024), "1 KB");
        assert_eq!(format_bytes(1024 * 1024), "1 MB");
        assert_eq!(
            split_bytes(3.5 * 1024.0 * 1024.0 * 1024.0),
            ("3.5".into(), "GB")
        );
        assert_eq!(format_bytes(55 * 1024 * 1024 * 1024), "55 GB");
    }

    #[test]
    fn rates_are_compact() {
        assert_eq!(format_rate(0.0), "0 B/s");
        assert_eq!(format_rate(1536.0), "1.5 KB/s");
        assert_eq!(format_rate(1.5 * 1024.0 * 1024.0), "1.5 MB/s");
    }

    #[test]
    fn percentages_round_at_the_edges() {
        assert_eq!(format_percent(0.01), "0%");
        assert_eq!(format_percent(49.4), "49%");
        assert_eq!(format_percent(99.96), "100%");
    }

    #[test]
    fn frequencies_drop_the_mhz_clutter() {
        assert_eq!(format_frequency(None), "N/A");
        assert_eq!(format_frequency(Some(0.0)), "N/A");
        assert_eq!(format_frequency(Some(800.0)), "800 MHz");
        assert_eq!(format_frequency(Some(3000.0)), "3.00 GHz");
    }

    #[test]
    fn temperatures_convert_at_display_time() {
        assert_eq!(format_temperature(0.0, true), "0.0°C");
        assert_eq!(format_temperature(100.0, false), "212.0°F");
    }

    #[test]
    fn uptime_is_readable() {
        assert_eq!(format_uptime(30), "30s");
        assert_eq!(format_uptime(3_661), "1h 1m");
        assert_eq!(format_uptime(90_061), "1d 1h 1m");
    }
}
