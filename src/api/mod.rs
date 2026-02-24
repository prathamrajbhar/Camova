//! Built-in localhost REST API server.
//!
//! Endpoints:
//! - `GET  /status`           — JSON health/status
//! - `POST /capture`          — trigger an image capture
//! - `POST /record/start`     — start video recording
//! - `POST /record/stop`      — stop video recording
//! - `GET  /devices`          — list available cameras
//! - `POST /filter/{name}`    — set active filter

use std::sync::Arc;

use axum::{
    extract::Path,
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use serde_json::{json, Value};
use tokio::sync::broadcast;
use tracing::info;

/// Events sent from the API server to the main application loop.
#[derive(Debug, Clone)]
pub enum ApiEvent {
    Capture,
    RecordStart,
    RecordStop,
    SetFilter(String),
}

/// Shared state accessible to all API handlers.
#[derive(Clone)]
struct AppState {
    sender: broadcast::Sender<ApiEvent>,
}

/// Start the REST API server on the given port.
pub async fn run_api_server(port: u16) -> anyhow::Result<()> {
    let (tx, _rx) = broadcast::channel::<ApiEvent>(32);
    let state = AppState { sender: tx };

    let app = Router::new()
        .route("/status", get(status_handler))
        .route("/capture", post(capture_handler))
        .route("/record/start", post(record_start_handler))
        .route("/record/stop", post(record_stop_handler))
        .route("/devices", get(devices_handler))
        .route("/filter/{name}", post(filter_handler))
        .with_state(Arc::new(state));

    let addr = format!("127.0.0.1:{port}");
    info!("Camova API server listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

// ── Handlers ─────────────────────────────────────────────────────────────────

async fn status_handler() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "service": "camova"
    }))
}

async fn capture_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> (StatusCode, Json<Value>) {
    state.sender.send(ApiEvent::Capture).ok();
    (StatusCode::ACCEPTED, Json(json!({"queued": "capture"})))
}

async fn record_start_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> (StatusCode, Json<Value>) {
    state.sender.send(ApiEvent::RecordStart).ok();
    (StatusCode::ACCEPTED, Json(json!({"queued": "record_start"})))
}

async fn record_stop_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
) -> (StatusCode, Json<Value>) {
    state.sender.send(ApiEvent::RecordStop).ok();
    (StatusCode::ACCEPTED, Json(json!({"queued": "record_stop"})))
}

async fn devices_handler() -> Json<Value> {
    let devices = crate::camera::discover_devices();
    let list: Vec<Value> = devices
        .iter()
        .map(|d| json!({"path": d.path, "name": d.name, "formats": d.formats.len()}))
        .collect();
    Json(json!({ "devices": list }))
}

async fn filter_handler(
    axum::extract::State(state): axum::extract::State<Arc<AppState>>,
    Path(name): Path<String>,
) -> (StatusCode, Json<Value>) {
    state.sender.send(ApiEvent::SetFilter(name.clone())).ok();
    (StatusCode::ACCEPTED, Json(json!({"queued": "filter", "name": name})))
}
