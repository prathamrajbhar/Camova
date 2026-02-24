//! Face detection filter — skin-tone heuristic highlight.
//!
//! This implementation uses a skin-colour heuristic (YCbCr ranges) to highlight
//! likely face regions. For production use with full face detection, integrate
//! an ONNX model via the `tract` crate.

use image::RgbImage;

/// Detect likely skin pixels and draw bounding regions.
/// Pixels outside skin-tone range are dimmed to focus attention on faces.
pub fn apply(img: RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut out = RgbImage::new(w, h);

    for y in 0..h {
        for x in 0..w {
            let px = img.get_pixel(x, y);
            let [r, g, b] = px.0.map(|c| c as f32);

            // Convert RGB → YCbCr
            let y_comp = 16.0 + 65.481 * r / 255.0 + 128.553 * g / 255.0 + 24.966 * b / 255.0;
            let cb = 128.0 - 37.797 * r / 255.0 - 74.203 * g / 255.0 + 112.0 * b / 255.0;
            let cr = 128.0 + 112.0 * r / 255.0 - 93.786 * g / 255.0 - 18.214 * b / 255.0;

            let is_skin = y_comp > 16.0
                && y_comp < 235.0
                && (77.0..=127.0).contains(&cb)
                && (133.0..=173.0).contains(&cr);

            if is_skin {
                // Slightly enhance skin tones
                let nr = (r * 1.05).min(255.0) as u8;
                let ng = (g * 1.0) as u8;
                let nb = (b * 0.95) as u8;
                out.put_pixel(x, y, image::Rgb([nr, ng, nb]));
            } else {
                // Dim non-skin areas
                let nr = (r * 0.4) as u8;
                let ng = (g * 0.4) as u8;
                let nb = (b * 0.4) as u8;
                out.put_pixel(x, y, image::Rgb([nr, ng, nb]));
            }
        }
    }

    out
}
