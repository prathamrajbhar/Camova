//! GStreamer preview pipeline for the GTK4 window.
//!
//! Single-branch pipeline (no decodebin overhead):
//!   v4l2src → videoconvert → videoscale → videorate
//!           → video/x-raw,format=RGB → appsink
//!
//! Raw RGB frames are sent to a bounded channel (depth 2).
//! The appsink drains the channel before sending so consumers always
//! see the freshest frame and never accumulate a backlog.

use anyhow::Context;
use crossbeam_channel::{bounded, Receiver, Sender};
use gstreamer::prelude::*;
use gstreamer::{Caps, ElementFactory, Pipeline, State};
use gstreamer_app::AppSink;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tracing::{debug, info};

/// A raw RGB frame as delivered by GStreamer.
#[derive(Clone)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    /// Packed RGB bytes, length == width × height × 3.
    pub data: Vec<u8>,
}

/// A running GStreamer V4L2 preview pipeline.
pub struct PreviewPipeline {
    pipeline: Pipeline,
    pub frame_rx: Receiver<RawFrame>,
    pub width: u32,
    pub height: u32,
    running: Arc<AtomicBool>,
}

impl PreviewPipeline {
    /// Build and start the pipeline.
    pub fn new(device: &str, width: u32, height: u32, fps: u32) -> anyhow::Result<Self> {
        let (tx, rx): (Sender<RawFrame>, Receiver<RawFrame>) = bounded(1);

        let pipeline = Pipeline::new();

        let src = ElementFactory::make("v4l2src")
            .property("device", device)
            .build()
            .context("v4l2src missing — install gstreamer1.0-plugins-good")?;

        let videoconvert = ElementFactory::make("videoconvert")
            .build()
            .context("videoconvert missing")?;

        let videoscale = ElementFactory::make("videoscale")
            .build()
            .context("videoscale missing")?;

        let videorate = ElementFactory::make("videorate")
            .property("max-rate", fps as i32)
            .property("drop-only", true)
            .build()
            .context("videorate missing")?;

        let appsink_elem = ElementFactory::make("appsink")
            .name("appsink")
            .property("emit-signals", false)
            .property("sync", false)
            .property("drop", true)
            .property("max-buffers", 1u32)
            .build()
            .context("appsink missing")?;

        // Ask for RGB at the capped resolution/fps
        let sink_caps = Caps::builder("video/x-raw")
            .field("format", "RGB")
            .field("width", width as i32)
            .field("height", height as i32)
            .field("framerate", gstreamer::Fraction::new(fps as i32, 1))
            .build();

        let appsink: AppSink = appsink_elem
            .clone()
            .dynamic_cast::<AppSink>()
            .map_err(|_| anyhow::anyhow!("AppSink cast failed"))?;
        appsink.set_caps(Some(&sink_caps));

        pipeline.add_many([&src, &videoconvert, &videoscale, &videorate, &appsink_elem])?;
        gstreamer::Element::link_many([&src, &videoconvert, &videoscale, &videorate, &appsink_elem])
            .context("Linking preview pipeline")?;

        // Frame callback — runs in the GStreamer streaming thread
        let running = Arc::new(AtomicBool::new(true));
        let running_cb = running.clone();

        appsink.set_callbacks(
            gstreamer_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    if !running_cb.load(Ordering::Relaxed) {
                        return Err(gstreamer::FlowError::Eos);
                    }

                    let sample = sink.pull_sample().map_err(|_| gstreamer::FlowError::Error)?;

                    let caps = sample.caps().ok_or(gstreamer::FlowError::Error)?;
                    let st = caps.structure(0).ok_or(gstreamer::FlowError::Error)?;
                    let w: i32 = st.get("width").unwrap_or(width as i32);
                    let h: i32 = st.get("height").unwrap_or(height as i32);

                    let buffer = sample.buffer().ok_or(gstreamer::FlowError::Error)?;
                    let map = buffer
                        .map_readable()
                        .map_err(|_| gstreamer::FlowError::Error)?;

                    let expected = (w * h * 3) as usize;
                    if map.len() >= expected {
                        // bounded(1): if the channel is already full, try_send fails
                        // (old frame is still there). That is fine — the consumer will
                        // drain it on the next poll and we simply skip this frame.
                        tx.try_send(RawFrame {
                            width: w as u32,
                            height: h as u32,
                            data: map[..expected].to_vec(),
                        })
                        .ok();
                    }

                    Ok(gstreamer::FlowSuccess::Ok)
                })
                .build(),
        );

        pipeline
            .set_state(State::Playing)
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("Pipeline start failed: {e}"))?;

        info!("Preview pipeline playing for {device} @ {width}×{height}@{fps}fps");

        Ok(PreviewPipeline {
            pipeline,
            frame_rx: rx,
            width,
            height,
            running,
        })
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.pipeline.set_state(State::Null).ok();
        debug!("Preview pipeline stopped");
    }
}

impl Drop for PreviewPipeline {
    fn drop(&mut self) {
        self.stop();
    }
}
