//! Camova — main entry point.
//!
//! Initialises GTK4 and GStreamer, loads configuration, starts the
//! background Tokio runtime, and runs the GTK application loop.

use anyhow::Context;
use gtk4::prelude::*;
use gtk4::Application;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

mod ui;

use camova_lib::{
    api,
    camera,
    config::AppConfig,
};

/// GTK application ID
const APP_ID: &str = "io.github.camova";

fn main() -> anyhow::Result<()> {
    // ── Logging ───────────────────────────────────────────────────────────
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "cambox=info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    info!("Starting Camova v{}", env!("CARGO_PKG_VERSION"));

    // ── Check GStreamer installation ──────────────────────────────────────
    if let Err(e) = gstreamer::init() {
        eprintln!("ERROR: GStreamer could not be initialised: {e}");
        eprintln!("Install with:  sudo apt install gstreamer1.0-tools gstreamer1.0-plugins-bad gstreamer1.0-plugins-good gstreamer1.0-plugins-ugly gstreamer1.0-libav");
        std::process::exit(1);
    }

    // ── Check camera availability ──────────────────────────────────────────
    let available = camera::discover_devices();
    if available.is_empty() {
        tracing::warn!("No /dev/video* devices found. Check camera connection and permissions.");
        tracing::warn!("You may need:  sudo usermod -aG video $USER");
    } else {
        info!("Found {} camera(s): {:?}", available.len(), available.iter().map(|d| &d.path).collect::<Vec<_>>());
    }

    // ── Load (or create) user configuration ───────────────────────────────
    let config = AppConfig::load().unwrap_or_else(|e| {
        tracing::warn!("Could not load config: {e}. Using defaults.");
        AppConfig::default()
    });

    // ── Background Tokio runtime for async tasks ──────────────────────────
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .context("Failed to build Tokio runtime")?;

    // Start the REST API server in the background
    let api_port = config.api_port;
    rt.spawn(async move {
        if let Err(e) = api::run_api_server(api_port).await {
            tracing::error!("API server error: {e}");
        }
    });

    // ── GTK application ───────────────────────────────────────────────────
    let app = Application::builder()
        .application_id(APP_ID)
        .build();

    // Pass the Tokio runtime handle and config into the activation closure.
    let rt_handle = rt.handle().clone();
    let cfg = config.clone();

    app.connect_activate(move |app| {
        ui::build_and_show(app, rt_handle.clone(), cfg.clone());
    });

    let exit_code = app.run();

    // Graceful shutdown
    info!("Shutting down Camova…");
    rt.shutdown_timeout(std::time::Duration::from_secs(2));

    if exit_code != glib::ExitCode::SUCCESS {
        std::process::exit(1);
    }
    Ok(())
}
