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

fn run_capture_thread(
    feed: CameraFeed,
    stop_flag: Arc<AtomicBool>,
    ready_tx: mpsc::SyncSender<Result<(), CameraError>>,
) {
    let cameras = match nokhwa::query(ApiBackend::Auto) {
        Ok(list) => list,
        Err(err) => {
            let _ = ready_tx.send(Err(classify_nokhwa_error(&err)));
            return;
        }
    };

    let Some(first_camera) = cameras.into_iter().next() else {
        let _ = ready_tx.send(Err(CameraError::NotFound));
        return;
    };

    // Keep Camera creation, streaming, and drop on the same thread for Windows Media Foundation COM safety.
    let mut camera = match open_camera_with_fallback(first_camera.index().clone()) {
        Ok(cam) => cam,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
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

fn open_camera_with_fallback(index: CameraIndex) -> Result<Camera, CameraError> {
    let preferred = CameraFormat::new(
        Resolution::new(PREFERRED_WIDTH, PREFERRED_HEIGHT),
        FrameFormat::MJPEG,
        PREFERRED_FPS,
    );

    let candidates = [
        RequestedFormatType::Exact(preferred),
        RequestedFormatType::Closest(preferred),
        RequestedFormatType::AbsoluteHighestFrameRate,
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
}
