//! Example Camova plugin: Sepia tone filter.
//!
//! Build with:
//!   cargo build --release --manifest-path plugins/sepia/Cargo.toml
//! Then load in Camova:
//!   plugin_manager.load("target/release/libsepia.so")

use image::RgbImage;

struct SepiaPlugin;

impl camova_lib::plugins::CamovaPlugin for SepiaPlugin {
    fn name(&self) -> &str {
        "sepia"
    }

    fn label(&self) -> &str {
        "Sepia Tone"
    }

    fn apply(&self, img: RgbImage) -> RgbImage {
        let (w, h) = img.dimensions();
        let mut out = RgbImage::new(w, h);

        for y in 0..h {
            for x in 0..w {
                let px = img.get_pixel(x, y);
                let [r, g, b] = px.0.map(|c| c as f32);
                let nr = (r * 0.393 + g * 0.769 + b * 0.189).min(255.0) as u8;
                let ng = (r * 0.349 + g * 0.686 + b * 0.168).min(255.0) as u8;
                let nb = (r * 0.272 + g * 0.534 + b * 0.131).min(255.0) as u8;
                out.put_pixel(x, y, image::Rgb([nr, ng, nb]));
            }
        }
        out
    }
}

/// # Safety
/// Returns a heap-allocated `SepiaPlugin` as a raw pointer. Camova will
/// box it immediately after calling this function.
#[no_mangle]
pub unsafe extern "C" fn create_plugin() -> *mut dyn camova_lib::plugins::CamovaPlugin {
    Box::into_raw(Box::new(SepiaPlugin))
}
