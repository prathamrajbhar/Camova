//! Edge detection filter — Sobel operator on luminance channel.

use image::{GrayImage, RgbImage};
use imageproc::filter::filter3x3;

/// Apply a Sobel edge-detection filter and return the result as an RGB image.
pub fn apply(img: RgbImage) -> RgbImage {
    // Convert to luma
    let gray: GrayImage = image::DynamicImage::ImageRgb8(img).into_luma8();

    // Sobel kernels (f32)
    let sobel_x: [f32; 9] = [-1.0, 0.0, 1.0, -2.0, 0.0, 2.0, -1.0, 0.0, 1.0];
    let sobel_y: [f32; 9] = [-1.0, -2.0, -1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 1.0];

    let gx: GrayImage = filter3x3(&gray, &sobel_x);
    let gy: GrayImage = filter3x3(&gray, &sobel_y);

    let (w, h) = gray.dimensions();
    let mut out = RgbImage::new(w, h);

    for y in 0..h {
        for x in 0..w {
            let vx = gx.get_pixel(x, y).0[0] as f32;
            let vy = gy.get_pixel(x, y).0[0] as f32;
            let mag = (vx * vx + vy * vy).sqrt().min(255.0) as u8;
            out.put_pixel(x, y, image::Rgb([mag, mag, mag]));
        }
    }

    out
}
