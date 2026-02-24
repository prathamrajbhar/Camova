//! V4L2 camera device abstraction backed by the `v4l` crate.

use thiserror::Error;
use v4l::prelude::*;
use v4l::video::Capture;

/// Errors that can occur during device discovery or capability query.
#[derive(Debug, Error)]
pub enum DiscoveryError {
    #[error("Could not open device '{path}': {source}")]
    Open {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Device '{path}' does not support video capture")]
    NotCapture { path: String },

    #[error("Could not query capabilities for '{path}': {source}")]
    Capabilities {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("Could not enumerate formats for '{path}': {source}")]
    FormatEnum {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

/// A pixel format + resolution + frame-rate combination supported by a camera.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CameraFormat {
    /// FourCC string, e.g. `"MJPG"` or `"YUYV"`.
    pub fourcc: String,
    pub width: u32,
    pub height: u32,
    /// Preferred frame rate (numerator/denominator).
    pub fps_num: u32,
    pub fps_den: u32,
}

impl CameraFormat {
    /// Human-readable label shown in the resolution selector.
    pub fn label(&self) -> String {
        let fps = if self.fps_den > 0 {
            self.fps_num / self.fps_den
        } else {
            0
        };
        format!("{}×{} @ {}fps ({})", self.width, self.height, fps, self.fourcc)
    }
}

/// A discovered V4L2 camera device with its capabilities list.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CameraDevice {
    /// Kernel path, e.g. `/dev/video0`.
    pub path: String,
    /// Human-readable name reported by the driver.
    pub name: String,
    /// All supported format/resolution/fps combinations.
    pub formats: Vec<CameraFormat>,
}

impl CameraDevice {
    /// Open a V4L2 device and enumerate its formats.
    pub fn open(path: &std::path::Path) -> Result<Self, DiscoveryError> {
        let path_str = path.to_string_lossy().to_string();

        let dev = Device::with_path(path).map_err(|e| DiscoveryError::Open {
            path: path_str.clone(),
            source: std::io::Error::other(e.to_string()),
        })?;

        let caps = dev.query_caps().map_err(|e| DiscoveryError::Capabilities {
            path: path_str.clone(),
            source: std::io::Error::other(e.to_string()),
        })?;

        // Only keep actual capture devices
        if !caps
            .capabilities
            .contains(v4l::capability::Flags::VIDEO_CAPTURE)
        {
            return Err(DiscoveryError::NotCapture {
                path: path_str.clone(),
            });
        }

        let name = caps.card.clone();
        let formats = Self::enumerate_formats(&dev, &path_str)?;

        Ok(CameraDevice {
            path: path_str,
            name,
            formats,
        })
    }

    /// Return the first format matching the requested resolution, or the first
    /// available format if none matches.
    pub fn best_format(&self, width: u32, height: u32) -> Option<&CameraFormat> {
        self.formats
            .iter()
            .find(|f| f.width == width && f.height == height)
            .or_else(|| self.formats.first())
    }

    // ── private helpers ───────────────────────────────────────────────────

    fn enumerate_formats(dev: &Device, path_str: &str) -> Result<Vec<CameraFormat>, DiscoveryError> {
        let mut formats = Vec::new();

        let fmts = dev
            .enum_formats()
            .map_err(|e| DiscoveryError::FormatEnum {
                path: path_str.to_string(),
                source: std::io::Error::other(e.to_string()),
            })?;

        for fmt_desc in fmts {
            let fourcc = fmt_desc.fourcc.to_string();
            if let Ok(sizes) = dev.enum_framesizes(fmt_desc.fourcc) {
                for sz in sizes {
                    match sz.size {
                        v4l::framesize::FrameSizeEnum::Discrete(disc) => {
                            let fps = Self::best_fps(dev, fmt_desc.fourcc, disc.width, disc.height);
                            formats.push(CameraFormat {
                                fourcc: fourcc.clone(),
                                width: disc.width,
                                height: disc.height,
                                fps_num: fps.0,
                                fps_den: fps.1,
                            });
                        }
                        v4l::framesize::FrameSizeEnum::Stepwise(step) => {
                            // Just pick the max resolution for stepwise
                            let w = step.max_width;
                            let h = step.max_height;
                            let fps = Self::best_fps(dev, fmt_desc.fourcc, w, h);
                            formats.push(CameraFormat {
                                fourcc: fourcc.clone(),
                                width: w,
                                height: h,
                                fps_num: fps.0,
                                fps_den: fps.1,
                            });
                        }
                    }
                }
            }
        }

        // Sort by resolution descending, then fps descending
        formats.sort_by(|a, b| {
            let ra = a.width * a.height;
            let rb = b.width * b.height;
            rb.cmp(&ra).then_with(|| {
                let fa = if a.fps_den > 0 { a.fps_num / a.fps_den } else { 0 };
                let fb = if b.fps_den > 0 { b.fps_num / b.fps_den } else { 0 };
                fb.cmp(&fa)
            })
        });

        Ok(formats)
    }

    /// Query the best (highest fps) frame interval for a given format/size.
    fn best_fps(dev: &Device, fourcc: v4l::FourCC, width: u32, height: u32) -> (u32, u32) {
        let Ok(intervals) = dev.enum_frameintervals(fourcc, width, height) else {
            return (30, 1);
        };
        let mut best: Option<(u32, u32)> = None;
        for iv in intervals {
            match iv.interval {
                v4l::frameinterval::FrameIntervalEnum::Discrete(d) => {
                    // interval is denominator/numerator for fps,
                    // so fps = numerator/denominator
                    let fps_num = d.denominator;
                    let fps_den = d.numerator;
                    if let Some((bn, bd)) = best {
                        if fps_den > 0 && bd > 0 && fps_num / fps_den > bn / bd {
                            best = Some((fps_num, fps_den));
                        }
                    } else {
                        best = Some((fps_num, fps_den));
                    }
                }
                v4l::frameinterval::FrameIntervalEnum::Stepwise(_) => {
                    // Default to 30 fps for stepwise
                    if best.is_none() {
                        best = Some((30, 1));
                    }
                }
            }
        }
        best.unwrap_or((30, 1))
    }
}
