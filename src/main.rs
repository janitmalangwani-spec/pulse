#[cfg(not(target_os = "android"))]
use eframe::egui;
#[cfg(not(target_os = "android"))]
use pulse::app::PulseApp;
#[cfg(not(target_os = "android"))]
use pulse::config::Config;

/// The Android library (`libpulse.so`) exports `android_main` instead; the
/// binary target is still built by Cargo and therefore needs a `main` symbol.
#[cfg(target_os = "android")]
fn main() {}

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("pulse=warn")),
        )
        .with_target(false)
        .compact()
        .init();

    let config = Config::load();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([720.0, 520.0])
            .with_title("PULSE")
            .with_app_id("pulse")
            .with_icon(egui::IconData {
                rgba: include_bytes!("../assets/icons/pulse-64.rgba").to_vec(),
                width: 64,
                height: 64,
            }),
        vsync: true,
        ..Default::default()
    };

    let initial_config = config.clone();
    eframe::run_native(
        "PULSE",
        options,
        Box::new(move |cc| {
            Ok(Box::new(PulseApp::new(
                &cc.egui_ctx,
                initial_config.clone(),
            )))
        }),
    )
}
