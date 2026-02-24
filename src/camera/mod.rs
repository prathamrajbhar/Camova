//! Camera module — V4L2 device discovery and capability querying.

pub mod device;

pub use device::{CameraDevice, CameraFormat, DiscoveryError};

use std::path::PathBuf;
use tracing::{debug, warn};

/// Scan `/dev/video*` nodes and return all usable [`CameraDevice`]s.
///
/// Devices that cannot be opened (permission error, not a V4L2 device, etc.)
/// are silently skipped so the caller always receives a usable list.
pub fn discover_devices() -> Vec<CameraDevice> {
    let mut devices = Vec::new();

    for index in 0..64u32 {
        let path = PathBuf::from(format!("/dev/video{index}"));
        if !path.exists() {
            debug!("No device at {}", path.display());
            continue;
        }
        match CameraDevice::open(&path) {
            Ok(dev) => {
                debug!("Discovered camera: {} — {}", path.display(), dev.name);
                devices.push(dev);
            }
            Err(e) => {
                warn!("Skipping {}: {e}", path.display());
            }
        }
    }

    devices
}

/// Attempt to open a specific device path and return its [`CameraDevice`].
pub fn open_device(path: &str) -> Result<CameraDevice, DiscoveryError> {
    CameraDevice::open(&PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discover_returns_vec() {
        // Should not panic — may be empty in CI
        let devices = discover_devices();
        for d in &devices {
            assert!(!d.name.is_empty(), "Device name must not be empty");
            assert!(!d.path.is_empty(), "Device path must not be empty");
        }
    }
}
