//! Frame-difference motion detector.

use image::RgbImage;

/// Detects motion by comparing the mean absolute difference between successive
/// frames. When the MAD exceeds `threshold` the frame is flagged as motion.
pub struct MotionDetector {
    previous: Option<RgbImage>,
    /// Pixel MAD threshold (0–255). Typical value: 15.
    pub threshold: f32,
}

impl MotionDetector {
    pub fn new(threshold: f32) -> Self {
        Self {
            previous: None,
            threshold,
        }
    }

    /// Feed the next frame and return `true` if motion was detected.
    pub fn detect(&mut self, frame: &RgbImage) -> bool {
        let Some(prev) = self.previous.take() else {
            self.previous = Some(frame.clone());
            return false;
        };

        let motion = if prev.dimensions() == frame.dimensions() {
            let diff: f64 = prev
                .pixels()
                .zip(frame.pixels())
                .map(|(a, b)| {
                    let d: i32 = a.0.iter().zip(b.0.iter())
                        .map(|(&x, &y)| (x as i32 - y as i32).abs())
                        .sum();
                    d as f64
                })
                .sum();
            let (w, h) = frame.dimensions();
            let mad = diff / (w * h * 3) as f64;
            mad > self.threshold as f64
        } else {
            false
        };

        self.previous = Some(frame.clone());
        motion
    }

    /// Reset the motion detector state.
    pub fn reset(&mut self) {
        self.previous = None;
    }
}
