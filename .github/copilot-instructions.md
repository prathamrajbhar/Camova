You are a senior Rust systems engineer.

Build a fully functional, production-grade Linux desktop camera application in Rust.

Project Name: CamBox

Requirements:

1. Core Stack:
   - Rust (stable)
   - GTK4 or Tauri (for GUI)
   - GStreamer (for camera streaming)
   - V4L2 backend support
   - OpenCV (for image processing features)
   - Tokio for async tasks
   - Serde for configuration management

2. Core Features:
   - Detect all available cameras dynamically (V4L2 device discovery)
   - Live camera preview (low-latency)
   - Capture image (PNG/JPEG)
   - Record video (MP4 using H264 encoder)
   - Switch between cameras
   - Resolution selector (based on device capabilities)
   - Frame rate selector
   - Mirror mode
   - Fullscreen mode

3. Advanced Features:
   - Real-time filters:
        - Grayscale
        - Edge detection
        - Blur
        - Face detection
   - QR code scanner
   - Screenshot timer
   - Motion detection recording
   - Low-light enhancement
   - Histogram overlay
   - Grid overlay (rule of thirds)
   - Timestamp watermark
   - Auto file naming with timestamp

4. Unique Features:
   - AI enhancement mode (denoise + sharpen)
   - Background blur (simulate portrait mode)
   - GPU acceleration if available
   - Plugin system for adding custom filters
   - Camera performance benchmark tool
   - Built-in mini API server (localhost REST API to trigger capture)
   - Hotkey support
   - Session history with preview thumbnails

5. Architecture:
   - Modular project structure:
        src/
            main.rs
            camera/
            ui/
            filters/
            recorder/
            config/
            plugins/
   - Clean separation of UI and backend logic
   - Error handling using anyhow or thiserror
   - Logging with tracing

6. UX Requirements:
   - Minimal modern UI
   - Dark mode default
   - Smooth animations
   - Non-blocking UI
   - Status bar (fps, resolution, recording state)

7. Output:
   - Complete Cargo.toml
   - All Rust source files
   - Build instructions
   - Instructions to install system dependencies on Ubuntu
   - Example plugin
   - Unit tests for camera detection and filters

8. Performance:
   - Must maintain 30+ FPS
   - Avoid memory leaks
   - Graceful shutdown handling

9. Linux Compatibility:
   - Works on Ubuntu, Arch, Fedora
   - Handles permissions (/dev/video*)
   - Detects missing dependencies and prints clear error

Generate clean, well-commented Rust code.
Do not use placeholders.
The project must compile.