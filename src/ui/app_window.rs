//! Main GTK4 application window for Camova.
//!
//! Performance model:
//!   GStreamer appsink → bounded(2) channel → RawFrame
//!     → background std::thread (ProcessorThread):
//!         apply filter · mirror · grid · watermark · QR · motion
//!         RGB→BGRA conversion (vectorisable chunks)
//!         store in Arc<Mutex<Option<RenderedFrame>>>
//!     → GTK timeout_add_local 16 ms:
//!         read RenderedFrame (lock, clone, unlock)
//!         upload to Cairo surface → queue_draw()

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cairo::Context;
use glib::timeout_add_local;
use gtk4::prelude::*;
use gtk4::{
    Application, ApplicationWindow, Box as GtkBox, Button, CheckButton,
    DrawingArea, DropDown, HeaderBar, Label, Orientation,
    Paned, ScrolledWindow, Separator, StringList,
    ToggleButton, Overlay,
};
use image::RgbImage;
use tracing::{info, warn};

use camova_lib::camera::{self, CameraDevice};
use camova_lib::config::AppConfig;
use camova_lib::filters::Filter;
use camova_lib::recorder::{ImageRecorder, MotionDetector, VideoRecorder};

use super::gst_pipeline::PreviewPipeline;
use super::{histogram, qr_scanner};

// ── Rendered frame shared between processor thread and GTK ───────────────────

/// BGRA bytes ready for a Cairo surface (Cairo Rgb24 = BGRX on LE = BGRA here).
#[derive(Clone)]
struct RenderedFrame {
    width: u32,
    height: u32,
    /// Length == width * stride, where stride = cairo Rgb24 stride.
    bgra: Vec<u8>,
    stride: i32,
}

type SharedFrame = Arc<Mutex<Option<Arc<RenderedFrame>>>>;

#[derive(Clone)]
struct ProcessorConfig {
    active_filter: Filter,
    mirror: bool,
    show_grid: bool,
    timestamp_watermark: bool,
    qr_mode: bool,
    motion_detection: bool,
}

// ── Application state (GTK main thread only) ─────────────────────────────────

struct State {
    config: AppConfig,
    devices: Vec<CameraDevice>,
    current_device_idx: usize,
    active_filter: Filter,
    pipeline: Option<PreviewPipeline>,
    video_recorder: Option<VideoRecorder>,
    image_recorder: Option<ImageRecorder>,
    last_frame: Option<RgbImage>,
    mirror: bool,
    show_grid: bool,
    show_histogram: bool,
    qr_mode: bool,
    motion_detection: bool,
    screenshot_timer: Option<(Instant, Duration)>,
    session_history: Vec<std::path::PathBuf>,
    /// Indicates processor thread needs to be restarted with new pipeline.
    processor_handle: Option<std::thread::JoinHandle<()>>,
    shared_frame: SharedFrame,
    processor_config: Arc<Mutex<ProcessorConfig>>,
}

impl State {
    fn new(config: AppConfig) -> Self {
        let devices = camera::discover_devices();
        let mirror = config.mirror;
        let show_grid = config.show_grid;
        let show_histogram = config.show_histogram;
        let qr_mode = config.qr_scanner;
        let motion_detection = config.motion_detection;
        let active_filter = Filter::from_str(&config.active_filter.clone());
        let timestamp_watermark = config.timestamp_watermark;

        Self {
            config,
            devices,
            current_device_idx: 0,
            active_filter: active_filter.clone(),
            pipeline: None,
            video_recorder: None,
            image_recorder: None,
            last_frame: None,
            mirror,
            show_grid,
            show_histogram,
            qr_mode,
            motion_detection,
            screenshot_timer: None,
            session_history: Vec::new(),
            processor_handle: None,
            shared_frame: Arc::new(Mutex::new(None)),
            processor_config: Arc::new(Mutex::new(ProcessorConfig {
                active_filter,
                mirror,
                show_grid,
                timestamp_watermark,
                qr_mode,
                motion_detection,
            })),
        }
    }

