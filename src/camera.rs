use std::cmp::Ordering as CmpOrdering;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    Resolution,
};
use nokhwa::{Camera, NokhwaError};

const PREFERRED_WIDTH: u32 = 640;
const PREFERRED_HEIGHT: u32 = 480;
const PREFERRED_FPS: u32 = 30;
const MAX_CONSECUTIVE_ERRORS: u32 = 5;
const ERROR_RETRY_DELAY: Duration = Duration::from_millis(10);

/// Decoded RGB24 camera frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// User-facing camera initialization errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraError {
    NotFound,
    PermissionDenied,
    OpenFailed(String),
}

impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "No camera found. Connect a webcam and try again."),
            Self::PermissionDenied => write!(
                f,
                "Camera permission denied. Grant camera access to your terminal in system privacy settings (on macOS: System Settings > Privacy & Security > Camera) and try again."
            ),
            Self::OpenFailed(msg) => write!(f, "Failed to open camera: {msg}"),
        }
    }
}

impl std::error::Error for CameraError {}

/// Shared handle exposing only the newest captured frame and disconnect status.
#[derive(Clone, Default)]
pub struct CameraFeed {
    latest_frame: Arc<Mutex<Option<RawFrame>>>,
    disconnected: Arc<AtomicBool>,
}

impl CameraFeed {
    /// Takes the most recent frame, dropping any older unread frames.
    pub fn take_latest(&self) -> Option<RawFrame> {
        let mut slot = self
            .latest_frame
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        slot.take()
    }

    /// Returns whether the camera stream disconnected during capture.
    pub fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::SeqCst)
    }

    fn store_latest(&self, frame: RawFrame) {
        let mut slot = self
            .latest_frame
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Some(frame);
    }

    fn set_disconnected(&self) {
        self.disconnected.store(true, Ordering::SeqCst);
    }

    #[cfg(test)]
    pub fn push_frame(&self, frame: RawFrame) {
        self.store_latest(frame);
    }

    #[cfg(test)]
    pub fn mark_disconnected(&self) {
        self.set_disconnected();
    }
}

/// Owns the background camera capture thread and stops it cleanly on drop.
pub struct CameraHandle {
    feed: CameraFeed,
    stop_flag: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CameraHandle {
    /// Starts the native webcam capture thread and waits until the stream is ready.
    pub fn start() -> Result<Self, CameraError> {
        ensure_macos_permission()?;

        let feed = CameraFeed::default();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), CameraError>>(1);

        let thread_feed = feed.clone();
        let thread_stop = Arc::clone(&stop_flag);

        let thread = thread::Builder::new()
            .name("azcii-camera".to_string())
            .spawn(move || {
                run_capture_thread(thread_feed, thread_stop, ready_tx);
            })
            .map_err(|err| CameraError::OpenFailed(err.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                feed,
                stop_flag,
                thread: Some(thread),
            }),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(_) => {
                let _ = thread.join();
                Err(CameraError::OpenFailed(
                    "Camera initialization thread exited unexpectedly.".to_string(),
                ))
            }
        }
    }

    /// Returns a cloneable feed handle for polling the latest frame.
    pub fn feed(&self) -> CameraFeed {
        self.feed.clone()
    }
}

impl Drop for CameraHandle {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(target_os = "macos")]
fn ensure_macos_permission() -> Result<(), CameraError> {
    if nokhwa::nokhwa_check() {
        return Ok(());
    }
    let (tx, rx) = mpsc::sync_channel::<bool>(1);
    nokhwa::nokhwa_initialize(move |granted| {
        let _ = tx.send(granted);
    });
    match rx.recv() {
        Ok(true) => Ok(()),
        _ => Err(CameraError::PermissionDenied),
    }
}

#[cfg(not(target_os = "macos"))]
fn ensure_macos_permission() -> Result<(), CameraError> {
    Ok(())
}

