//! PULSE — a native cross-platform system monitor.
//!
//! The crate is split into a library and a thin binary so the metrics parsers,
//! configuration and process safety rules can be tested without a display.
//! On Android the library is also built as a `cdylib` so that NativeActivity
//! can load `libpulse.so` and call `android_main`.

pub mod app;
pub mod config;
pub mod format;
pub mod metrics;
pub mod platform;
pub mod processes;
pub mod theme;
pub mod ui;

/// Android entry point for `NativeActivity`. `eframe` passes the `AndroidApp`
/// to winit's event loop; the rest of the application is shared with desktop.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("pulse=warn")),
        )
        .with_target(false)
        .compact()
        .init();

    let config = config::Config::load();
    let options = eframe::NativeOptions {
        android_app: Some(app),
        viewport: eframe::egui::ViewportBuilder::default().with_app_id("dev.pulse.monitor"),
        vsync: true,
        ..Default::default()
    };

    let initial_config = config.clone();
    let _ = eframe::run_native(
        "PULSE",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::PulseApp::new(
                &cc.egui_ctx,
                initial_config.clone(),
            )))
        }),
    );
}