    fn start_pipeline(&mut self) -> anyhow::Result<()> {
        self.stop_pipeline();

        if self.devices.is_empty() {
            return Err(anyhow::anyhow!("No cameras found"));
        }

        let dev = &self.devices[self.current_device_idx];
        let fmt = dev
            .formats
            .get(self.config.last_format_index)
            .unwrap_or(&dev.formats[0]);

        // Cap width/height to 1280×720 for performance
        let w = fmt.width.min(1280);
        let h = fmt.height.min(720);
        let fps = if fmt.fps_den > 0 {
            fmt.fps_num / fmt.fps_den
        } else {
            30
        };

        let pipeline = PreviewPipeline::new(&dev.path, w, h, fps)?;
        let rx = pipeline.frame_rx.clone();
        self.pipeline = Some(pipeline);
        self.image_recorder = ImageRecorder::new(&self.config.output_dir).ok();

        // Spawn background processor thread
        let shared = self.shared_frame.clone();
        let processor_cfg = self.processor_config.clone();

        let handle = std::thread::spawn(move || {
            let mut motion_det = MotionDetector::new(15.0);

            loop {
                let raw_frame = match rx.recv() {
                    Ok(f) => f,
                    Err(_) => break, // pipeline dropped
                };

                let w = raw_frame.width;
                let h = raw_frame.height;
                let Some(mut rgb) = RgbImage::from_raw(w, h, raw_frame.data) else {
                    continue;
                };

                let cfg = match processor_cfg.lock() {
                    Ok(guard) => guard.clone(),
                    Err(_) => continue,
                };

                // Apply filter
                rgb = cfg.active_filter.apply(rgb);

                // Mirror
                if cfg.mirror {
                    rgb = image::imageops::flip_horizontal(&rgb);
                }

                // Grid overlay
                if cfg.show_grid {
                    camova_lib::filters::draw_grid(&mut rgb);
                }

                // Timestamp watermark
                if cfg.timestamp_watermark {
                    let ts = chrono::Local::now()
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string();
                    camova_lib::filters::draw_timestamp(&mut rgb, &ts);
                }

                // QR scanner (non-blocking attempt)
                if cfg.qr_mode {
                    if let Some(text) = qr_scanner::scan(&rgb) {
                        info!("QR detected: {text}");
                    }
                }

                // Motion detection
                if cfg.motion_detection {
                    let _triggered = motion_det.detect(&rgb);
                }

                // RGB → BGRA (Cairo Rgb24 = 4 bytes/px, LE: B G R X)
                let stride = cairo::Format::Rgb24
                    .stride_for_width(w)
                    .unwrap_or((w * 4) as i32) as usize;
                let mut bgra = vec![0u8; stride * h as usize];
                let src = rgb.as_raw();
                for y in 0..h as usize {
                    let src_row = &src[y * w as usize * 3..(y + 1) * w as usize * 3];
                    let dst_row = &mut bgra[y * stride..y * stride + w as usize * 4];
                    for (px, (s, d)) in src_row
                        .chunks_exact(3)
                        .zip(dst_row.chunks_exact_mut(4))
                        .enumerate()
                    {
                        let _ = px;
                        d[0] = s[2]; // B
                        d[1] = s[1]; // G
                        d[2] = s[0]; // R
                        d[3] = 0xFF;
                    }
                }

                // Publish rendered frame
                if let Ok(mut lock) = shared.lock() {
                    *lock = Some(Arc::new(RenderedFrame {
                        width: w,
                        height: h,
                        bgra,
                        stride: stride as i32,
                    }));
                }
            }
        });

        self.processor_handle = Some(handle);
        info!("Pipeline started {}×{}@{}fps", w, h, fps);
        Ok(())
    }

    fn stop_pipeline(&mut self) {
        if let Some(p) = self.pipeline.take() {
            p.stop();
        }
        // Processor thread will exit when pipeline channel drops
        if let Some(h) = self.processor_handle.take() {
            let _ = h.join();
        }
    }

