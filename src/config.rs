//! Persisted user preferences.
//!
//! PULSE never writes outside the XDG config directory and never needs root.
//! Loading is deliberately forgiving: a missing or damaged file falls back to
//! sensible defaults rather than preventing the monitor from starting.

use crate::theme::AccentColor;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use thiserror::Error;

pub const CONFIG_DIR: &str = "pulse";
pub const CONFIG_FILE: &str = "pulse.toml";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemperatureUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeConfig,
    pub metrics: MetricsConfig,
    pub display: DisplayConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub dark_mode: bool,
    pub accent_color: AccentColor,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetricsConfig {
    /// Seconds between metric samples. Clamped to 0.5..=10.0 on load.
    pub refresh_interval_seconds: f64,
    pub temperature_unit: TemperatureUnit,
    /// Width of the bounded history buffers.
    pub graph_history_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayConfig {
    pub show_cpu_card: bool,
    pub show_memory_card: bool,
    pub show_storage_card: bool,
    pub show_network_card: bool,
    pub show_graphs: bool,
    pub start_minimized: bool,
    /// Multiplier for wheel and trackpad scrolling. 1.0 is egui's default step.
    pub scroll_speed: f32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            accent_color: AccentColor::Signal,
        }
    }
}

impl Default for MetricsConfig {
    fn default() -> Self {
        Self {
            refresh_interval_seconds: 1.0,
            temperature_unit: TemperatureUnit::Celsius,
            graph_history_seconds: 300,
        }
    }
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            show_cpu_card: true,
            show_memory_card: true,
            show_storage_card: true,
            show_network_card: true,
            show_graphs: true,
            start_minimized: false,
            scroll_speed: 2.5,
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not read config: {0}")]
    Read(#[from] io::Error),
    #[error("invalid config TOML: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("could not serialize config: {0}")]
    Serialize(#[from] toml::ser::Error),
}

impl Config {
    /// Load from the standard XDG path. Invalid files are logged and ignored.
    pub fn load() -> Self {
        let path = Self::config_path();
        match Self::load_from(&path) {
            Ok(config) => config,
            Err(ConfigError::Read(error)) if error.kind() == io::ErrorKind::NotFound => {
                Self::default()
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "using default settings");
                Self::default()
            }
        }
    }

    pub fn load_from(path: &Path) -> Result<Self, ConfigError> {
        let content = fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config.normalized())
    }

    /// Persist atomically: write a sibling temp file, then rename it over the
    /// old config. This avoids truncating preferences if the process exits
    /// mid-write.
    pub fn save(&self) -> Result<(), ConfigError> {
        self.save_to(&Self::config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let config = self.clone().normalized();
        let content = toml::to_string_pretty(&config)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, content)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn config_path() -> PathBuf {
        config_dir().join(CONFIG_DIR).join(CONFIG_FILE)
    }

    /// Clamp user-editable ranges so a malformed hand-edited file cannot make
    /// the engine spin or allocate unbounded histories.
    pub fn normalized(mut self) -> Self {
        if !self.metrics.refresh_interval_seconds.is_finite() {
            self.metrics.refresh_interval_seconds =
                MetricsConfig::default().refresh_interval_seconds;
        }
        self.metrics.refresh_interval_seconds =
            self.metrics.refresh_interval_seconds.clamp(0.5, 10.0);
        self.metrics.graph_history_seconds = self.metrics.graph_history_seconds.clamp(60, 3600);
        if !self.display.scroll_speed.is_finite() {
            self.display.scroll_speed = DisplayConfig::default().scroll_speed;
        }
        self.display.scroll_speed = self.display.scroll_speed.clamp(0.5, 5.0);
        self
    }

    pub fn refresh_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f64(self.metrics.refresh_interval_seconds.clamp(0.5, 10.0))
    }

    pub fn temperature_celsius(&self) -> bool {
        self.metrics.temperature_unit == TemperatureUnit::Celsius
    }
}

fn config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(xdg);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|home| home.join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.metrics.refresh_interval_seconds, 1.0);
        assert_eq!(config.metrics.temperature_unit, TemperatureUnit::Celsius);
        assert!(config.display.show_cpu_card);
        assert!(config.display.show_graphs);
        assert!(config.display.scroll_speed > 1.0);
        assert!(config.theme.dark_mode);
    }

    #[test]
    fn round_trips_through_toml() {
        let mut config = Config::default();
        config.theme.accent_color = AccentColor::Ice;
        config.display.show_network_card = false;
        config.metrics.refresh_interval_seconds = 2.0;
        let serialized = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&serialized).unwrap();
        assert_eq!(config, parsed);
    }

    #[test]
    fn partial_file_gets_defaults() {
        let parsed: Config = toml::from_str("[theme]\naccent_color = \"coral\"\n").unwrap();
        assert_eq!(parsed.theme.accent_color, AccentColor::Coral);
        assert_eq!(parsed.metrics.refresh_interval_seconds, 1.0);
        assert!(parsed.display.show_memory_card);
    }

    #[test]
    fn invalid_ranges_are_clamped() {
        let mut config = Config::default();
        config.metrics.refresh_interval_seconds = 0.001;
        config.metrics.graph_history_seconds = 999_999;
        config.display.scroll_speed = 999.0;
        let config = config.normalized();
        assert!(config.metrics.refresh_interval_seconds >= 0.5);
        assert!(config.metrics.graph_history_seconds <= 3600);
        assert!(config.display.scroll_speed <= 5.0);
    }

    #[test]
    fn non_finite_scroll_speed_falls_back_to_default() {
        let mut config = Config::default();
        config.display.scroll_speed = f32::NAN;
        let config = config.normalized();
        assert_eq!(
            config.display.scroll_speed,
            DisplayConfig::default().scroll_speed
        );
    }

    #[test]
    fn saves_and_loads_a_file() {
        let dir = std::env::temp_dir().join(format!("pulse-config-test-{}", std::process::id()));
        let path = dir.join("pulse.toml");
        let mut config = Config::default();
        config.display.show_graphs = false;
        config.metrics.temperature_unit = TemperatureUnit::Fahrenheit;
        config.save_to(&path).unwrap();
        let loaded = Config::load_from(&path).unwrap();
        assert_eq!(loaded, config);
        let _ = std::fs::remove_dir_all(dir);
    }
}