/// Pixel format classification for direct V4L2 capture fallback.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum V4lPixelFormat {
    Nokhwa(FrameFormat),
    I420,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_v4l_fourcc(code: &str) -> Option<V4lPixelFormat> {
    match code {
        "YUYV" => Some(V4lPixelFormat::Nokhwa(FrameFormat::YUYV)),
        "MJPG" => Some(V4lPixelFormat::Nokhwa(FrameFormat::MJPEG)),
        "NV12" => Some(V4lPixelFormat::Nokhwa(FrameFormat::NV12)),
        "RGB3" => Some(V4lPixelFormat::Nokhwa(FrameFormat::RAWRGB)),
        "BGR3" => Some(V4lPixelFormat::Nokhwa(FrameFormat::RAWBGR)),
        "GRAY" => Some(V4lPixelFormat::Nokhwa(FrameFormat::GRAY)),
        "YU12" | "I420" => Some(V4lPixelFormat::I420),
        _ => None,
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn decode_i420_to_rgb(width: u32, height: u32, data: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    let y_len = w.checked_mul(h)?;
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);
    let uv_len = uv_w.checked_mul(uv_h)?;
    let required = y_len.checked_add(uv_len.checked_mul(2)?)?;
    if data.len() < required {
        return None;
    }

    let u_offset = y_len;
    let v_offset = y_len + uv_len;
    let mut rgb = Vec::with_capacity(y_len.checked_mul(3)?);

    for row in 0..h {
        let y_row = row * w;
        let uv_row = (row / 2) * uv_w;
        for col in 0..w {
            let y = data[y_row + col] as f32;
            let uv_idx = uv_row + (col / 2);
            let u = data[u_offset + uv_idx] as f32 - 128.0;
            let v = data[v_offset + uv_idx] as f32 - 128.0;

            let r = (y + 1.402 * v).round().clamp(0.0, 255.0) as u8;
            let g = (y - 0.344_136 * u - 0.714_136 * v)
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = (y + 1.772 * u).round().clamp(0.0, 255.0) as u8;
            rgb.push(r);
            rgb.push(g);
            rgb.push(b);
        }
    }

    Some(rgb)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn decode_v4l_frame(fmt: V4lPixelFormat, width: u32, height: u32, data: &[u8]) -> Option<RawFrame> {
    match fmt {
        V4lPixelFormat::I420 => {
            let rgb = decode_i420_to_rgb(width, height, data)?;
            Some(RawFrame { width, height, rgb })
        }
        V4lPixelFormat::Nokhwa(frame_format) => {
            let buffer = nokhwa::Buffer::new(Resolution::new(width, height), data, frame_format);
            let img = buffer.decode_image::<RgbFormat>().ok()?;
            let (w, h) = img.dimensions();
            Some(RawFrame {
                width: w,
                height: h,
                rgb: img.into_raw(),
            })
        }
    }
}

fn parse_camera_override(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let numeric = trimmed.strip_prefix("/dev/video").unwrap_or(trimmed);
    numeric.parse::<u32>().ok()
}

fn sort_camera_indices(indices: &mut [CameraIndex]) {
    indices.sort_by(|a, b| match (a, b) {
        (CameraIndex::Index(x), CameraIndex::Index(y)) => x.cmp(y),
        (CameraIndex::Index(_), CameraIndex::String(_)) => CmpOrdering::Less,
        (CameraIndex::String(_), CameraIndex::Index(_)) => CmpOrdering::Greater,
        (CameraIndex::String(x), CameraIndex::String(y)) => x.cmp(y),
    });
}

fn run_capture_thread(
    feed: CameraFeed,
    stop_flag: Arc<AtomicBool>,
    ready_tx: mpsc::SyncSender<Result<(), CameraError>>,
) {
    let override_idx = std::env::var("AZCII_CAMERA")
        .ok()
        .as_deref()
        .and_then(parse_camera_override);

    let candidate_indices = if let Some(idx) = override_idx {
        vec![CameraIndex::Index(idx)]
    } else {
        let cameras = match nokhwa::query(ApiBackend::Auto) {
            Ok(list) => list,
            Err(err) => {
                let _ = ready_tx.send(Err(classify_nokhwa_error(&err)));
                return;
            }
        };

        let mut indices: Vec<CameraIndex> =
            cameras.into_iter().map(|cam| cam.index().clone()).collect();
        sort_camera_indices(&mut indices);
        indices
    };

    if candidate_indices.is_empty() {
        let _ = ready_tx.send(Err(CameraError::NotFound));
        return;
    }

    // Keep Camera creation, streaming, and drop on the same thread for Windows Media Foundation COM safety.
    let mut opened_camera: Option<Camera> = None;
    let mut last_err: Option<CameraError> = None;

    for idx in &candidate_indices {
        match open_camera_with_fallback(idx.clone()) {
            Ok(cam) => {
                opened_camera = Some(cam);
                break;
            }
            Err(CameraError::PermissionDenied) => {
                let _ = ready_tx.send(Err(CameraError::PermissionDenied));
                return;
            }
            Err(err) => {
                last_err = Some(err);
            }
        }
    }

    let Some(mut camera) = opened_camera else {
        #[cfg(target_os = "linux")]
        {
            if let Err(err) =
                run_linux_v4l_fallback(&candidate_indices, &feed, &stop_flag, &ready_tx, last_err)
            {
                let _ = ready_tx.send(Err(err));
            }
            return;
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = ready_tx.send(Err(last_err.unwrap_or_else(|| {
                CameraError::OpenFailed("No compatible camera format found.".into())
            })));
            return;
        }
    };

    if ready_tx.send(Ok(())).is_err() {
        let _ = camera.stop_stream();
        return;
    }

    let mut consecutive_errors: u32 = 0;

    while !stop_flag.load(Ordering::Relaxed) {
        match camera.frame() {
            Ok(buffer) => match buffer.decode_image::<RgbFormat>() {
                Ok(img) => {
                    consecutive_errors = 0;
                    let (width, height) = img.dimensions();
                    let rgb = img.into_raw();
                    feed.store_latest(RawFrame { width, height, rgb });
                }
                Err(_) => {
                    consecutive_errors += 1;
                    if consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
                        feed.set_disconnected();
                        break;
                    }
                    thread::sleep(ERROR_RETRY_DELAY);
                }
            },
            Err(_) => {
                consecutive_errors += 1;
                if consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
                    feed.set_disconnected();
                    break;
                }
                thread::sleep(ERROR_RETRY_DELAY);
            }
        }
    }

    let _ = camera.stop_stream();
}

