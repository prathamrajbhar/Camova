//! GTK4 user interface module.
//!
//! Responsible for:
//! - Building the application window and all widgets
//! - Connecting the GStreamer preview pipeline
//! - Wiring up signals (hotkeys, button clicks, filter selection)
//! - Dispatching work to the Tokio runtime without blocking the GTK main loop

pub mod app_window;
pub mod gst_pipeline;
pub mod histogram;
pub mod qr_scanner;
pub mod benchmark;

use camova_lib::config::AppConfig;
use gtk4::Application;
use tokio::runtime::Handle;

/// Build the main window and attach it to the GTK application.
pub fn build_and_show(app: &Application, rt: Handle, config: AppConfig) {
    let win = app_window::CamovaWindow::new(app, rt, config);
    win.present();
}
