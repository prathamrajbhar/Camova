//! Dynamic plugin loader and registry.

use super::api::CamovaPlugin;
use anyhow::Context;
use image::RgbImage;
use libloading::{Library, Symbol};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tracing::{info, warn};

/// Signature of the plugin constructor exported from shared libraries.
#[allow(improper_ctypes_definitions)]
type CreatePluginFn = unsafe extern "C" fn() -> *mut dyn CamovaPlugin;

/// Loaded plugin entry.
struct PluginEntry {
    plugin: Box<dyn CamovaPlugin>,
    /// Kept alive so the shared library is not unloaded.
    _lib: Arc<Library>,
}

/// Registry of all loaded plugins.
pub struct PluginManager {
    plugins: RwLock<HashMap<String, PluginEntry>>,
}

impl PluginManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            plugins: RwLock::new(HashMap::new()),
        })
    }

    /// Load a plugin from a `.so` shared library.
    ///
    /// # Safety
    /// Calls into foreign code (`create_plugin`). The library must export a
    /// valid `CamovaPlugin`.
    pub fn load(&self, path: impl AsRef<Path>) -> anyhow::Result<()> {
        let path = path.as_ref();
        // SAFETY: We immediately box the raw pointer returned by the library.
        let lib = unsafe { Library::new(path) }
            .with_context(|| format!("Opening plugin library {}", path.display()))?;

        let lib = Arc::new(lib);

        let plugin: Box<dyn CamovaPlugin> = unsafe {
            let constructor: Symbol<CreatePluginFn> = lib
                .get(b"create_plugin\0")
                .with_context(|| format!("Symbol 'create_plugin' not found in {}", path.display()))?;
            let raw = constructor();
            if raw.is_null() {
                anyhow::bail!("create_plugin() returned null");
            }
            Box::from_raw(raw)
        };

        let name = plugin.name().to_string();
        info!("Loaded plugin '{}' from {}", name, path.display());

        self.plugins.write().insert(
            name,
            PluginEntry {
                plugin,
                _lib: lib,
            },
        );

        Ok(())
    }

    /// Unload a plugin by name.
    pub fn unload(&self, name: &str) {
        if self.plugins.write().remove(name).is_some() {
            info!("Unloaded plugin '{name}'");
        } else {
            warn!("Tried to unload unknown plugin '{name}'");
        }
    }

    /// Apply a named plugin to a frame, or return the frame unchanged if not
    /// found.
    pub fn apply_plugin(&self, name: &str, img: RgbImage) -> RgbImage {
        let guard = self.plugins.read();
        if let Some(entry) = guard.get(name) {
            entry.plugin.apply(img)
        } else {
            img
        }
    }

    /// Return names and labels of all loaded plugins.
    pub fn list(&self) -> Vec<(String, String)> {
        self.plugins
            .read()
            .values()
            .map(|e| (e.plugin.name().to_string(), e.plugin.label().to_string()))
            .collect()
    }
}

impl Default for PluginManager {
    fn default() -> Self {
        Self {
            plugins: RwLock::new(HashMap::new()),
        }
    }
}
