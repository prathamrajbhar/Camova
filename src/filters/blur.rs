//! Gaussian blur filter.

use image::RgbImage;
use imageproc::filter::gaussian_blur_f32;

/// Apply a Gaussian blur (σ ≈ 2.0) to the image.
pub fn apply(img: RgbImage) -> RgbImage {
    gaussian_blur_f32(&img, 2.0)
}
