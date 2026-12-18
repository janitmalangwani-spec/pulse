//! Cross-platform abstractions.
//!
//! PULSE keeps the monitoring logic platform-agnostic where possible and uses
//! `cfg(target_os = ...)` for backends that need OS-specific APIs. This module
//! exposes small helpers used by the UI and by metric collectors to pick the
//! right code path without duplicating the whole application.

/// A short human-readable label for the current target OS.
pub fn platform_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "Linux"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(target_os = "android")]
    {
        "Android"
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "android")))]
    {
        "Unknown"
    }
}

/// True on touch-first / small-screen targets.
pub fn is_mobile() -> bool {
    cfg!(target_os = "android")
}

/// True on desktop-class targets.
pub fn is_desktop() -> bool {
    cfg!(target_os = "linux") || cfg!(target_os = "windows") || cfg!(target_os = "macos")
}

/// Whether graceful process termination is available (signals on Unix,
/// `taskkill` on Windows).
pub fn supports_process_termination() -> bool {
    cfg!(any(unix, target_os = "windows"))
}

/// Whether the /proc and /sys filesystems are available.
pub fn has_procfs() -> bool {
    cfg!(target_os = "linux") || cfg!(target_os = "android")
}

/// Human-readable name of the graceful termination mechanism on this OS.
pub fn graceful_termination_label() -> &'static str {
    if cfg!(unix) {
        "SIGTERM"
    } else {
        "taskkill"
    }
}
