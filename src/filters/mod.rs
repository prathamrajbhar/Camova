//! Image filter pipeline.
//!
//! Each filter takes an `image::RgbImage` and returns a new (or the same)
//! `image::RgbImage`.  Filters are composable and zero-allocation when
//! possible.

pub mod blur;
pub mod edge;
pub mod face;
pub mod grayscale;
pub mod lowlight;
pub mod ai_enhance;

use image::RgbImage;

/// All available built-in filters.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Filter {
    None,
    Grayscale,
    Edge,
    Blur,
    Face,
    LowLight,
    AiEnhance,
}

impl Filter {
    /// Return the display name shown in the UI.
    pub fn label(&self) -> &'static str {
        match self {
            Filter::None => "None",
            Filter::Grayscale => "Grayscale",
            Filter::Edge => "Edge Detection",
            Filter::Blur => "Blur",
            Filter::Face => "Face Detection",
            Filter::LowLight => "Low-Light Enhance",
            Filter::AiEnhance => "AI Enhance",
        }
    }

    /// Parse from config string.
    pub fn from_str(s: &str) -> Self {
        match s {
            "grayscale" => Filter::Grayscale,
            "edge" => Filter::Edge,
            "blur" => Filter::Blur,
            "face" => Filter::Face,
            "lowlight" => Filter::LowLight,
            "ai_enhance" => Filter::AiEnhance,
            _ => Filter::None,
        }
    }

    /// Serialisable string key.
    pub fn key(&self) -> &'static str {
        match self {
            Filter::None => "none",
            Filter::Grayscale => "grayscale",
            Filter::Edge => "edge",
            Filter::Blur => "blur",
            Filter::Face => "face",
            Filter::LowLight => "lowlight",
            Filter::AiEnhance => "ai_enhance",
        }
    }

    /// List of all filters for building UI menus.
    pub fn all() -> &'static [Filter] {
        &[
            Filter::None,
            Filter::Grayscale,
            Filter::Edge,
            Filter::Blur,
            Filter::Face,
            Filter::LowLight,
            Filter::AiEnhance,
        ]
    }

    /// Apply this filter to a frame.
    pub fn apply(&self, img: RgbImage) -> RgbImage {
        match self {
            Filter::None => img,
            Filter::Grayscale => grayscale::apply(img),
            Filter::Edge => edge::apply(img),
            Filter::Blur => blur::apply(img),
            Filter::Face => face::apply(img),
            Filter::LowLight => lowlight::apply(img),
            Filter::AiEnhance => ai_enhance::apply(img),
        }
    }
}

/// Draw a "rule of thirds" grid on a mutable image.
pub fn draw_grid(img: &mut RgbImage) {
    let (w, h) = img.dimensions();
    let third_w = w / 3;
    let third_h = h / 3;
    let color = image::Rgb([200u8, 200, 200]);

    // Vertical lines
    for x in [third_w, 2 * third_w] {
        for y in 0..h {
            img.put_pixel(x, y, color);
        }
    }
    // Horizontal lines
    for y in [third_h, 2 * third_h] {
        for x in 0..w {
            img.put_pixel(x, y, color);
        }
    }
}

/// Burn a timestamp string into the bottom-right corner of the image.
/// Uses ab_glyph and imageproc for text rendering.
pub fn draw_timestamp(img: &mut RgbImage, text: &str) {
    use ab_glyph::PxScale;
    use imageproc::drawing::draw_text_mut;
    use image::Rgb;

    // Try to load a system font
    let font_paths = [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];

    let font_data = font_paths.iter().find_map(|p| std::fs::read(p).ok());
    let Some(data) = font_data else { return };

    let Ok(font) = ab_glyph::FontVec::try_from_vec(data) else { return };

    let scale = PxScale::from(18.0);
    let (w, h) = img.dimensions();
    let x_pos = (w as i32) - (text.len() as i32 * 10) - 8;
    let y_pos = (h as i32) - 28;
    // Shadow
    draw_text_mut(img, Rgb([0u8, 0, 0]), x_pos + 1, y_pos + 1, scale, &font, text);
    // Text
    draw_text_mut(img, Rgb([255u8, 255, 255]), x_pos, y_pos, scale, &font, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    fn make_test_image(w: u32, h: u32) -> RgbImage {
        let mut img = RgbImage::new(w, h);
        // Fill with a test gradient
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(x, y, image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
            }
        }
        img
    }

    #[test]
    fn grayscale_preserves_dimensions() {
        let img = make_test_image(320, 240);
        let (w, h) = img.dimensions();
        let out = Filter::Grayscale.apply(img);
        assert_eq!(out.dimensions(), (w, h));
    }

    #[test]
    fn blur_filter_runs() {
        let img = make_test_image(64, 64);
        let out = Filter::Blur.apply(img);
        assert_eq!(out.dimensions(), (64, 64));
    }

    #[test]
    fn edge_filter_runs() {
        let img = make_test_image(64, 64);
        let out = Filter::Edge.apply(img);
        assert_eq!(out.dimensions(), (64, 64));
    }

    #[test]
    fn none_filter_is_identity() {
        let img = make_test_image(32, 32);
        let original_pixel = *img.get_pixel(10, 10);
        let out = Filter::None.apply(img);
        assert_eq!(*out.get_pixel(10, 10), original_pixel);
    }

    #[test]
    fn grid_overlay_does_not_panic() {
        let mut img = make_test_image(300, 300);
        draw_grid(&mut img);
    }
}
