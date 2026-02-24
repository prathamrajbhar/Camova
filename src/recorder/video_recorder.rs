//! GStreamer-based MP4/H264 video recorder.
//!
//! Pipeline layout:
//!   appsrc → videoconvert → x264enc → mp4mux → filesink

use anyhow::Context;
use chrono::Local;
use gstreamer::prelude::*;
use gstreamer::{Caps, Element, ElementFactory, Pipeline, State};
use gstreamer_app::AppSrc;
use image::RgbImage;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tracing::{info, warn};

/// GStreamer video recorder that accepts raw RGB frames via [`push_frame`].
pub struct VideoRecorder {
    pipeline: Pipeline,
    appsrc: AppSrc,
    output_path: PathBuf,
    is_recording: Arc<AtomicBool>,
    width: u32,
    height: u32,
    fps: u32,
}

impl VideoRecorder {
    /// Build the recording pipeline.
    ///
    /// # Arguments
    /// * `output_dir` — directory where the MP4 file will be stored.
    /// * `width`, `height` — frame dimensions.
    /// * `fps` — target frame rate.
    pub fn new(
        output_dir: impl AsRef<Path>,
        width: u32,
        height: u32,
        fps: u32,
    ) -> anyhow::Result<Self> {
        let output_dir = output_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&output_dir).context("Creating output directory")?;

        let filename = format!(
            "camova_{}.mp4",
            Local::now().format("%Y%m%d_%H%M%S")
        );
        let output_path = output_dir.join(&filename);

        // ── Build pipeline ──────────────────────────────────────────────
        let pipeline = Pipeline::new();

        let appsrc_elem = ElementFactory::make("appsrc")
            .name("src")
            .build()
            .context("Creating appsrc; install gstreamer1.0-plugins-base")?;

        let videoconvert = ElementFactory::make("videoconvert")
            .build()
            .context("Creating videoconvert")?;

        let x264enc = ElementFactory::make("x264enc")
            .property_from_str("tune", "zerolatency")
            .property("bitrate", 4000u32)
            .build()
            .context("Creating x264enc; install gstreamer1.0-plugins-ugly")?;

        let mp4mux = ElementFactory::make("mp4mux")
            .build()
            .context("Creating mp4mux; install gstreamer1.0-plugins-good")?;

        let filesink = ElementFactory::make("filesink")
            .property("location", output_path.to_string_lossy().as_ref())
            .build()
            .context("Creating filesink")?;

        pipeline.add_many([&appsrc_elem, &videoconvert, &x264enc, &mp4mux, &filesink])?;
        Element::link_many([&appsrc_elem, &videoconvert, &x264enc, &mp4mux, &filesink])
            .context("Linking recorder pipeline")?;

        // Configure appsrc
        let appsrc: AppSrc = appsrc_elem
            .dynamic_cast::<AppSrc>()
            .map_err(|_| anyhow::anyhow!("Could not cast appsrc"))?;

        let caps = Caps::builder("video/x-raw")
            .field("format", "RGB")
            .field("width", width as i32)
            .field("height", height as i32)
            .field("framerate", gstreamer::Fraction::new(fps as i32, 1))
            .build();

        appsrc.set_caps(Some(&caps));
        appsrc.set_format(gstreamer::Format::Time);
        appsrc.set_is_live(true);

        Ok(VideoRecorder {
            pipeline,
            appsrc,
            output_path,
            is_recording: Arc::new(AtomicBool::new(false)),
            width,
            height,
            fps,
        })
    }

    /// Start recording.
    pub fn start(&self) -> anyhow::Result<()> {
        self.pipeline
            .set_state(State::Playing)
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("Failed to start recorder pipeline: {e}"))?;
        self.is_recording.store(true, Ordering::SeqCst);
        info!("Recording started → {}", self.output_path.display());
        Ok(())
    }

    /// Push a raw RGB frame into the pipeline.
    pub fn push_frame(&self, img: &RgbImage, timestamp_ns: u64) -> anyhow::Result<()> {
        if !self.is_recording.load(Ordering::SeqCst) {
            return Ok(());
        }

        let raw = img.as_raw();
        let mut buf = gstreamer::Buffer::with_size(raw.len()).context("Allocating GST buffer")?;

        {
            let buf_ref = buf.get_mut().unwrap();
            buf_ref.set_pts(gstreamer::ClockTime::from_nseconds(timestamp_ns));
            buf_ref.set_duration(gstreamer::ClockTime::from_nseconds(
                1_000_000_000 / self.fps as u64,
            ));
            let mut map = buf_ref
                .map_writable()
                .context("Mapping GST buffer for writing")?;
            map.as_mut_slice().copy_from_slice(raw);
        }

        self.appsrc
            .push_buffer(buf)
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("push_buffer failed: {e}"))
    }

    /// Stop recording and finalise the file.
    pub fn stop(&self) -> anyhow::Result<PathBuf> {
        if !self.is_recording.swap(false, Ordering::SeqCst) {
            return Ok(self.output_path.clone());
        }
        self.appsrc.end_of_stream().ok();
        self.pipeline
            .set_state(State::Null)
            .map(|_| ())
            .map_err(|e| anyhow::anyhow!("Pipeline teardown error: {e}"))?;
        info!("Recording saved → {}", self.output_path.display());
        Ok(self.output_path.clone())
    }

    pub fn is_recording(&self) -> bool {
        self.is_recording.load(Ordering::SeqCst)
    }

    pub fn output_path(&self) -> &Path {
        &self.output_path
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl Drop for VideoRecorder {
    fn drop(&mut self) {
        if self.is_recording.load(Ordering::SeqCst) {
            if let Err(e) = self.stop() {
                warn!("VideoRecorder drop error: {e}");
            }
        }
    }
}
