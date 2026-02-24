//! Camera performance benchmark tool.
//!
//! Runs the GStreamer preview pipeline for a fixed number of frames and reports
//! achieved FPS, frame latency, and dropped frames.

use std::time::{Duration, Instant};
use tracing::info;

use crate::ui::gst_pipeline::PreviewPipeline;

/// Result of a benchmark run.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BenchmarkResult {
    pub device: String,
    pub frames_captured: u64,
    pub frames_dropped: u64,
    pub achieved_fps: f64,
    pub avg_latency_ms: f64,
    pub min_latency_ms: f64,
    pub max_latency_ms: f64,
}

/// Run a benchmark for `duration` seconds against the given device.
#[allow(dead_code)]
pub fn run(device: &str, width: u32, height: u32, fps: u32, duration: Duration) -> anyhow::Result<BenchmarkResult> {
    let pipeline = PreviewPipeline::new(device, width, height, fps)?;

    let start = Instant::now();
    let mut count: u64 = 0;
    let mut dropped: u64 = 0;
    let mut latencies: Vec<f64> = Vec::new();

    while start.elapsed() < duration {
        let frame_start = Instant::now();
        match pipeline.frame_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(_frame) => {
                count += 1;
                latencies.push(frame_start.elapsed().as_secs_f64() * 1000.0);
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                dropped += 1;
            }
            Err(_) => break,
        }
    }

    pipeline.stop();
    let elapsed = start.elapsed().as_secs_f64();
    let achieved_fps = count as f64 / elapsed;
    let avg_latency = if latencies.is_empty() {
        0.0
    } else {
        latencies.iter().sum::<f64>() / latencies.len() as f64
    };
    let min_latency = latencies.iter().cloned().fold(f64::INFINITY, f64::min);
    let max_latency = latencies.iter().cloned().fold(0.0f64, f64::max);

    let result = BenchmarkResult {
        device: device.to_string(),
        frames_captured: count,
        frames_dropped: dropped,
        achieved_fps,
        avg_latency_ms: avg_latency,
        min_latency_ms: if min_latency.is_infinite() { 0.0 } else { min_latency },
        max_latency_ms: max_latency,
    };

    info!(
        "Benchmark {device}: {:.1} fps, avg {:.1}ms latency, {} dropped",
        result.achieved_fps, result.avg_latency_ms, result.frames_dropped
    );

    Ok(result)
}