#[cfg(target_os = "linux")]
fn select_v4l_format(dev: &v4l::Device) -> Result<(v4l::Format, V4lPixelFormat), CameraError> {
    use v4l::{Format, video::Capture};

    if let Ok(fmt) = dev.format()
        && let Ok(code) = fmt.fourcc.str()
        && let Some(pixel_fmt) = parse_v4l_fourcc(code)
    {
        return Ok((fmt, pixel_fmt));
    }

    let descriptors = dev
        .enum_formats()
        .map_err(|err| classify_error_message(&err.to_string()))?;

    for desc in descriptors {
        let Ok(code) = desc.fourcc.str() else {
            continue;
        };
        if parse_v4l_fourcc(code).is_none() {
            continue;
        }
        let requested = Format::new(PREFERRED_WIDTH, PREFERRED_HEIGHT, desc.fourcc);
        if let Ok(actual) = dev.set_format(&requested)
            && let Ok(actual_code) = actual.fourcc.str()
            && let Some(pixel_fmt) = parse_v4l_fourcc(actual_code)
        {
            return Ok((actual, pixel_fmt));
        }
    }

    Err(CameraError::OpenFailed(
        "No compatible V4L2 pixel format found.".to_string(),
    ))
}

#[cfg(target_os = "linux")]
fn run_linux_v4l_fallback(
    candidate_indices: &[CameraIndex],
    feed: &CameraFeed,
    stop_flag: &Arc<AtomicBool>,
    ready_tx: &mpsc::SyncSender<Result<(), CameraError>>,
    initial_err: Option<CameraError>,
) -> Result<(), CameraError> {
    use v4l::{Device, buffer::Type, io::traits::CaptureStream, prelude::MmapStream};

    let mut last_err = initial_err;

    for index in candidate_indices {
        let CameraIndex::Index(idx) = index else {
            continue;
        };

        let dev = match Device::new(*idx as usize) {
            Ok(d) => d,
            Err(err) => {
                let classified = classify_error_message(&err.to_string());
                if classified == CameraError::PermissionDenied {
                    return Err(classified);
                }
                last_err = Some(classified);
                continue;
            }
        };

        // Avoid dev.params() and enum_frameintervals() because nokhwa rejects non-unit frame interval numerators.
        let (fmt, pixel_fmt) = match select_v4l_format(&dev) {
            Ok(pair) => pair,
            Err(err) => {
                if err == CameraError::PermissionDenied {
                    return Err(err);
                }
                last_err = Some(err);
                continue;
            }
        };

        let mut stream = match MmapStream::new(&dev, Type::VideoCapture) {
            Ok(s) => s,
            Err(err) => {
                let classified = classify_error_message(&err.to_string());
                if classified == CameraError::PermissionDenied {
                    return Err(classified);
                }
                last_err = Some(classified);
                continue;
            }
        };

        if ready_tx.send(Ok(())).is_err() {
            return Ok(());
        }

        let mut consecutive_errors: u32 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            match stream.next() {
                Ok((data, _meta)) => {
                    if let Some(frame) = decode_v4l_frame(pixel_fmt, fmt.width, fmt.height, data) {
                        consecutive_errors = 0;
                        feed.store_latest(frame);
                    } else {
                        consecutive_errors += 1;
                        if consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
                            feed.set_disconnected();
                            break;
                        }
                        thread::sleep(ERROR_RETRY_DELAY);
                    }
                }
                Err(_) => {
                    consecutive_errors += 1;
                    if consecutive_errors >= MAX_CONSECUTIVE_ERRORS {
                        feed.set_disconnected();
                        break;
                    }
                    thread::sleep(ERROR_RETRY_DELAY);
                }
            }
        }

        return Ok(());
    }

    Err(last_err.unwrap_or_else(|| {
        CameraError::OpenFailed("No compatible V4L2 camera format found.".to_string())
    }))
}

