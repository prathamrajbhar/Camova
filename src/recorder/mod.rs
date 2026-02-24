//! Video / image recording module.
//!
//! Provides:
//! - [`ImageRecorder`] — snapshot capture to PNG/JPEG with timestamp naming
//! - [`VideoRecorder`] — GStreamer-based MP4/H264 recording pipeline
//! - [`MotionDetector`] — frame-difference motion detection

pub mod image_recorder;
pub mod video_recorder;
pub mod motion;

pub use image_recorder::ImageRecorder;
pub use video_recorder::VideoRecorder;
pub use motion::MotionDetector;
