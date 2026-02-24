//! Image snapshot capture with auto-naming and optional watermark.

use anyhow::Context;
use chrono::Local;
use image::RgbImage;
use std::path::{Path, PathBuf};
use tracing::info;

/// Captures single frames to disk.
pub struct ImageRecorder {
    output_dir: PathBuf,
}

impl ImageRecorder {
    /// Create recorder that stores files in `output_dir` (created if absent).
    pub fn new(output_dir: impl AsRef<Path>) -> anyhow::Result<Self> {
        let output_dir = output_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&output_dir).context("Creating output directory")?;
        Ok(Self { output_dir })
    }

    /// Save an image as PNG. Returns the saved path.
    pub fn save_png(&self, img: &RgbImage) -> anyhow::Result<PathBuf> {
        let path = self.output_dir.join(self.timestamped_name("png"));
        img.save(&path)
            .with_context(|| format!("Saving PNG to {}", path.display()))?;
        info!("Saved PNG: {}", path.display());
        Ok(path)
    }

    /// Save an image as JPEG (quality 90). Returns the saved path.
    pub fn save_jpeg(&self, img: &RgbImage, quality: u8) -> anyhow::Result<PathBuf> {
        let path = self.output_dir.join(self.timestamped_name("jpg"));
        let mut file =
            std::fs::File::create(&path).with_context(|| format!("Creating {}", path.display()))?;
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, quality);
        encoder
            .encode_image(&image::DynamicImage::ImageRgb8(img.clone()))
            .with_context(|| format!("Encoding JPEG to {}", path.display()))?;
        info!("Saved JPEG: {}", path.display());
        Ok(path)
    }

    fn timestamped_name(&self, ext: &str) -> String {
        format!(
            "camova_{}.{}",
            Local::now().format("%Y%m%d_%H%M%S_%3f"),
            ext
        )
    }
}