fn open_camera_with_fallback(index: CameraIndex) -> Result<Camera, CameraError> {
    let preferred_mjpeg = CameraFormat::new(
        Resolution::new(PREFERRED_WIDTH, PREFERRED_HEIGHT),
        FrameFormat::MJPEG,
        PREFERRED_FPS,
    );
    let preferred_yuyv = CameraFormat::new(
        Resolution::new(PREFERRED_WIDTH, PREFERRED_HEIGHT),
        FrameFormat::YUYV,
        PREFERRED_FPS,
    );

    let candidates = [
        RequestedFormatType::Exact(preferred_mjpeg),
        RequestedFormatType::Closest(preferred_mjpeg),
        RequestedFormatType::Closest(preferred_yuyv),
        RequestedFormatType::AbsoluteHighestFrameRate,
        RequestedFormatType::AbsoluteHighestResolution,
        RequestedFormatType::None,
    ];

    let mut last_err: Option<CameraError> = None;

    for fmt_type in candidates {
        let requested = RequestedFormat::new::<RgbFormat>(fmt_type);
        match Camera::new(index.clone(), requested) {
            Ok(mut camera) => match camera.open_stream() {
                Ok(()) => return Ok(camera),
                Err(err) => {
                    let classified = classify_nokhwa_error(&err);
                    if classified == CameraError::PermissionDenied {
                        return Err(classified);
                    }
                    last_err = Some(classified);
                }
            },
            Err(err) => {
                let classified = classify_nokhwa_error(&err);
                if classified == CameraError::PermissionDenied {
                    return Err(classified);
                }
                last_err = Some(classified);
            }
        }
    }

    Err(last_err
        .unwrap_or_else(|| CameraError::OpenFailed("No compatible camera format found.".into())))
}

fn classify_nokhwa_error(err: &NokhwaError) -> CameraError {
    classify_error_message(&err.to_string())
}

