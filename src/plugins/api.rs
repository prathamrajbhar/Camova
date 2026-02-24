//! Public plugin trait that every Camova plugin must implement.

use image::RgbImage;

/// The trait that every Camova plugin must implement.
///
/// The shared library must export the following C symbol:
/// ```c
/// CamovaPlugin* create_plugin();
/// ```
/// In Rust (in your plugin crate):
/// ```rust,no_run,ignore
/// #[no_mangle]
/// pub extern "C" fn create_plugin() -> *mut dyn camova_lib::plugins::CamovaPlugin {
///     Box::into_raw(Box::new(MyPlugin))
/// }
/// ```
pub trait CamovaPlugin: Send + Sync {
    /// Unique plugin identifier, e.g. `"sepia"`.
    fn name(&self) -> &str;

    /// Human-readable label shown in the UI.
    fn label(&self) -> &str;

    /// Process a single frame. Must return an image of the same dimensions.
    fn apply(&self, img: RgbImage) -> RgbImage;
}
