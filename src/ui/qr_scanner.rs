//! QR code scanner backed by `rqrr`.

use image::RgbImage;
use rqrr::PreparedImage;
use tracing::debug;

/// Attempt to decode QR codes in the given frame.
/// Returns the first decoded string if successful.
pub fn scan(img: &RgbImage) -> Option<String> {
    let luma: image::GrayImage = image::DynamicImage::ImageRgb8(img.clone()).into_luma8();
    let (w, h) = luma.dimensions();
    let mut prepared = PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| {
        luma.get_pixel(x as u32, y as u32).0[0]
    });

    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            debug!("QR decoded: {content}");
            return Some(content);
        }
    }
    None
}