/// Classifies backend error text into user-facing camera error categories.
pub fn classify_error_message(msg: &str) -> CameraError {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("permission")
        || lower.contains("denied")
        || lower.contains("not authorized")
        || lower.contains("0x80070005")
    {
        return CameraError::PermissionDenied;
    }
    if lower.contains("no camera") || lower.contains("not found") || lower.contains("no device") {
        return CameraError::NotFound;
    }
    CameraError::OpenFailed(msg.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_frame_slot_drops_older_frames() {
        let feed = CameraFeed::default();
        assert_eq!(feed.take_latest(), None);

        feed.push_frame(RawFrame {
            width: 2,
            height: 1,
            rgb: vec![1, 2, 3, 4, 5, 6],
        });
        feed.push_frame(RawFrame {
            width: 2,
            height: 1,
            rgb: vec![10, 20, 30, 40, 50, 60],
        });

        let latest = feed.take_latest().expect("newest frame should be present");
        assert_eq!(latest.rgb, vec![10, 20, 30, 40, 50, 60]);
        assert_eq!(feed.take_latest(), None);
    }

    #[test]
    fn error_classification_handles_permission_not_found_and_other() {
        assert_eq!(
            classify_error_message("Access denied (0x80070005)"),
            CameraError::PermissionDenied
        );
        assert_eq!(
            classify_error_message("Camera permission not authorized by OS"),
            CameraError::PermissionDenied
        );
        assert_eq!(
            classify_error_message("No device available on backend"),
            CameraError::NotFound
        );
        assert_eq!(
            classify_error_message("Camera not found at index 0"),
            CameraError::NotFound
        );
        assert_eq!(
            classify_error_message("Device is busy"),
            CameraError::OpenFailed("Device is busy".to_string())
        );
    }

    #[test]
    fn parse_camera_override_accepts_numeric_and_video_paths() {
        assert_eq!(parse_camera_override("0"), Some(0));
        assert_eq!(parse_camera_override(" 2 "), Some(2));
        assert_eq!(parse_camera_override("/dev/video3"), Some(3));
        assert_eq!(parse_camera_override(""), None);
        assert_eq!(parse_camera_override("abc"), None);
        assert_eq!(parse_camera_override("/dev/video"), None);
    }

    #[test]
    fn sort_camera_indices_orders_numeric_before_string() {
        let mut indices = vec![
            CameraIndex::Index(2),
            CameraIndex::String("a".to_string()),
            CameraIndex::Index(0),
            CameraIndex::Index(1),
        ];
        sort_camera_indices(&mut indices);
        assert_eq!(
            indices,
            vec![
                CameraIndex::Index(0),
                CameraIndex::Index(1),
                CameraIndex::Index(2),
                CameraIndex::String("a".to_string()),
            ]
        );
    }

    #[test]
    fn parse_v4l_fourcc_recognizes_supported_formats() {
        assert_eq!(
            parse_v4l_fourcc("YUYV"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::YUYV))
        );
        assert_eq!(
            parse_v4l_fourcc("MJPG"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::MJPEG))
        );
        assert_eq!(parse_v4l_fourcc("YU12"), Some(V4lPixelFormat::I420));
        assert_eq!(parse_v4l_fourcc("I420"), Some(V4lPixelFormat::I420));
        assert_eq!(
            parse_v4l_fourcc("NV12"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::NV12))
        );
        assert_eq!(
            parse_v4l_fourcc("RGB3"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::RAWRGB))
        );
        assert_eq!(
            parse_v4l_fourcc("BGR3"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::RAWBGR))
        );
        assert_eq!(
            parse_v4l_fourcc("GRAY"),
            Some(V4lPixelFormat::Nokhwa(FrameFormat::GRAY))
        );
        assert_eq!(parse_v4l_fourcc("H264"), None);
    }

    #[test]
    fn decode_i420_to_rgb_decodes_neutral_and_rejects_short_buffer() {
        let data = vec![128u8; 4 + 1 + 1];
        let rgb = decode_i420_to_rgb(2, 2, &data).expect("valid 2x2 I420 frame should decode");
        assert_eq!(rgb.len(), 12);
        for pixel in rgb.as_chunks::<3>().0 {
            assert!((i16::from(pixel[0]) - 128).abs() <= 1);
            assert!((i16::from(pixel[1]) - 128).abs() <= 1);
            assert!((i16::from(pixel[2]) - 128).abs() <= 1);
        }

        assert_eq!(decode_i420_to_rgb(2, 2, &[128; 5]), None);
        assert_eq!(decode_i420_to_rgb(0, 2, &data), None);
    }
}
