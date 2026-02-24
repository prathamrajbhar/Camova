//! Histogram overlay renderer.

use image::RgbImage;

/// Compute per-channel histograms for an RGB image.
/// Returns three arrays of 256 `f32` values normalised to [0, 1].
pub fn compute(img: &RgbImage) -> ([f32; 256], [f32; 256], [f32; 256]) {
    let mut r = [0u32; 256];
    let mut g = [0u32; 256];
    let mut b = [0u32; 256];

    for px in img.pixels() {
        r[px.0[0] as usize] += 1;
        g[px.0[1] as usize] += 1;
        b[px.0[2] as usize] += 1;
    }

    let max_r = *r.iter().max().unwrap_or(&1) as f32;
    let max_g = *g.iter().max().unwrap_or(&1) as f32;
    let max_b = *b.iter().max().unwrap_or(&1) as f32;

    let mut rn = [0f32; 256];
    let mut gn = [0f32; 256];
    let mut bn = [0f32; 256];
    for i in 0..256 {
        rn[i] = r[i] as f32 / max_r;
        gn[i] = g[i] as f32 / max_g;
        bn[i] = b[i] as f32 / max_b;
    }
    (rn, gn, bn)
}

/// Draw the histogram onto a Cairo context in the given area.
pub fn draw(
    cr: &cairo::Context,
    img: &RgbImage,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) {
    let (rh, gh, bh) = compute(img);

    cr.save().ok();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    cr.rectangle(x, y, width, height);
    cr.fill().ok();

    let bin_w = width / 256.0;

    for (hist, (fr, fg, fb)) in [
        (&rh, (1.0f64, 0.2, 0.2)),
        (&gh, (0.2, 1.0, 0.2)),
        (&bh, (0.2, 0.4, 1.0)),
    ] {
        cr.set_source_rgba(fr, fg, fb, 0.7);
        for i in 0..256 {
            let bar_h = hist[i] as f64 * height;
            cr.rectangle(
                x + i as f64 * bin_w,
                y + height - bar_h,
                bin_w,
                bar_h,
            );
        }
        cr.fill().ok();
    }

    cr.restore().ok();
}
