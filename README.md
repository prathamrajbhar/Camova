# Camova 📷

A production-grade Linux desktop camera application written in Rust.

## Features

- Live camera preview (low-latency GStreamer pipeline)
- Image capture (PNG/JPEG) with auto-timestamp naming
- Video recording (MP4 / H264) via GStreamer
- Multiple camera support with dynamic V4L2 device discovery
- Resolution & FPS selector
- Real-time filters: Grayscale, Edge Detection, Blur, Face Detection, Low-Light Enhance, AI Enhance
- Mirror mode, Fullscreen, Grid overlay, Histogram overlay, Timestamp watermark
- QR code scanner
- Screenshot timer (0–10 s)
- Motion detection auto-recording
- Session history with file list
- Plugin system for custom filters (example: Sepia plugin)
- Built-in REST API server (`localhost:8765`) for remote capture
- Camera performance benchmark tool
- Hotkey support (`Space`/`C` = capture, `R` = record, `F`/`F11` = fullscreen, `Esc` = exit fullscreen)
- Dark mode default

---

## System Dependencies (Ubuntu / Debian)

```bash
sudo apt update
sudo apt install -y \
    libgtk-4-dev \
    libgstreamer1.0-dev \
    libgstreamer-plugins-base1.0-dev \
    gstreamer1.0-plugins-base \
    gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad \
    gstreamer1.0-plugins-ugly \
    gstreamer1.0-libav \
    libv4l-dev \
    v4l-utils \
    pkg-config \
    build-essential \
    libfontconfig1-dev \
    libcairo2-dev

# Make sure your user can access the camera
sudo usermod -aG video $USER
# Log out and back in (or: newgrp video)
```

## System Dependencies (Arch Linux)

```bash
sudo pacman -S --needed \
    gtk4 \
    gstreamer \
    gst-plugins-base \
    gst-plugins-good \
    gst-plugins-bad \
    gst-plugins-ugly \
    gst-libav \
    v4l-utils \
    pkg-config \
    base-devel \
    fontconfig \
    cairo
sudo usermod -aG video $USER
```

## System Dependencies (Fedora)

```bash
sudo dnf install -y \
    gtk4-devel \
    gstreamer1-devel \
    gstreamer1-plugins-base-devel \
    gstreamer1-plugins-good \
    gstreamer1-plugins-bad-free \
    gstreamer1-plugins-ugly-free \
    gstreamer1-libav \
    v4l-utils \
    pkgconf-pkg-config \
    gcc \
    fontconfig-devel \
    cairo-devel
sudo usermod -aG video $USER
```

---

## Build

```bash
# Debug build
cargo build

# Optimised release build (recommended)
cargo build --release

# Run directly
cargo run --release

# Or run the compiled binary
./target/release/camova
```

### Build the example Sepia plugin

```bash
cargo build --release --manifest-path plugins/sepia/Cargo.toml
# Plugin is now at: target/release/libsepia.so
```

---

## Running Tests

```bash
cargo test
```

Tests cover:
- Camera device discovery (returns non-panicking results even without hardware)
- All filter transformations (dimensions preserved, no panics)

---

## REST API

When Camova is running, a lightweight HTTP API is available at `http://127.0.0.1:8765`:

| Method | Endpoint           | Description             |
|--------|--------------------|-------------------------|
| GET    | `/status`          | Health check / version  |
| POST   | `/capture`         | Trigger image capture   |
| POST   | `/record/start`    | Start video recording   |
| POST   | `/record/stop`     | Stop video recording    |
| GET    | `/devices`         | List available cameras  |
| POST   | `/filter/{name}`   | Set active filter       |

Example:
```bash
curl -X POST http://127.0.0.1:8765/capture
curl -X POST http://127.0.0.1:8765/filter/grayscale
curl http://127.0.0.1:8765/devices
```

---

## Writing a Plugin

Create a new crate with `crate-type = ["cdylib"]` and implement `camova_lib::plugins::CamovaPlugin`:

```rust
use image::RgbImage;
use camova_lib::plugins::CamovaPlugin;

struct MyPlugin;

impl CamovaPlugin for MyPlugin {
    fn name(&self) -> &str { "my_plugin" }
    fn label(&self) -> &str { "My Custom Filter" }
    fn apply(&self, img: RgbImage) -> RgbImage { img /* transform here */ }
}

#[no_mangle]
pub unsafe extern "C" fn create_plugin() -> *mut dyn CamovaPlugin {
    Box::into_raw(Box::new(MyPlugin))
}
```

See `plugins/sepia/` for a complete working example.

---

## Configuration

Config is stored at `~/.config/camova/config.json` and is written on exit.
Captured media is saved to `~/Videos/Camova/` (or `~/Camova/` if `~/Videos` doesn't exist).

---

## Hotkeys

| Key         | Action                    |
|-------------|---------------------------|
| `Space` / `C` | Capture image           |
| `R`         | Toggle video recording    |
| `F` / `F11` | Toggle fullscreen         |
| `Escape`    | Exit fullscreen           |

---

## Permissions

If you see `Permission denied` for `/dev/video*`:
```bash
sudo usermod -aG video $USER
# then log out and back in
```

---

## Architecture

```
src/
├── main.rs          # Entry point, Tokio runtime, GTK application
├── lib.rs           # Library root (re-exports modules for plugins)
├── camera/
│   ├── mod.rs       # Device discovery
│   └── device.rs    # V4L2 CameraDevice, CameraFormat, capability query
├── config/
│   └── mod.rs       # AppConfig — JSON persistence
├── filters/
│   ├── mod.rs       # Filter enum, grid/watermark helpers
│   ├── grayscale.rs
│   ├── edge.rs
│   ├── blur.rs
│   ├── face.rs
│   ├── lowlight.rs
│   └── ai_enhance.rs
├── recorder/
│   ├── mod.rs
│   ├── image_recorder.rs  # PNG/JPEG snapshot
│   ├── video_recorder.rs  # GStreamer MP4/H264 pipeline
│   └── motion.rs          # Frame-diff motion detector
├── plugins/
│   ├── mod.rs
│   ├── api.rs             # CamovaPlugin trait
│   └── manager.rs         # Dynamic .so loader
├── api/
│   └── mod.rs             # Axum REST API server
└── ui/
    ├── mod.rs
    ├── app_window.rs      # Main GTK4 window
    ├── gst_pipeline.rs    # GStreamer preview pipeline
    ├── histogram.rs       # Cairo histogram renderer
    ├── qr_scanner.rs      # rqrr QR decoder
    └── benchmark.rs       # FPS benchmark tool

plugins/
└── sepia/               # Example plugin crate
    ├── Cargo.toml
    └── src/lib.rs
```
