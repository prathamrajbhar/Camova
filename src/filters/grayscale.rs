//! Grayscale filter — converts RGB pixels to luminance.

use image::RgbImage;

/// Convert an RGB image to grayscale (luminance Y channel replicated).
pub fn apply(mut img: RgbImage) -> RgbImage {
    for pixel in img.pixels_mut() {
        let [r, g, b] = pixel.0;
        // BT.601 luma coefficients
        let y = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) as u8;
        pixel.0 = [y, y, y];
    }
    img
}
