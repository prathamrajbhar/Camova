//! Plugin system for custom image filters.
//!
//! A plugin is a shared library (`.so`) that exports a C ABI symbol called
//! `create_plugin` returning a `Box<dyn CamovaPlugin>`.
//!
//! # Example usage at runtime
//! ```text
//! let pm = PluginManager::new();
//! pm.load("/path/to/libmy_plugin.so").unwrap();
//! let img = pm.apply_plugin("my_plugin", img);
//! ```

pub mod manager;
pub mod api;

pub use api::CamovaPlugin;
pub use manager::PluginManager;