    fn pipeline_info(&self) -> (u32, u32) {
        if let Some(ref p) = self.pipeline {
            (p.width, p.height)
        } else {
            (0, 0)
        }
    }

    fn snapshot_rgb_frame(shared: &SharedFrame) -> Option<RgbImage> {
        let rf = {
            let lock = shared.lock().ok()?;
            lock.as_ref()?.clone()
        };

        let w = rf.width;
        let h = rf.height;
        let stride = rf.stride as usize;
        let mut rgb = vec![0u8; (w * h * 3) as usize];

        for y in 0..h as usize {
            for x in 0..w as usize {
                let src = y * stride + x * 4;
                let dst = (y * w as usize + x) * 3;
                rgb[dst] = rf.bgra[src + 2];
                rgb[dst + 1] = rf.bgra[src + 1];
                rgb[dst + 2] = rf.bgra[src];
            }
        }

        RgbImage::from_raw(w, h, rgb)
    }
}

// ── CamovaWindow ──────────────────────────────────────────────────────────────

pub struct CamovaWindow {
    window: ApplicationWindow,
}

impl CamovaWindow {
    pub fn new(app: &Application, _rt: tokio::runtime::Handle, config: AppConfig) -> Self {
        let state = Rc::new(RefCell::new(State::new(config.clone())));

        // ── Window ──────────────────────────────────────────────────────
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Camova")
            .default_width(1280)
            .default_height(800)
            .build();

        if let Some(settings) = gtk4::Settings::default() {
            settings.set_gtk_application_prefer_dark_theme(true);
        }

        // ── Header bar ──────────────────────────────────────────────────
        let header = HeaderBar::new();
        header.set_show_title_buttons(true);

        // Camera selector (DropDown)
        let (cam_drop, cam_strings) = {
            let s = state.borrow();
            let labels: Vec<String> = if s.devices.is_empty() {
                vec!["No camera".to_string()]
            } else {
                s.devices
                    .iter()
                    .map(|d| format!("{} ({})", d.name, d.path))
                    .collect()
            };
            let strs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let sl = gtk4::StringList::new(&strs);
            let drop = DropDown::new(Some(sl.clone()), gtk4::Expression::NONE);
            drop.set_selected(0);
            (drop, sl)
        };
        let _ = cam_strings; // stored in DropDown model
        header.pack_start(&cam_drop);

        let capture_btn = Button::with_label("📷 Capture");
        header.pack_end(&capture_btn);

        let record_btn = ToggleButton::with_label("⏺ Record");
        header.pack_end(&record_btn);

        let fs_btn = Button::with_label("⛶");
        header.pack_end(&fs_btn);

        window.set_titlebar(Some(&header));

        // ── Root layout ─────────────────────────────────────────────────
        let root_box = GtkBox::new(Orientation::Vertical, 0);
        window.set_child(Some(&root_box));

        let paned = Paned::new(Orientation::Horizontal);
        paned.set_vexpand(true);

        // ── Drawing area ────────────────────────────────────────────────
        let drawing_area = DrawingArea::new();
        drawing_area.set_hexpand(true);
        drawing_area.set_vexpand(true);
        drawing_area.set_content_width(960);
        drawing_area.set_content_height(720);

        let overlay = Overlay::new();
        overlay.set_child(Some(&drawing_area));
        overlay.set_hexpand(true);
        overlay.set_vexpand(true);
        paned.set_start_child(Some(&overlay));

        // ── Side panel ──────────────────────────────────────────────────
        let side_box = GtkBox::new(Orientation::Vertical, 8);
        side_box.set_margin_top(8);
        side_box.set_margin_bottom(8);
        side_box.set_margin_start(8);
        side_box.set_margin_end(8);
        side_box.set_width_request(260);

        // Filter selector (DropDown)
        let filter_label = Label::new(Some("Filter"));
        filter_label.set_halign(gtk4::Align::Start);
        side_box.append(&filter_label);

        let filter_keys: Vec<&str> = Filter::all().iter().map(|f| f.key()).collect();
        let filter_labels: Vec<&str> = Filter::all().iter().map(|f| f.label()).collect();
        let filter_str_list = StringList::new(&filter_labels);
        let filter_drop = DropDown::new(Some(filter_str_list), gtk4::Expression::NONE);
        filter_drop.set_selected(0);
        side_box.append(&filter_drop);

        side_box.append(&Separator::new(Orientation::Horizontal));

        // Resolution selector (DropDown)
        let res_label = Label::new(Some("Resolution"));
        res_label.set_halign(gtk4::Align::Start);
        side_box.append(&res_label);

        let res_drop = {
            let s = state.borrow();
            let labels: Vec<String> = s
                .devices
                .first()
                .map(|d| d.formats.iter().map(|f| f.label()).collect())
                .unwrap_or_default();
            let strs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let sl = StringList::new(&strs);
            let drop = DropDown::new(Some(sl), gtk4::Expression::NONE);
            drop.set_selected(0);
            drop
        };
        side_box.append(&res_drop);

        side_box.append(&Separator::new(Orientation::Horizontal));

        // Toggles
        let mirror_check = CheckButton::with_label("Mirror");
        mirror_check.set_active(config.mirror);
        side_box.append(&mirror_check);

        let grid_check = CheckButton::with_label("Grid (Rule of Thirds)");
        grid_check.set_active(config.show_grid);
        side_box.append(&grid_check);

        let histogram_check = CheckButton::with_label("Histogram");
        histogram_check.set_active(config.show_histogram);
        side_box.append(&histogram_check);

        let watermark_check = CheckButton::with_label("Timestamp Watermark");
        watermark_check.set_active(config.timestamp_watermark);
        side_box.append(&watermark_check);

        let motion_check = CheckButton::with_label("Motion Detection");
        motion_check.set_active(config.motion_detection);
        side_box.append(&motion_check);

        let qr_check = CheckButton::with_label("QR Scanner");
        qr_check.set_active(config.qr_scanner);
        side_box.append(&qr_check);

        side_box.append(&Separator::new(Orientation::Horizontal));

        // Timer capture (DropDown)
        let timer_label = Label::new(Some("Screenshot Timer (s)"));
        timer_label.set_halign(gtk4::Align::Start);
        side_box.append(&timer_label);

        let timer_strs = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
        let timer_list = StringList::new(&timer_strs);
        let timer_drop = DropDown::new(Some(timer_list), gtk4::Expression::NONE);
        timer_drop.set_selected(0);
        side_box.append(&timer_drop);

        side_box.append(&Separator::new(Orientation::Horizontal));

        // Session history
        let history_label = Label::new(Some("Session History"));
        history_label.set_halign(gtk4::Align::Start);
        side_box.append(&history_label);

        let history_scroll = ScrolledWindow::new();
        history_scroll.set_vexpand(true);
        history_scroll.set_min_content_height(100);
        let history_box = GtkBox::new(Orientation::Vertical, 4);
        history_scroll.set_child(Some(&history_box));
        side_box.append(&history_scroll);

        let side_scroll = ScrolledWindow::new();
        side_scroll.set_child(Some(&side_box));
        side_scroll.set_vexpand(true);
        side_scroll.set_width_request(260);
        paned.set_end_child(Some(&side_scroll));

        root_box.append(&paned);

        // ── Status bar ───────────────────────────────────────────────────
        let status_bar = GtkBox::new(Orientation::Horizontal, 12);
        status_bar.set_margin_start(8);
        status_bar.set_margin_end(8);
        status_bar.set_margin_top(4);
        status_bar.set_margin_bottom(4);

        let fps_label = Label::new(Some("FPS: —"));
        let res_status_label = Label::new(Some("Resolution: —"));
        let rec_label = Label::new(Some("● IDLE"));

        status_bar.append(&fps_label);
        status_bar.append(&Separator::new(Orientation::Vertical));
        status_bar.append(&res_status_label);
        status_bar.append(&Separator::new(Orientation::Vertical));
        status_bar.append(&rec_label);

        root_box.append(&Separator::new(Orientation::Horizontal));
        root_box.append(&status_bar);

        // ── Start pipeline on realize ─────────────────────────────────────
        {
            let state_c = state.clone();
            window.connect_realize(move |_| {
                let mut s = state_c.borrow_mut();
                if let Err(e) = s.start_pipeline() {
                    warn!("Could not start pipeline: {e}");
                }
            });
        }

        // ── Camera selector ───────────────────────────────────────────────
        {
            let state_c = state.clone();
            let res_drop_c = res_drop.clone();
            cam_drop.connect_selected_notify(move |drop| {
                let idx = drop.selected() as usize;
                let mut s = state_c.borrow_mut();
                if idx >= s.devices.len() {
                    return;
                }
                s.current_device_idx = idx;
                // Rebuild resolution drop
                let labels: Vec<String> =
                    s.devices[idx].formats.iter().map(|f| f.label()).collect();
                let strs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
                let sl = StringList::new(&strs);
                res_drop_c.set_model(Some(&sl));
                res_drop_c.set_selected(0);
                s.config.last_format_index = 0;
                if let Err(e) = s.start_pipeline() {
                    warn!("Pipeline restart failed: {e}");
                }
            });
        }

        // ── Resolution selector ───────────────────────────────────────────
        {
            let state_c = state.clone();
            res_drop.connect_selected_notify(move |drop| {
                let idx = drop.selected() as usize;
                let mut s = state_c.borrow_mut();
                s.config.last_format_index = idx;
                if let Err(e) = s.start_pipeline() {
                    warn!("Pipeline restart after res change: {e}");
                }
            });
        }

        // ── Filter selector ───────────────────────────────────────────────
        {
            let state_c = state.clone();
            let keys = filter_keys.iter().map(|k| k.to_string()).collect::<Vec<_>>();
            filter_drop.connect_selected_notify(move |drop| {
                let idx = drop.selected() as usize;
                if let Some(key) = keys.get(idx) {
                    let mut s = state_c.borrow_mut();
                    s.active_filter = Filter::from_str(key);
                    s.config.active_filter = key.clone();
                    let processor_config = s.processor_config.clone();
                    let next_filter = s.active_filter.clone();
                    std::mem::drop(s);
                    if let Ok(mut cfg) = processor_config.lock() {
                        cfg.active_filter = next_filter;
                    };
                }
            });
        }

        // ── Toggle signals ────────────────────────────────────────────────
        {
            let state_c = state.clone();
            mirror_check.connect_toggled(move |btn| {
                let active = btn.is_active();
                let mut s = state_c.borrow_mut();
                s.mirror = active;
                let processor_config = s.processor_config.clone();
                std::mem::drop(s);
                if let Ok(mut cfg) = processor_config.lock() {
                    cfg.mirror = active;
                };
            });
        }
        {
            let state_c = state.clone();
            grid_check.connect_toggled(move |btn| {
                let active = btn.is_active();
                let mut s = state_c.borrow_mut();
                s.show_grid = active;
                let processor_config = s.processor_config.clone();
                std::mem::drop(s);
                if let Ok(mut cfg) = processor_config.lock() {
                    cfg.show_grid = active;
                };
            });
        }
        {
            let state_c = state.clone();
            histogram_check.connect_toggled(move |btn| {
                state_c.borrow_mut().show_histogram = btn.is_active();
            });
        }
        {
            let state_c = state.clone();
            watermark_check.connect_toggled(move |btn| {
                let active = btn.is_active();
                let mut s = state_c.borrow_mut();
                s.config.timestamp_watermark = active;
                let processor_config = s.processor_config.clone();
                std::mem::drop(s);
                if let Ok(mut cfg) = processor_config.lock() {
                    cfg.timestamp_watermark = active;
                };
            });
        }
        {
            let state_c = state.clone();
            motion_check.connect_toggled(move |btn| {
                let active = btn.is_active();
                let mut s = state_c.borrow_mut();
                s.motion_detection = active;
                let processor_config = s.processor_config.clone();
                std::mem::drop(s);
                if let Ok(mut cfg) = processor_config.lock() {
                    cfg.motion_detection = active;
                };
            });
        }
        {
            let state_c = state.clone();
            qr_check.connect_toggled(move |btn| {
                let active = btn.is_active();
                let mut s = state_c.borrow_mut();
                s.qr_mode = active;
                let processor_config = s.processor_config.clone();
                std::mem::drop(s);
                if let Ok(mut cfg) = processor_config.lock() {
                    cfg.qr_mode = active;
                };
            });
        }

        // ── Capture button ────────────────────────────────────────────────
        {
            let state_c = state.clone();
            let history_box_c = history_box.clone();
            let timer_drop_c = timer_drop.clone();
            capture_btn.connect_clicked(move |_| {
                let delay_secs = timer_drop_c.selected();
                let mut s = state_c.borrow_mut();
                if delay_secs == 0 {
                    let frame_now = State::snapshot_rgb_frame(&s.shared_frame)
                        .or_else(|| s.last_frame.clone());
                    if let Some(frame) = frame_now {
                        if let Some(ref rec) = s.image_recorder {
                            match rec.save_png(&frame) {
                                Ok(path) => {
                                    s.session_history.push(path.clone());
                                    let name = path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("captured");
                                    let lbl = Label::new(Some(name));
                                    lbl.set_halign(gtk4::Align::Start);
                                    history_box_c.append(&lbl);
                                }
                                Err(e) => warn!("Capture error: {e}"),
                            }
                        }
                    }
                } else {
                    s.screenshot_timer = Some((
                        Instant::now(),
                        Duration::from_secs(delay_secs as u64),
                    ));
                    info!("Screenshot scheduled in {delay_secs}s");
                }
            });
        }

        // ── Record toggle ─────────────────────────────────────────────────
        {
            let state_c = state.clone();
            let rec_label_c = rec_label.clone();
            record_btn.connect_toggled(move |btn| {
                let mut s = state_c.borrow_mut();
                if btn.is_active() {
                    if let Some(ref pipeline) = s.pipeline {
                        let (w, h) = (pipeline.width, pipeline.height);
                        match VideoRecorder::new(&s.config.output_dir, w, h, 30) {
                            Ok(rec) => {
                                rec.start().ok();
                                s.video_recorder = Some(rec);
                                rec_label_c.set_label("🔴 REC");
                                info!("Recording started");
                            }
                            Err(e) => {
                                warn!("Could not start recorder: {e}");
                                btn.set_active(false);
                            }
                        }
                    }
                } else {
                    if let Some(rec) = s.video_recorder.take() {
                        match rec.stop() {
                            Ok(path) => s.session_history.push(path),
                            Err(e) => warn!("Stop recording error: {e}"),
                        }
                    }
                    rec_label_c.set_label("● IDLE");
                }
            });
        }

        // ── Fullscreen ────────────────────────────────────────────────────
        {
            let window_c = window.clone();
            fs_btn.connect_clicked(move |_| {
                if window_c.is_fullscreen() {
                    window_c.unfullscreen();
                } else {
                    window_c.fullscreen();
                }
            });
        }

        // ── Refresh timer ─────────────────────────────────────────────────
        {
            let state_c = state.clone();
            let drawing_area_c = drawing_area.clone();
            let fps_label_c = fps_label.clone();
            let res_status_label_c = res_status_label.clone();
            let mut fps_count: u32 = 0;
            let mut fps_timer = Instant::now();

            timeout_add_local(Duration::from_millis(16), move || {
                // Consume rendered frame from processor thread
                {
                    let mut s = state_c.borrow_mut();

                    let needs_rgb = s.video_recorder.is_some() || s.screenshot_timer.is_some();
                    if needs_rgb {
                        s.last_frame = State::snapshot_rgb_frame(&s.shared_frame);
                    }

                    // Screenshot timer
                    if let Some((start, delay)) = s.screenshot_timer {
                        if start.elapsed() >= delay {
                            s.screenshot_timer = None;
                            if let Some(frame) = s.last_frame.clone() {
                                if let Some(ref rec) = s.image_recorder {
                                    match rec.save_png(&frame) {
                                        Ok(p) => s.session_history.push(p),
                                        Err(e) => warn!("Timer capture: {e}"),
                                    }
                                }
                            }
                        }
                    }

                    // Push frame to active video recorder
                    if let Some(ref last) = s.last_frame.clone() {
                        if let Some(ref rec) = s.video_recorder {
                            let ts_ns = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_nanos() as u64;
                            rec.push_frame(last, ts_ns).ok();
                        }
                    }
                }

                drawing_area_c.queue_draw();

                // FPS from frame deliveries
                fps_count += 1;
                let elapsed = fps_timer.elapsed().as_secs_f64();
                if elapsed >= 1.0 {
                    let fps = fps_count as f64 / elapsed;
                    fps_count = 0;
                    fps_timer = Instant::now();
                    let s = state_c.borrow();
                    let (w, h) = s.pipeline_info();
                    if w > 0 {
                        fps_label_c.set_label(&format!("FPS: {:.1}", fps));
                        res_status_label_c.set_label(&format!("{}×{}", w, h));
                    }
                }

                glib::ControlFlow::Continue
            });
        }

        // ── Draw using pre-built BGRA surface ─────────────────────────────
        // Override draw_func to use shared RenderedFrame directly
        {
            let state_c2 = state.clone();
            drawing_area.set_draw_func(move |_area, cr, area_w, area_h| {
                let s = state_c2.borrow();
                let show_hist = s.show_histogram;

                // Try to paint from pre-built BGRA
                let painted = if let Ok(lock) = s.shared_frame.try_lock() {
                    if let Some(rf) = lock.as_ref() {
                        Self::paint_bgra(
                            cr, rf.width, rf.height, &rf.bgra, rf.stride,
                            area_w, area_h, show_hist, s.last_frame.as_ref(),
                        );
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };

                if !painted {
                    cr.set_source_rgb(0.1, 0.1, 0.1);
                    cr.rectangle(0.0, 0.0, area_w as f64, area_h as f64);
                    cr.fill().ok();
                    cr.set_source_rgb(0.5, 0.5, 0.5);
                    cr.move_to(area_w as f64 / 2.0 - 80.0, area_h as f64 / 2.0);
                    cr.show_text("No camera signal").ok();
                }
            });
        }

        // ── Hotkeys ───────────────────────────────────────────────────────
        {
            let capture_btn_c = capture_btn.clone();
            let record_btn_c = record_btn.clone();
            let window_c = window.clone();

            let key_controller = gtk4::EventControllerKey::new();
            key_controller.connect_key_pressed(move |_ctrl, key, _code, _mods| {
                match key {
                    gdk4::Key::space | gdk4::Key::c => {
                        capture_btn_c.emit_clicked();
                        glib::Propagation::Stop
                    }
                    gdk4::Key::r => {
                        record_btn_c.set_active(!record_btn_c.is_active());
                        glib::Propagation::Stop
                    }
                    gdk4::Key::f | gdk4::Key::F11 => {
                        if window_c.is_fullscreen() {
                            window_c.unfullscreen();
                        } else {
                            window_c.fullscreen();
                        }
                        glib::Propagation::Stop
                    }
                    gdk4::Key::Escape => {
                        window_c.unfullscreen();
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            });
            window.add_controller(key_controller);
        }

        // ── Shutdown ──────────────────────────────────────────────────────
        {
            let state_c = state.clone();
            window.connect_close_request(move |_| {
                let mut s = state_c.borrow_mut();
                s.stop_pipeline();
                if let Some(rec) = s.video_recorder.take() {
                    rec.stop().ok();
                }
                s.config.save().ok();
                glib::Propagation::Proceed
            });
        }

        CamovaWindow { window }
    }

    pub fn present(&self) {
        self.window.present();
    }

    // ── Render helpers ────────────────────────────────────────────────────

    /// Paint a pre-built BGRA buffer (from processor thread) to the Cairo context.
    fn paint_bgra(
        cr: &Context,
        fw: u32,
        fh: u32,
        bgra: &[u8],
        stride: i32,
        area_w: i32,
        area_h: i32,
        show_histogram: bool,
        last_frame: Option<&RgbImage>,
    ) {
        let scale_x = area_w as f64 / fw as f64;
        let scale_y = area_h as f64 / fh as f64;
        let scale = scale_x.min(scale_y);
        let dest_w = fw as f64 * scale;
        let dest_h = fh as f64 * scale;
        let off_x = (area_w as f64 - dest_w) / 2.0;
        let off_y = (area_h as f64 - dest_h) / 2.0;

        cr.set_source_rgb(0.0, 0.0, 0.0);
        cr.rectangle(0.0, 0.0, area_w as f64, area_h as f64);
        cr.fill().ok();

        // Cairo create_for_data requires owned Vec, clone only the slice
        let owned: Vec<u8> = bgra.to_vec();
        if let Ok(surface) = cairo::ImageSurface::create_for_data(
            owned,
            cairo::Format::Rgb24,
            fw as i32,
            fh as i32,
            stride,
        ) {
            cr.save().ok();
            cr.translate(off_x, off_y);
            cr.scale(scale, scale);
            cr.set_source_surface(&surface, 0.0, 0.0).ok();
            cr.rectangle(0.0, 0.0, fw as f64, fh as f64);
            cr.fill().ok();
            cr.restore().ok();
        }

        if show_histogram {
            if let Some(frame) = last_frame {
                histogram::draw(cr, frame, off_x + 8.0, off_y + dest_h - 90.0, 260.0, 80.0);
            }
        }
    }

    /// Fallback: paint an RgbImage directly (used when processor frame not ready).
    #[allow(dead_code)]
    fn paint_frame(
        cr: &Context,
        frame: &RgbImage,
        area_w: i32,
        area_h: i32,
        show_histogram: bool,
    ) {
        let (fw, fh) = frame.dimensions();
        if fw == 0 || fh == 0 {
            return;
        }
        let scale_x = area_w as f64 / fw as f64;
        let scale_y = area_h as f64 / fh as f64;
        let scale = scale_x.min(scale_y);
        let dest_w = fw as f64 * scale;
        let dest_h = fh as f64 * scale;
        let off_x = (area_w as f64 - dest_w) / 2.0;
        let off_y = (area_h as f64 - dest_h) / 2.0;

        cr.set_source_rgb(0.0, 0.0, 0.0);
        cr.rectangle(0.0, 0.0, area_w as f64, area_h as f64);
        cr.fill().ok();

        let raw = frame.as_raw();
        let stride = cairo::Format::Rgb24
            .stride_for_width(fw)
            .unwrap_or(0) as usize;
        let mut bgra = vec![0u8; stride * fh as usize];
        for (px_idx, src) in raw.chunks_exact(3).enumerate() {
            let y = px_idx / fw as usize;
            let x = px_idx % fw as usize;
            let dst = y * stride + x * 4;
            bgra[dst] = src[2];
            bgra[dst + 1] = src[1];
            bgra[dst + 2] = src[0];
            bgra[dst + 3] = 0xFF;
        }
        if let Ok(surface) = cairo::ImageSurface::create_for_data(
            bgra,
            cairo::Format::Rgb24,
            fw as i32,
            fh as i32,
            stride as i32,
        ) {
            cr.save().ok();
            cr.translate(off_x, off_y);
            cr.scale(scale, scale);
            cr.set_source_surface(&surface, 0.0, 0.0).ok();
            cr.rectangle(0.0, 0.0, fw as f64, fh as f64);
            cr.fill().ok();
            cr.restore().ok();
        }
        if show_histogram {
            histogram::draw(cr, frame, off_x + 8.0, off_y + dest_h - 90.0, 260.0, 80.0);
        }
    }
}
