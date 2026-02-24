//! AI enhancement filter — denoise (bilateral-style) + unsharp-mask sharpen.
//!
//! A full neural-network pipeline would use ONNX/tract; this implementation
//! provides a high-quality CPU-based approximation using a Gaussian denoise
//! pass followed by unsharp masking.

use image::RgbImage;
use imageproc::filter::gaussian_blur_f32;

/// Denoise then sharpen.
pub fn apply(img: RgbImage) -> RgbImage {
    // Step 1: denoise with a gentle Gaussian blur
    let denoised = gaussian_blur_f32(&img, 0.8);

    // Step 2: unsharp mask — sharpen by adding the difference between
    // original and blurred back to the image with an amplification factor.
    let blurred = gaussian_blur_f32(&denoised, 1.5);
    let (w, h) = denoised.dimensions();
    let mut out = RgbImage::new(w, h);
    let amount = 1.5f32;

    for y in 0..h {
        for x in 0..w {
            let orig = denoised.get_pixel(x, y).0;
            let blur = blurred.get_pixel(x, y).0;
            let mut sharpened = [0u8; 3];
            for c in 0..3 {
                let diff = orig[c] as f32 - blur[c] as f32;
                let v = (orig[c] as f32 + amount * diff).clamp(0.0, 255.0) as u8;
                sharpened[c] = v;
            }
            out.put_pixel(x, y, image::Rgb(sharpened));
        }
    }

    out
}
