//! Low-light enhancement filter — gamma correction + CLAHE-style contrast boost.

use image::RgbImage;

/// Brighten a dark frame using gamma correction followed by a simple
/// histogram stretch.
pub fn apply(img: RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let mut out = RgbImage::new(w, h);

    // Build per-channel min/max for contrast stretch
    let mut min = [255u8; 3];
    let mut max = [0u8; 3];
    for px in img.pixels() {
        for c in 0..3 {
            min[c] = min[c].min(px.0[c]);
            max[c] = max[c].max(px.0[c]);
        }
    }

    // Gamma table (γ = 0.5 = brighten)
    let gamma_table: Vec<u8> = (0u32..=255)
        .map(|v| ((v as f32 / 255.0).powf(0.5) * 255.0) as u8)
        .collect();

    for y in 0..h {
        for x in 0..w {
            let px = img.get_pixel(x, y);
            let mut channels = [0u8; 3];
            for c in 0..3 {
                // Contrast stretch
                let range = (max[c] as i32 - min[c] as i32).max(1);
                let stretched =
                    ((px.0[c] as i32 - min[c] as i32) * 255 / range).clamp(0, 255) as u8;
                // Gamma brighten
                channels[c] = gamma_table[stretched as usize];
            }
            out.put_pixel(x, y, image::Rgb(channels));
        }
    }

    out
}
