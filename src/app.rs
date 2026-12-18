use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{Terminal, backend::Backend};
use tempfile::NamedTempFile;

use crate::ascii::{AsciiGrid, AsciiRenderer, RenderColorMode};
use crate::camera::{CameraFeed, RawFrame};
use crate::cast::{self, CastPlayer, CastRecorder, format_grid_ansi, format_grid_plain};
use crate::storage::{
    self, BrowserEntry, EntryKind, PhotoFormatSelection, SaveProgress, VideoFormatSelection,
};

pub const MIN_TERMINAL_WIDTH: u16 = 40;
pub const MIN_TERMINAL_HEIGHT: u16 = 15;
pub const MENU_BAR_HEIGHT: u16 = 1;

const FRAME_DURATION: Duration = Duration::from_millis(33);
const STATUS_MESSAGE_DURATION: Duration = Duration::from_secs(3);

/// Returns whether the given terminal dimensions fall below the minimum supported size.
pub fn is_size_too_small(width: u16, height: u16) -> bool {
    width < MIN_TERMINAL_WIDTH || height < MIN_TERMINAL_HEIGHT
}

/// Terminal color capability detected from environment variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSupport {
    TrueColor,
    Ansi256,
    None,
}

impl ColorSupport {
    /// Detects color support from the current process environment.
    pub fn detect() -> Self {
        let no_color = std::env::var("NO_COLOR").ok();
        let colorterm = std::env::var("COLORTERM").ok();
        let term = std::env::var("TERM").ok();
        Self::from_env_vars(no_color.as_deref(), colorterm.as_deref(), term.as_deref())
    }

    /// Determines color support from explicit environment variable values.
    pub fn from_env_vars(
        no_color: Option<&str>,
        colorterm: Option<&str>,
        term: Option<&str>,
    ) -> Self {
        if no_color.is_some_and(|v| !v.is_empty()) {
            return Self::None;
        }
        if term.is_some_and(|v| v.eq_ignore_ascii_case("dumb")) {
            return Self::None;
        }
        if colorterm
            .is_some_and(|v| v.eq_ignore_ascii_case("truecolor") || v.eq_ignore_ascii_case("24bit"))
        {
            return Self::TrueColor;
        }
        Self::Ansi256
    }
}

/// Active screen in the application state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    CameraIdle,
    CameraCountdown,
    CameraRecording,
    ConfirmSave,
    FolderSelector,
    FileName,
    Saving,
    OpenSelector,
    Viewer,
}

/// Self-timer delay before capturing a photo or starting a video recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimerSetting {
    #[default]
    Off,
    Secs3,
    Secs5,
    Secs10,
}

impl TimerSetting {
    /// Returns the delay duration in seconds.
    pub fn seconds(self) -> u64 {
        match self {
            Self::Off => 0,
            Self::Secs3 => 3,
            Self::Secs5 => 5,
            Self::Secs10 => 10,
        }
    }

    /// Cycles through `0s -> 3s -> 5s -> 10s -> 0s`.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Secs3,
            Self::Secs3 => Self::Secs5,
            Self::Secs5 => Self::Secs10,
            Self::Secs10 => Self::Off,
        }
    }

    /// Returns the menu label for the current timer value.
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Timer: 0s",
            Self::Secs3 => "Timer: 3s",
            Self::Secs5 => "Timer: 5s",
            Self::Secs10 => "Timer: 10s",
        }
    }
}

/// Active self-timer countdown before a photo or video starts.
#[derive(Debug, Clone, Copy)]
pub struct CountdownState {
    pub target: CaptureKind,
    pub ends_at: Instant,
}

impl CountdownState {
    /// Returns the ceiling number of seconds remaining in the countdown.
    pub fn remaining_secs(&self) -> u64 {
        let now = Instant::now();
        if now >= self.ends_at {
            return 0;
        }
        let remaining_ms = self.ends_at.saturating_duration_since(now).as_millis() as u64;
        remaining_ms.div_ceil(1000).max(1)
    }
}

/// Browser listing mode shared between save-folder and open-file flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BrowserMode {
    #[default]
    SaveFolder,
    OpenFile,
}

/// Active viewer content for `.txt` or `.cast` playback.
#[derive(Debug)]
pub enum ViewerState {
    Text(String),
    Cast(CastPlayer),
}

/// Highlighted control on the video playback bottom bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerControl {
    PlayPause,
    Back,
}

/// Kind of capture awaiting confirmation or saving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureKind {
    Photo,
    Video,
}

/// Highlighted choice on yes/no prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    Yes,
    No,
}

/// Frozen photo captured in memory in grid, ANSI `.cast`, and plain `.txt` forms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedPhoto {
    pub grid: AsciiGrid,
    pub ansi_frame: String,
    pub plain_text: String,
}

/// Pending capture held between capture completion and save/discard.
#[derive(Debug)]
pub enum PendingCapture {
    Photo(CapturedPhoto),
    Video(NamedTempFile),
}

impl PendingCapture {
    /// Returns whether the pending capture is a photo or video.
    pub fn kind(&self) -> CaptureKind {
        match self {
            Self::Photo(_) => CaptureKind::Photo,
            Self::Video(_) => CaptureKind::Video,
        }
    }
}

/// Active recording state with locked grid dimensions.
#[derive(Debug)]
pub struct RecordingState {
    pub recorder: CastRecorder,
    pub locked_width: u16,
    pub locked_height: u16,
}

/// Directory/file selector state shared across save and open flows.
#[derive(Debug, Clone, Default)]
pub struct FolderBrowserState {
    pub mode: BrowserMode,
    pub current_dir: PathBuf,
    pub entries: Vec<BrowserEntry>,
    pub selected: usize,
    pub error: Option<String>,
}

impl FolderBrowserState {
    /// Opens the browser in `dir` for the given `mode` and loads its entries.
    pub fn open(dir: PathBuf, mode: BrowserMode) -> Self {
        let mut state = Self {
            mode,
            current_dir: dir,
            entries: Vec::new(),
            selected: 0,
            error: None,
        };
        state.refresh(None);
        state
    }

    fn list_entries_for_mode(dir: &Path, mode: BrowserMode) -> Result<Vec<BrowserEntry>> {
        match mode {
            BrowserMode::SaveFolder => storage::list_directory_entries(dir),
            BrowserMode::OpenFile => storage::list_openable_entries(dir),
        }
    }

    fn refresh(&mut self, highlight: Option<&Path>) {
        match Self::list_entries_for_mode(&self.current_dir, self.mode) {
            Ok(entries) => {
                self.entries = entries;
                self.selected = highlight
                    .and_then(|target| self.entries.iter().position(|entry| entry.path == target))
                    .unwrap_or(0);
                self.error = None;
            }
            Err(err) => {
                self.entries.clear();
                self.selected = 0;
                self.error = Some(err.to_string());
            }
        }
    }

    /// Returns the currently highlighted entry, if any.
    pub fn selected_entry(&self) -> Option<&BrowserEntry> {
        self.entries.get(self.selected)
    }

    /// Moves the selection up one entry.
    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    /// Moves the selection down one entry.
    pub fn move_down(&mut self) {
        if !self.entries.is_empty() {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        }
    }

    /// Enters the currently highlighted entry if it is a subdirectory.
    pub fn enter_selected(&mut self) {
        let Some(entry) = self.entries.get(self.selected).cloned() else {
            return;
        };
        if entry.kind != EntryKind::Directory {
            return;
        }
        match Self::list_entries_for_mode(&entry.path, self.mode) {
            Ok(entries) => {
                self.current_dir = entry.path;
                self.entries = entries;
                self.selected = 0;
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
    }

    /// Moves to the parent directory and highlights the directory we came from.
    pub fn go_parent(&mut self) {
        let Some(parent) = self.current_dir.parent().map(Path::to_path_buf) else {
            return;
        };
        match Self::list_entries_for_mode(&parent, self.mode) {
            Ok(entries) => {
                let previous = self.current_dir.clone();
                self.current_dir = parent;
                self.entries = entries;
                self.selected = self
                    .entries
                    .iter()
                    .position(|entry| entry.path == previous)
                    .unwrap_or(0);
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err.to_string());
            }
        }
    }
}

/// Focused field on the file name & format selection screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FileNameFocus {
    #[default]
    Name,
    Formats,
}

/// Output format checkboxes for the pending capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatSelection {
    Photo(PhotoFormatSelection),
    Video(VideoFormatSelection),
}

impl Default for FormatSelection {
    fn default() -> Self {
        Self::Photo(PhotoFormatSelection::default())
    }
}

impl FormatSelection {
    pub fn default_for(kind: CaptureKind) -> Self {
        match kind {
            CaptureKind::Photo => Self::Photo(PhotoFormatSelection::default()),
            CaptureKind::Video => Self::Video(VideoFormatSelection::default()),
        }
    }

    pub fn len(self) -> usize {
        match self {
            Self::Photo(_) => 3,
            Self::Video(_) => 2,
        }
    }

    pub fn toggle(&mut self, index: usize) {
        match self {
            Self::Photo(photo) => match index {
                0 => photo.png = !photo.png,
                1 => photo.cast = !photo.cast,
                2 => photo.txt = !photo.txt,
                _ => {}
            },
            Self::Video(video) => match index {
                0 => video.mp4 = !video.mp4,
                1 => video.cast = !video.cast,
                _ => {}
            },
        }
    }

    pub fn any_selected(self) -> bool {
        match self {
            Self::Photo(photo) => photo.any_selected(),
            Self::Video(video) => video.any_selected(),
        }
    }

    pub fn items(self) -> Vec<(&'static str, bool)> {
        match self {
            Self::Photo(photo) => {
                vec![("png", photo.png), ("cast", photo.cast), ("txt", photo.txt)]
            }
            Self::Video(video) => vec![("mp4", video.mp4), ("cast", video.cast)],
        }
    }
}

/// File name input state, format checkboxes, and optional overwrite prompt.
#[derive(Debug, Clone, Default)]
pub struct FileNameState {
    pub save_dir: PathBuf,
    pub input: String,
    pub focus: FileNameFocus,
    pub formats: FormatSelection,
    pub selected_format: usize,
    pub error: Option<String>,
    pub overwrite_prompt: Option<ConfirmChoice>,
}

impl FileNameState {
    fn new(save_dir: PathBuf, kind: CaptureKind) -> Self {
        Self {
            save_dir,
            input: String::new(),
            focus: FileNameFocus::Name,
            formats: FormatSelection::default_for(kind),
            selected_format: 0,
            error: None,
            overwrite_prompt: None,
        }
    }
}

/// Timed status message shown on the bottom bar after saving.
#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub text: String,
    pub expires_at: Instant,
}

/// Bottom menu items available on the idle camera screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuItem {
    Photo,
    Video,
    Open,
    Timer,
    Color,
    Exit,
}

impl MenuItem {
    pub const ALL: [MenuItem; 6] = [
        Self::Photo,
        Self::Video,
        Self::Open,
        Self::Timer,
        Self::Color,
        Self::Exit,
    ];

    /// Moves selection one item to the left, clamped at the first item.
    pub fn prev(self) -> Self {
        match self {
            Self::Photo => Self::Photo,
            Self::Video => Self::Photo,
            Self::Open => Self::Video,
            Self::Timer => Self::Open,
            Self::Color => Self::Timer,
            Self::Exit => Self::Color,
        }
    }

    /// Moves selection one item to the right, clamped at the last item.
    pub fn next(self) -> Self {
        match self {
            Self::Photo => Self::Video,
            Self::Video => Self::Open,
            Self::Open => Self::Timer,
            Self::Timer => Self::Color,
            Self::Color => Self::Exit,
            Self::Exit => Self::Exit,
        }
    }
}

/// Reason the main event loop exited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppExit {
    UserQuit,
    CameraLost,
}

enum SaveJobOutcome {
    Saved(Vec<PathBuf>),
    Failed {
        capture: PendingCapture,
        error: String,
    },
}

struct SaveJob {
    label: String,
    progress: Arc<SaveProgress>,
    started_at: Instant,
    result_rx: mpsc::Receiver<SaveJobOutcome>,
    thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for SaveJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveJob")
            .field("label", &self.label)
            .field("percent", &self.progress.percent())
            .finish()
    }
}

impl SaveJob {
    fn join(&mut self) {
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Core application state shared across input handling and rendering.
#[derive(Debug)]
pub struct App {
    pub screen: Screen,
    pub selected_menu: MenuItem,
    pub timer_setting: TimerSetting,
    countdown: Option<CountdownState>,
    pub color_support: ColorSupport,
    pub color_enabled: bool,
    pub terminal_size: (u16, u16),
    pub should_quit: bool,
    pub exit_reason: Option<AppExit>,
    latest_frame: Option<RawFrame>,
    ascii_renderer: AsciiRenderer,
    pub ascii_grid: AsciiGrid,
    needs_render: bool,
    pub confirm_choice: ConfirmChoice,
    pub pending_capture: Option<PendingCapture>,
    recording: Option<RecordingState>,
    save_job: Option<SaveJob>,
    pub browser: FolderBrowserState,
    pub name_input: FileNameState,
    pub viewer: Option<ViewerState>,
    pub player_control: PlayerControl,
    status_message: Option<StatusMessage>,
}

impl App {
    /// Creates a new application state initialized on the idle camera screen.
    pub fn new(terminal_size: (u16, u16), color_support: ColorSupport) -> Self {
        let color_enabled = color_support != ColorSupport::None;
        Self {
            screen: Screen::CameraIdle,
            selected_menu: MenuItem::Photo,
            timer_setting: TimerSetting::Off,
            countdown: None,
            color_support,
            color_enabled,
            terminal_size,
            should_quit: false,
            exit_reason: None,
            latest_frame: None,
            ascii_renderer: AsciiRenderer::new(),
            ascii_grid: AsciiGrid::default(),
            needs_render: false,
            confirm_choice: ConfirmChoice::Yes,
            pending_capture: None,
            recording: None,
            save_job: None,
            browser: FolderBrowserState::default(),
            name_input: FileNameState::default(),
            viewer: None,
            player_control: PlayerControl::PlayPause,
            status_message: None,
        }
    }

    /// Returns whether the current terminal size is below the minimum supported dimensions.
    pub fn is_terminal_too_small(&self) -> bool {
        is_size_too_small(self.terminal_size.0, self.terminal_size.1)
    }

    /// Returns the `(width, height)` available for the camera feed, or `None` if too small.
    pub fn drawing_area(&self) -> Option<(u16, u16)> {
        if self.is_terminal_too_small() {
            return None;
        }
        let (width, height) = self.terminal_size;
        Some((width, height.saturating_sub(MENU_BAR_HEIGHT)))
    }

    /// Returns the active countdown target and remaining seconds, if counting down.
    pub fn countdown_info(&self) -> Option<(CaptureKind, u64)> {
        self.countdown
            .as_ref()
            .map(|state| (state.target, state.remaining_secs()))
    }

    /// Returns the elapsed duration of an active recording, or zero when idle.
    pub fn recording_elapsed(&self) -> Duration {
        self.recording
            .as_ref()
            .map_or(Duration::ZERO, |rec| rec.recorder.elapsed())
    }

    /// Returns the active bottom-bar status message if it has not expired.
    pub fn active_status_message(&self) -> Option<&str> {
        self.status_message
            .as_ref()
            .filter(|msg| Instant::now() < msg.expires_at)
            .map(|msg| msg.text.as_str())
    }

    fn set_status_message(&mut self, text: impl Into<String>) {
        self.status_message = Some(StatusMessage {
            text: text.into(),
            expires_at: Instant::now() + STATUS_MESSAGE_DURATION,
        });
    }

    /// Processes a single crossterm terminal event.
    pub fn handle_event(&mut self, event: Event) {
        match event {
            Event::Resize(width, height) => {
                self.terminal_size = (width, height);
                if self.screen == Screen::CameraIdle {
                    self.needs_render = true;
                } else if self.screen == Screen::Viewer {
                    self.sync_viewer_size_pause();
                }
            }
            Event::Key(key) => {
                self.handle_key(key);
            }
            _ => {}
        }
    }

    fn is_viewer_too_small_for(drawing_area: Option<(u16, u16)>, player: &CastPlayer) -> bool {
        drawing_area.is_none_or(|(avail_w, avail_h)| {
            let (req_w, req_h) = player.dimensions();
            avail_w < req_w || avail_h < req_h
        })
    }

    fn sync_viewer_size_pause(&mut self) {
        let area = self.drawing_area();
        if let Some(ViewerState::Cast(player)) = self.viewer.as_mut() {
            player.set_size_paused(Self::is_viewer_too_small_for(area, player));
        }
    }

    /// Processes a keyboard event, ignoring Windows key-release events.
    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        if key.kind == KeyEventKind::Press
            && key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C'))
        {
            self.recording = None;
            self.pending_capture = None;
            self.should_quit = true;
            self.exit_reason = Some(AppExit::UserQuit);
            return;
        }

        // During saving, ignore keyboard input until the background job finishes.
        if self.screen == Screen::Saving {
            return;
        }

        // During recording, only Enter (Stop) is accepted; every other key is ignored.
        if self.screen == Screen::CameraRecording {
            if key.kind == KeyEventKind::Press && key.code == KeyCode::Enter {
                self.stop_recording();
            }
            return;
        }

        if self.is_terminal_too_small() {
            if key.kind == KeyEventKind::Press
                && !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
                && key.code == KeyCode::Char('x')
            {
                if self.screen == Screen::CameraIdle {
                    self.should_quit = true;
                    self.exit_reason = Some(AppExit::UserQuit);
                } else if self.screen == Screen::Viewer {
                    self.viewer = None;
                    self.screen = Screen::OpenSelector;
                }
            }
            return;
        }

        match self.screen {
            Screen::CameraIdle => self.handle_camera_idle_key(key),
            Screen::CameraCountdown => self.handle_countdown_key(key),
            Screen::CameraRecording => {}
            Screen::ConfirmSave => self.handle_confirm_save_key(key),
            Screen::FolderSelector => self.handle_folder_selector_key(key),
            Screen::FileName => self.handle_file_name_key(key),
            Screen::Saving => {}
            Screen::OpenSelector => self.handle_open_selector_key(key),
            Screen::Viewer => self.handle_viewer_key(key),
        }
    }

    fn handle_countdown_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if key.kind == KeyEventKind::Press
            && ((no_mod && key.code == KeyCode::Char('x')) || key.code == KeyCode::Esc)
        {
            self.countdown = None;
            self.screen = Screen::CameraIdle;
        }
    }

    fn handle_camera_idle_key(&mut self, key: KeyEvent) {
        self.status_message = None;

        if key.kind == KeyEventKind::Press
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && key.code == KeyCode::Char('x')
        {
            self.should_quit = true;
            self.exit_reason = Some(AppExit::UserQuit);
            return;
        }

        match key.code {
            KeyCode::Left => {
                self.selected_menu = self.selected_menu.prev();
            }
            KeyCode::Right => {
                self.selected_menu = self.selected_menu.next();
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => match self.selected_menu {
                MenuItem::Photo => self.trigger_capture(CaptureKind::Photo),
                MenuItem::Video => self.trigger_capture(CaptureKind::Video),
                MenuItem::Open => self.open_file_selector(),
                MenuItem::Timer => {
                    self.timer_setting = self.timer_setting.next();
                }
                MenuItem::Color => {
                    if self.color_support != ColorSupport::None {
                        self.color_enabled = !self.color_enabled;
                        self.needs_render = true;
                    } else {
                        self.color_enabled = false;
                    }
                }
                MenuItem::Exit => {
                    self.should_quit = true;
                    self.exit_reason = Some(AppExit::UserQuit);
                }
            },
            _ => {}
        }
    }

    fn handle_confirm_save_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        match key.code {
            KeyCode::Left => self.confirm_choice = ConfirmChoice::Yes,
            KeyCode::Right => self.confirm_choice = ConfirmChoice::No,
            KeyCode::Char('y') | KeyCode::Char('Y')
                if key.kind == KeyEventKind::Press && no_mod =>
            {
                self.open_folder_selector();
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Char('x')
                if key.kind == KeyEventKind::Press && no_mod =>
            {
                self.discard_capture();
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => match self.confirm_choice {
                ConfirmChoice::Yes => self.open_folder_selector(),
                ConfirmChoice::No => self.discard_capture(),
            },
            _ => {}
        }
    }

    fn handle_folder_selector_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        match key.code {
            KeyCode::Up => self.browser.move_up(),
            KeyCode::Down => self.browser.move_down(),
            KeyCode::Right if key.kind == KeyEventKind::Press => self.browser.enter_selected(),
            KeyCode::Left if key.kind == KeyEventKind::Press => self.browser.go_parent(),
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let kind = self
                    .pending_capture
                    .as_ref()
                    .map_or(CaptureKind::Photo, PendingCapture::kind);
                self.name_input = FileNameState::new(self.browser.current_dir.clone(), kind);
                self.screen = Screen::FileName;
            }
            KeyCode::Char('x') if key.kind == KeyEventKind::Press && no_mod => {
                self.screen = Screen::ConfirmSave;
            }
            _ => {}
        }
    }

    fn handle_open_selector_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        match key.code {
            KeyCode::Up => self.browser.move_up(),
            KeyCode::Down => self.browser.move_down(),
            KeyCode::Right if key.kind == KeyEventKind::Press => self.browser.enter_selected(),
            KeyCode::Left if key.kind == KeyEventKind::Press => self.browser.go_parent(),
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let Some(entry) = self.browser.selected_entry().cloned() else {
                    return;
                };
                match entry.kind {
                    EntryKind::Directory => self.browser.enter_selected(),
                    EntryKind::CastFile => match cast::read_cast_file(&entry.path) {
                        Ok(recording) => {
                            let mut player = CastPlayer::new(recording);
                            player.set_size_paused(Self::is_viewer_too_small_for(
                                self.drawing_area(),
                                &player,
                            ));
                            self.viewer = Some(ViewerState::Cast(player));
                            self.player_control = PlayerControl::PlayPause;
                            self.browser.error = None;
                            self.screen = Screen::Viewer;
                        }
                        Err(_) => {
                            self.browser.error = Some("Cannot open this file.".to_string());
                        }
                    },
                    EntryKind::TextFile => match storage::read_text_file(&entry.path) {
                        Ok(text) => {
                            self.viewer = Some(ViewerState::Text(text));
                            self.player_control = PlayerControl::PlayPause;
                            self.browser.error = None;
                            self.screen = Screen::Viewer;
                        }
                        Err(_) => {
                            self.browser.error = Some("Cannot open this file.".to_string());
                        }
                    },
                }
            }
            KeyCode::Char('x') if key.kind == KeyEventKind::Press && no_mod => {
                self.needs_render = true;
                self.screen = Screen::CameraIdle;
            }
            _ => {}
        }
    }

    fn handle_viewer_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if key.kind == KeyEventKind::Press && no_mod && key.code == KeyCode::Char('x') {
            self.viewer = None;
            self.screen = Screen::OpenSelector;
            return;
        }

        let area = self.drawing_area();
        let Some(ViewerState::Cast(player)) = self.viewer.as_mut() else {
            return;
        };
        if !player.is_video() || Self::is_viewer_too_small_for(area, player) {
            return;
        }

        match key.code {
            KeyCode::Left => {
                self.player_control = PlayerControl::PlayPause;
            }
            KeyCode::Right => {
                self.player_control = PlayerControl::Back;
            }
            KeyCode::Char(' ') if key.kind == KeyEventKind::Press && no_mod => {
                player.toggle_pause();
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => match self.player_control {
                PlayerControl::PlayPause => player.toggle_pause(),
                PlayerControl::Back => {
                    self.viewer = None;
                    self.screen = Screen::OpenSelector;
                }
            },
            _ => {}
        }
    }

    fn handle_file_name_key(&mut self, key: KeyEvent) {
        let no_mod = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);

        if let Some(choice) = self.name_input.overwrite_prompt {
            match key.code {
                KeyCode::Left => self.name_input.overwrite_prompt = Some(ConfirmChoice::Yes),
                KeyCode::Right => self.name_input.overwrite_prompt = Some(ConfirmChoice::No),
                KeyCode::Char('y') | KeyCode::Char('Y')
                    if key.kind == KeyEventKind::Press && no_mod =>
                {
                    self.commit_save();
                }
                KeyCode::Char('n') | KeyCode::Char('N')
                    if key.kind == KeyEventKind::Press && no_mod =>
                {
                    self.name_input.overwrite_prompt = None;
                }
                KeyCode::Esc if key.kind == KeyEventKind::Press => {
                    self.name_input.overwrite_prompt = None;
                }
                KeyCode::Enter if key.kind == KeyEventKind::Press => match choice {
                    ConfirmChoice::Yes => self.commit_save(),
                    ConfirmChoice::No => self.name_input.overwrite_prompt = None,
                },
                _ => {}
            }
            return;
        }

        match key.code {
            KeyCode::Esc if key.kind == KeyEventKind::Press => {
                self.screen = Screen::FolderSelector;
            }
            KeyCode::Tab if key.kind == KeyEventKind::Press => {
                self.name_input.focus = match self.name_input.focus {
                    FileNameFocus::Name => FileNameFocus::Formats,
                    FileNameFocus::Formats => FileNameFocus::Name,
                };
            }
            KeyCode::Down if key.kind == KeyEventKind::Press => {
                self.name_input.focus = FileNameFocus::Formats;
            }
            KeyCode::Up if key.kind == KeyEventKind::Press => {
                self.name_input.focus = FileNameFocus::Name;
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let stem = match storage::validate_filename(&self.name_input.input) {
                    Ok(valid) => valid.to_string(),
                    Err(msg) => {
                        self.name_input.error = Some(msg.to_string());
                        return;
                    }
                };
                if !self.name_input.formats.any_selected() {
                    self.name_input.error = Some("Select at least one format.".to_string());
                    return;
                }
                self.name_input.input = stem.clone();
                self.name_input.error = None;

                let exists = match self.name_input.formats {
                    FormatSelection::Photo(formats) => storage::target_exists_for_photo_formats(
                        &self.name_input.save_dir,
                        &stem,
                        formats,
                    ),
                    FormatSelection::Video(formats) => storage::target_exists_for_video_formats(
                        &self.name_input.save_dir,
                        &stem,
                        formats,
                    ),
                };

                if exists {
                    self.name_input.overwrite_prompt = Some(ConfirmChoice::Yes);
                } else {
                    self.commit_save();
                }
            }
            _ => match self.name_input.focus {
                FileNameFocus::Name => match key.code {
                    KeyCode::Backspace => {
                        self.name_input.input.pop();
                        self.name_input.error = None;
                    }
                    KeyCode::Char(ch) if no_mod && storage::is_valid_filename_char(ch) => {
                        self.name_input.input.push(ch);
                        self.name_input.error = None;
                    }
                    _ => {}
                },
                FileNameFocus::Formats => match key.code {
                    KeyCode::Left => {
                        self.name_input.selected_format =
                            self.name_input.selected_format.saturating_sub(1);
                    }
                    KeyCode::Right => {
                        let max_idx = self.name_input.formats.len().saturating_sub(1);
                        self.name_input.selected_format =
                            (self.name_input.selected_format + 1).min(max_idx);
                    }
                    KeyCode::Char(' ') if key.kind == KeyEventKind::Press && no_mod => {
                        self.name_input
                            .formats
                            .toggle(self.name_input.selected_format);
                        self.name_input.error = None;
                    }
                    _ => {}
                },
            },
        }
    }

    fn trigger_capture(&mut self, target: CaptureKind) {
        if self.ascii_grid.is_empty() {
            return;
        }
        let secs = self.timer_setting.seconds();
        if secs == 0 {
            match target {
                CaptureKind::Photo => self.take_photo(),
                CaptureKind::Video => self.start_recording(),
            }
        } else {
            self.countdown = Some(CountdownState {
                target,
                ends_at: Instant::now() + Duration::from_secs(secs),
            });
            self.screen = Screen::CameraCountdown;
        }
    }

    fn take_photo(&mut self) {
        if self.ascii_grid.is_empty() {
            return;
        }
        let photo = CapturedPhoto {
            grid: self.ascii_grid.clone(),
            ansi_frame: format_grid_ansi(&self.ascii_grid),
            plain_text: format_grid_plain(&self.ascii_grid),
        };
        self.pending_capture = Some(PendingCapture::Photo(photo));
        self.confirm_choice = ConfirmChoice::Yes;
        self.screen = Screen::ConfirmSave;
    }

    fn start_recording(&mut self) {
        if self.ascii_grid.is_empty() {
            return;
        }
        let width = self.ascii_grid.width;
        let height = self.ascii_grid.height;

        let mut recorder = match CastRecorder::start(width, height) {
            Ok(rec) => rec,
            Err(err) => {
                self.set_status_message(format!("Recording failed: {err}"));
                return;
            }
        };

        if let Err(err) = recorder.write_frame(&self.ascii_grid) {
            self.set_status_message(format!("Recording failed: {err}"));
            return;
        }

        self.recording = Some(RecordingState {
            recorder,
            locked_width: width,
            locked_height: height,
        });
        self.screen = Screen::CameraRecording;
    }

    fn stop_recording(&mut self) {
        let Some(rec) = self.recording.take() else {
            self.screen = Screen::CameraIdle;
            return;
        };

        match rec.recorder.finish() {
            Ok(temp_file) => {
                self.pending_capture = Some(PendingCapture::Video(temp_file));
                self.confirm_choice = ConfirmChoice::Yes;
                self.screen = Screen::ConfirmSave;
            }
            Err(err) => {
                self.set_status_message(format!("Recording failed: {err}"));
                self.needs_render = true;
                self.screen = Screen::CameraIdle;
            }
        }
    }

    fn open_folder_selector(&mut self) {
        let initial_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        self.open_folder_selector_at(initial_dir);
    }

    fn open_folder_selector_at(&mut self, dir: PathBuf) {
        self.browser = FolderBrowserState::open(dir, BrowserMode::SaveFolder);
        self.screen = Screen::FolderSelector;
    }

    fn open_file_selector(&mut self) {
        let initial_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        self.open_file_selector_at(initial_dir);
    }

    fn open_file_selector_at(&mut self, dir: PathBuf) {
        self.browser = FolderBrowserState::open(dir, BrowserMode::OpenFile);
        self.screen = Screen::OpenSelector;
    }

    fn discard_capture(&mut self) {
        self.pending_capture = None;
        self.needs_render = true;
        self.screen = Screen::CameraIdle;
    }

    /// Returns active background save label, percent complete, and elapsed time.
    pub fn saving_status(&self) -> Option<(&str, u8, Duration)> {
        self.save_job.as_ref().map(|job| {
            (
                job.label.as_str(),
                job.progress.percent(),
                job.started_at.elapsed(),
            )
        })
    }

    fn commit_save(&mut self) {
        let stem = match storage::validate_filename(&self.name_input.input) {
            Ok(valid) => valid.to_string(),
            Err(msg) => {
                self.name_input.overwrite_prompt = None;
                self.name_input.error = Some(msg.to_string());
                return;
            }
        };
        let dir = self.name_input.save_dir.clone();

        let Some(capture) = self.pending_capture.take() else {
            self.screen = Screen::CameraIdle;
            return;
        };

        let label = match &capture {
            PendingCapture::Photo(_) => "Saving photo...",
            PendingCapture::Video(_) => "Saving video...",
        }
        .to_string();

        let formats = self.name_input.formats;
        let progress = Arc::new(SaveProgress::new(1));
        let worker_progress = Arc::clone(&progress);
        let (tx, rx) = mpsc::sync_channel::<SaveJobOutcome>(1);

        let spawn_result = thread::Builder::new()
            .name("azcii-save".to_string())
            .spawn(move || {
                let outcome = match capture {
                    PendingCapture::Photo(photo) => {
                        let sel = match formats {
                            FormatSelection::Photo(s) => s,
                            FormatSelection::Video(_) => PhotoFormatSelection::default(),
                        };
                        match storage::save_photo_formats_with_progress(
                            &dir,
                            &stem,
                            &photo.grid,
                            &photo.ansi_frame,
                            &photo.plain_text,
                            sel,
                            Some(&worker_progress),
                        ) {
                            Ok(paths) => SaveJobOutcome::Saved(paths),
                            Err(err) => SaveJobOutcome::Failed {
                                capture: PendingCapture::Photo(photo),
                                error: format!("{err:#}"),
                            },
                        }
                    }
                    PendingCapture::Video(temp_file) => {
                        let sel = match formats {
                            FormatSelection::Video(s) => s,
                            FormatSelection::Photo(_) => VideoFormatSelection::default(),
                        };
                        match storage::save_video_formats_with_progress(
                            temp_file,
                            &dir,
                            &stem,
                            sel,
                            Some(&worker_progress),
                        ) {
                            Ok(paths) => SaveJobOutcome::Saved(paths),
                            Err((returned_temp, err)) => SaveJobOutcome::Failed {
                                capture: PendingCapture::Video(returned_temp),
                                error: format!("{err:#}"),
                            },
                        }
                    }
                };
                let _ = tx.send(outcome);
            });

        match spawn_result {
            Ok(thread) => {
                self.name_input.overwrite_prompt = None;
                self.save_job = Some(SaveJob {
                    label,
                    progress,
                    started_at: Instant::now(),
                    result_rx: rx,
                    thread: Some(thread),
                });
                self.screen = Screen::Saving;
            }
            Err(err) => {
                self.name_input.overwrite_prompt = None;
                self.browser.error = Some(format!("Cannot start save: {err}"));
                self.screen = Screen::FolderSelector;
            }
        }
    }

    fn poll_save_job(&mut self) {
        let Some(ref job) = self.save_job else {
            self.screen = Screen::CameraIdle;
            return;
        };

        match job.result_rx.try_recv() {
            Ok(SaveJobOutcome::Saved(saved_paths)) => {
                if let Some(mut finished) = self.save_job.take() {
                    finished.join();
                }
                self.set_status_message(storage::format_saved_summary(&saved_paths));
                self.needs_render = true;
                self.screen = Screen::CameraIdle;
            }
            Ok(SaveJobOutcome::Failed { capture, error }) => {
                if let Some(mut finished) = self.save_job.take() {
                    finished.join();
                }
                self.pending_capture = Some(capture);
                self.browser.error = Some(format!("Cannot write to folder: {error}"));
                self.screen = Screen::FolderSelector;
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => {
                if let Some(mut finished) = self.save_job.take() {
                    finished.join();
                }
                self.set_status_message("Save failed unexpectedly.");
                self.needs_render = true;
                self.screen = Screen::CameraIdle;
            }
        }
    }

    /// Polls the camera feed (or advances playback/save jobs) and updates the active grid.
    pub fn update_frame(&mut self, feed: &CameraFeed) -> bool {
        if let Some(ref msg) = self.status_message
            && Instant::now() >= msg.expires_at
        {
            self.status_message = None;
        }

        if self.screen == Screen::Saving {
            self.poll_save_job();
            return true;
        }

        if self.screen == Screen::Viewer {
            self.sync_viewer_size_pause();
            if let Some(ViewerState::Cast(player)) = self.viewer.as_mut() {
                player.advance();
            }
            return true;
        }

        if !matches!(
            self.screen,
            Screen::CameraIdle | Screen::CameraCountdown | Screen::CameraRecording
        ) {
            return true;
        }

        if feed.is_disconnected() {
            self.countdown = None;
            self.recording = None;
            self.pending_capture = None;
            self.should_quit = true;
            self.exit_reason = Some(AppExit::CameraLost);
            return false;
        }

        let got_new_frame = if let Some(frame) = feed.take_latest() {
            self.latest_frame = Some(frame);
            self.needs_render = true;
            true
        } else {
            false
        };

        if self.screen == Screen::CameraRecording {
            let Some((locked_w, locked_h)) = self
                .recording
                .as_ref()
                .map(|rec| (rec.locked_width, rec.locked_height))
            else {
                self.screen = Screen::CameraIdle;
                return true;
            };

            if self.needs_render {
                if let Some(frame) = self.latest_frame.as_ref() {
                    let mode = RenderColorMode::from_app(self.color_support, self.color_enabled);
                    let _ = self.ascii_renderer.render_into(
                        frame,
                        locked_w,
                        locked_h,
                        mode,
                        &mut self.ascii_grid,
                    );
                }
                self.needs_render = false;
            }

            if got_new_frame
                && let Some(rec) = self.recording.as_mut()
                && let Err(err) = rec.recorder.write_frame(&self.ascii_grid)
            {
                self.recording = None;
                self.set_status_message(format!("Recording failed: {err}"));
                self.needs_render = true;
                self.screen = Screen::CameraIdle;
            }
        } else if self.needs_render {
            if let (Some((max_w, max_h)), Some(frame)) =
                (self.drawing_area(), self.latest_frame.as_ref())
            {
                let mode = RenderColorMode::from_app(self.color_support, self.color_enabled);
                let _ = self.ascii_renderer.render_into(
                    frame,
                    max_w,
                    max_h,
                    mode,
                    &mut self.ascii_grid,
                );
            }
            self.needs_render = false;
        }

        if self.screen == Screen::CameraCountdown
            && let Some(countdown) = self.countdown
            && Instant::now() >= countdown.ends_at
        {
            self.countdown = None;
            match countdown.target {
                CaptureKind::Photo => self.take_photo(),
                CaptureKind::Video => self.start_recording(),
            }
        }

        true
    }

    /// Runs the ~30 fps main event loop until the user exits or the camera disconnects.
    pub fn run<B>(&mut self, terminal: &mut Terminal<B>, feed: &CameraFeed) -> Result<AppExit>
    where
        B: Backend,
        B::Error: std::error::Error + Send + Sync + 'static,
    {
        while !self.should_quit {
            let tick_start = Instant::now();
            if !self.update_frame(feed) {
                break;
            }
            terminal.draw(|frame| crate::ui::render(frame, self))?;

            let timeout = FRAME_DURATION.saturating_sub(tick_start.elapsed());
            if event::poll(timeout)? {
                let first_event = event::read()?;
                self.handle_event(first_event);

                while !self.should_quit && event::poll(Duration::ZERO)? {
                    let queued_event = event::read()?;
                    self.handle_event(queued_event);
                }
            }
        }
        Ok(self.exit_reason.unwrap_or(AppExit::UserQuit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_event(code: KeyCode, kind: KeyEventKind) -> KeyEvent {
        KeyEvent::new_with_kind(code, KeyModifiers::NONE, kind)
    }

    fn seed_camera_frame(app: &mut App) {
        let feed = CameraFeed::default();
        feed.push_frame(RawFrame {
            width: 8,
            height: 8,
            rgb: [255, 0, 0].repeat(64),
        });
        assert!(app.update_frame(&feed));
    }

    #[test]
    fn size_threshold_matches_40x15() {
        assert!(is_size_too_small(39, 15));
        assert!(is_size_too_small(40, 14));
        assert!(is_size_too_small(0, 0));
        assert!(!is_size_too_small(40, 15));
        assert!(!is_size_too_small(120, 40));
    }

    #[test]
    fn drawing_area_subtracts_menu_bar_height() {
        let small = App::new((39, 15), ColorSupport::TrueColor);
        assert_eq!(small.drawing_area(), None);

        let exact = App::new((40, 15), ColorSupport::TrueColor);
        assert_eq!(exact.drawing_area(), Some((40, 14)));
    }

    #[test]
    fn color_support_detection_rules() {
        assert_eq!(
            ColorSupport::from_env_vars(None, Some("truecolor"), Some("xterm-256color")),
            ColorSupport::TrueColor
        );
        assert_eq!(
            ColorSupport::from_env_vars(None, Some("24BIT"), Some("xterm")),
            ColorSupport::TrueColor
        );
        assert_eq!(
            ColorSupport::from_env_vars(None, None, Some("xterm-256color")),
            ColorSupport::Ansi256
        );
        assert_eq!(
            ColorSupport::from_env_vars(Some("1"), Some("truecolor"), Some("xterm-256color")),
            ColorSupport::None
        );
        assert_eq!(
            ColorSupport::from_env_vars(Some(""), Some("truecolor"), Some("xterm-256color")),
            ColorSupport::TrueColor
        );
        assert_eq!(
            ColorSupport::from_env_vars(None, Some("truecolor"), Some("dumb")),
            ColorSupport::None
        );
    }

    #[test]
    fn left_right_navigation_is_clamped() {
        let mut app = App::new((80, 24), ColorSupport::TrueColor);
        assert_eq!(app.selected_menu, MenuItem::Photo);

        app.handle_key(key_event(KeyCode::Left, KeyEventKind::Press));
        assert_eq!(app.selected_menu, MenuItem::Photo);

        for expected in [
            MenuItem::Video,
            MenuItem::Open,
            MenuItem::Timer,
            MenuItem::Color,
            MenuItem::Exit,
            MenuItem::Exit,
        ] {
            app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
            assert_eq!(app.selected_menu, expected);
        }

        app.handle_key(key_event(KeyCode::Left, KeyEventKind::Press));
        assert_eq!(app.selected_menu, MenuItem::Color);
    }

    #[test]
    fn windows_key_release_events_are_ignored() {
        let mut app = App::new((80, 24), ColorSupport::TrueColor);
        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Release));
        assert_eq!(app.selected_menu, MenuItem::Photo);

        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Release));
        assert!(!app.should_quit);
    }

    #[test]
    fn color_toggle_respects_color_support() {
        let mut supported = App::new((80, 24), ColorSupport::Ansi256);
        assert!(supported.color_enabled);
        supported.selected_menu = MenuItem::Color;
        supported.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert!(!supported.color_enabled);
        supported.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert!(supported.color_enabled);

        let mut unsupported = App::new((80, 24), ColorSupport::None);
        assert!(!unsupported.color_enabled);
        unsupported.selected_menu = MenuItem::Color;
        unsupported.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert!(!unsupported.color_enabled);
    }

    #[test]
    fn exit_via_menu_x_and_ctrl_c() {
        let mut via_menu = App::new((80, 24), ColorSupport::TrueColor);
        via_menu.selected_menu = MenuItem::Exit;
        via_menu.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert!(via_menu.should_quit);

        let mut via_x_small = App::new((20, 10), ColorSupport::TrueColor);
        via_x_small.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert!(via_x_small.should_quit);

        let mut via_ctrl_c = App::new((20, 10), ColorSupport::TrueColor);
        via_ctrl_c.handle_key(KeyEvent::new_with_kind(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL,
            KeyEventKind::Press,
        ));
        assert!(via_ctrl_c.should_quit);
    }

    #[test]
    fn resize_updates_terminal_size_and_blocks_navigation_when_too_small() {
        let mut app = App::new((80, 24), ColorSupport::TrueColor);
        app.handle_event(Event::Resize(39, 15));
        assert_eq!(app.terminal_size, (39, 15));
        assert!(app.is_terminal_too_small());

        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        assert_eq!(app.selected_menu, MenuItem::Photo);

        app.handle_event(Event::Resize(40, 15));
        assert!(!app.is_terminal_too_small());
        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        assert_eq!(app.selected_menu, MenuItem::Video);
    }

    #[test]
    fn update_frame_renders_live_feed_and_rerenders_on_color_toggle() {
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        let feed = CameraFeed::default();
        feed.push_frame(RawFrame {
            width: 8,
            height: 8,
            rgb: [255, 0, 0].repeat(64),
        });

        assert!(app.update_frame(&feed));
        assert!(!app.ascii_grid.is_empty());
        assert_eq!(
            app.ascii_grid.get(0, 0).fg,
            Some(ratatui::style::Color::Rgb(255, 0, 0))
        );

        app.selected_menu = MenuItem::Color;
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert!(!app.color_enabled);

        assert!(app.update_frame(&feed));
        assert_eq!(app.ascii_grid.get(0, 0).fg, None);
    }

    #[test]
    fn camera_disconnect_requests_clean_exit() {
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        let feed = CameraFeed::default();
        feed.mark_disconnected();

        assert!(!app.update_frame(&feed));
        assert!(app.should_quit);
        assert_eq!(app.exit_reason, Some(AppExit::CameraLost));
    }

    #[test]
    fn photo_discard_returns_to_idle_and_clears_pending_capture() {
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        seed_camera_frame(&mut app);

        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::ConfirmSave);
        assert!(app.pending_capture.is_some());

        app.handle_key(key_event(KeyCode::Char('n'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraIdle);
        assert!(app.pending_capture.is_none());
    }

    fn wait_for_save(app: &mut App) {
        assert_eq!(app.screen, Screen::Saving);
        let feed = CameraFeed::default();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.screen == Screen::Saving {
            assert!(Instant::now() < deadline, "background save timed out");
            assert!(app.update_frame(&feed));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn photo_save_flow_back_navigation_typing_x_and_overwrite() {
        let temp_dir = tempfile::tempdir().unwrap();
        let sub_dir = temp_dir.path().join("photos");
        std::fs::create_dir(&sub_dir).unwrap();

        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        seed_camera_frame(&mut app);

        // Take photo -> ConfirmSave
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::ConfirmSave);

        // Open folder selector at temp_dir, verify 'x' returns to ConfirmSave, then enter again
        app.open_folder_selector_at(temp_dir.path().to_path_buf());
        assert_eq!(app.screen, Screen::FolderSelector);
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::ConfirmSave);

        app.open_folder_selector_at(temp_dir.path().to_path_buf());
        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        assert_eq!(app.browser.current_dir, sub_dir);

        // Enter selects current folder -> FileName
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FileName);

        // Esc goes back to FolderSelector; Enter returns to FileName
        app.handle_key(key_event(KeyCode::Esc, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FolderSelector);
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FileName);

        // Typing 'x' appends 'x' instead of leaving the screen
        for ch in ['p', 'i', 'x'] {
            app.handle_key(key_event(KeyCode::Char(ch), KeyEventKind::Press));
        }
        assert_eq!(app.screen, Screen::FileName);
        assert_eq!(app.name_input.input, "pix");

        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        wait_for_save(&mut app);
        assert_eq!(app.screen, Screen::CameraIdle);
        assert!(sub_dir.join("pix.cast").exists());
        assert!(sub_dir.join("pix.txt").exists());
        assert!(
            app.active_status_message()
                .is_some_and(|msg| msg.starts_with("Saved: "))
        );

        // Second save with the same name prompts overwrite
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        app.open_folder_selector_at(sub_dir.clone());
        assert!(app.browser.entries.is_empty()); // save folder selector hides files
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        for ch in ['p', 'i', 'x'] {
            app.handle_key(key_event(KeyCode::Char(ch), KeyEventKind::Press));
        }
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FileName);
        assert_eq!(app.name_input.overwrite_prompt, Some(ConfirmChoice::Yes));

        app.handle_key(key_event(KeyCode::Char('y'), KeyEventKind::Press));
        wait_for_save(&mut app);
        assert_eq!(app.screen, Screen::CameraIdle);
    }

    #[test]
    fn video_recording_locks_size_ignores_other_keys_and_saves_cast() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut app = App::new((60, 20), ColorSupport::TrueColor);
        let feed = CameraFeed::default();
        feed.push_frame(RawFrame {
            width: 8,
            height: 8,
            rgb: [0, 255, 0].repeat(64),
        });
        assert!(app.update_frame(&feed));
        let locked_w = app.ascii_grid.width;
        let locked_h = app.ascii_grid.height;

        // Start Video recording
        app.selected_menu = MenuItem::Video;
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraRecording);

        // Other keys including 'x' and arrows are ignored while recording
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Left, KeyEventKind::Press));
        assert!(!app.should_quit);
        assert_eq!(app.screen, Screen::CameraRecording);

        // Terminal resize does not change locked recording grid size
        app.handle_event(Event::Resize(80, 30));
        feed.push_frame(RawFrame {
            width: 8,
            height: 8,
            rgb: [0, 0, 255].repeat(64),
        });
        assert!(app.update_frame(&feed));
        assert_eq!(
            (app.ascii_grid.width, app.ascii_grid.height),
            (locked_w, locked_h)
        );

        // Enter stops recording -> ConfirmSave
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::ConfirmSave);
        assert!(matches!(
            app.pending_capture,
            Some(PendingCapture::Video(_))
        ));

        // Save to temp_dir
        app.open_folder_selector_at(temp_dir.path().to_path_buf());
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        for ch in ['c', 'l', 'i', 'p'] {
            app.handle_key(key_event(KeyCode::Char(ch), KeyEventKind::Press));
        }
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        wait_for_save(&mut app);
        assert_eq!(app.screen, Screen::CameraIdle);
        let saved = temp_dir.path().join("clip.cast");
        assert!(saved.exists());
        assert!(temp_dir.path().join("clip.mp4").exists());
        assert!(std::fs::read_to_string(&saved).unwrap().lines().count() >= 3);
    }

    #[test]
    fn open_selector_and_viewer_handle_txt_cast_and_corrupt_files() {
        let temp_dir = tempfile::tempdir().unwrap();
        let sub_dir = temp_dir.path().join("captures");
        std::fs::create_dir(&sub_dir).unwrap();

        std::fs::write(sub_dir.join("a_note.txt"), "hello ascii").unwrap();
        std::fs::write(
            sub_dir.join("b_good.cast"),
            "{\"version\":2,\"width\":4,\"height\":2}\n[0.0,\"o\",\"\\u001b[H@\"]\n",
        )
        .unwrap();
        std::fs::write(sub_dir.join("c_bad.cast"), "corrupt header").unwrap();

        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        app.open_file_selector_at(temp_dir.path().to_path_buf());
        assert_eq!(app.screen, Screen::OpenSelector);

        // Enter captures directory via Enter
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.browser.current_dir, sub_dir);

        // First file is a_note.txt -> Viewer -> x returns to OpenSelector
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::Viewer);
        assert!(matches!(app.viewer, Some(ViewerState::Text(ref t)) if t == "hello ascii"));
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::OpenSelector);
        assert!(app.viewer.is_none());

        // Move down to b_good.cast -> Viewer
        app.handle_key(key_event(KeyCode::Down, KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::Viewer);
        assert!(matches!(app.viewer, Some(ViewerState::Cast(_))));
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::OpenSelector);

        // Move down to c_bad.cast -> stays in OpenSelector with error
        app.handle_key(key_event(KeyCode::Down, KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::OpenSelector);
        assert_eq!(app.browser.error.as_deref(), Some("Cannot open this file."));

        // x returns to CameraIdle
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraIdle);
    }

    #[test]
    fn viewer_auto_pauses_when_resized_too_small_and_resumes_when_enlarged() {
        let temp_dir = tempfile::tempdir().unwrap();
        std::fs::write(
            temp_dir.path().join("video.cast"),
            "{\"version\":2,\"width\":45,\"height\":16}\n[0.0,\"o\",\"\\u001b[HA\"]\n[2.0,\"o\",\"\\u001b[HB\"]\n",
        )
        .unwrap();

        let mut app = App::new((60, 20), ColorSupport::TrueColor);
        app.open_file_selector_at(temp_dir.path().to_path_buf());
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::Viewer);

        {
            let Some(ViewerState::Cast(ref player)) = app.viewer else {
                panic!("expected Cast player");
            };
            assert!(player.is_playing());
        }

        // Resize smaller than 45x16 -> auto-pauses
        app.handle_event(Event::Resize(40, 15));
        {
            let Some(ViewerState::Cast(ref player)) = app.viewer else {
                panic!("expected Cast player");
            };
            assert!(player.is_paused());
        }

        // Enlarge back -> auto-resumes
        app.handle_event(Event::Resize(60, 20));
        {
            let Some(ViewerState::Cast(ref player)) = app.viewer else {
                panic!("expected Cast player");
            };
            assert!(player.is_playing());
        }

        // Space toggles manual pause
        app.handle_key(key_event(KeyCode::Char(' '), KeyEventKind::Press));
        {
            let Some(ViewerState::Cast(ref player)) = app.viewer else {
                panic!("expected Cast player");
            };
            assert!(player.is_paused());
        }

        // Enter on PlayPause resumes, then Right + Enter on Back returns to OpenSelector
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        {
            let Some(ViewerState::Cast(ref player)) = app.viewer else {
                panic!("expected Cast player");
            };
            assert!(player.is_playing());
        }

        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        assert_eq!(app.player_control, PlayerControl::Back);
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::OpenSelector);
        assert!(app.viewer.is_none());
    }

    #[test]
    fn save_write_error_returns_to_folder_selector_and_preserves_capture() {
        let temp_dir = tempfile::tempdir().unwrap();
        let missing_dir = temp_dir.path().join("missing");

        // Photo write failure
        let mut photo_app = App::new((40, 15), ColorSupport::TrueColor);
        seed_camera_frame(&mut photo_app);
        photo_app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        photo_app.open_folder_selector_at(temp_dir.path().to_path_buf());
        photo_app.name_input = FileNameState {
            save_dir: missing_dir.clone(),
            input: "snap".to_string(),
            focus: FileNameFocus::Name,
            formats: FormatSelection::default_for(CaptureKind::Photo),
            selected_format: 0,
            error: None,
            overwrite_prompt: None,
        };
        photo_app.screen = Screen::FileName;
        photo_app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        wait_for_save(&mut photo_app);
        assert_eq!(photo_app.screen, Screen::FolderSelector);
        assert!(
            photo_app
                .browser
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("Cannot write to folder:"))
        );
        assert!(matches!(
            photo_app.pending_capture,
            Some(PendingCapture::Photo(_))
        ));

        // Video write failure
        let mut video_app = App::new((40, 15), ColorSupport::TrueColor);
        seed_camera_frame(&mut video_app);
        video_app.selected_menu = MenuItem::Video;
        video_app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        video_app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        video_app.open_folder_selector_at(temp_dir.path().to_path_buf());
        video_app.name_input = FileNameState {
            save_dir: missing_dir,
            input: "clip".to_string(),
            focus: FileNameFocus::Name,
            formats: FormatSelection::default_for(CaptureKind::Video),
            selected_format: 0,
            error: None,
            overwrite_prompt: None,
        };
        video_app.screen = Screen::FileName;
        video_app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        wait_for_save(&mut video_app);
        assert_eq!(video_app.screen, Screen::FolderSelector);
        assert!(
            video_app
                .browser
                .error
                .as_deref()
                .is_some_and(|e| e.starts_with("Cannot write to folder:"))
        );
        assert!(matches!(
            video_app.pending_capture,
            Some(PendingCapture::Video(_))
        ));
    }

    #[test]
    fn timer_cycles_0_3_5_10_and_countdown_triggers_or_cancels() {
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        seed_camera_frame(&mut app);
        assert_eq!(app.timer_setting, TimerSetting::Off);

        app.selected_menu = MenuItem::Timer;
        for expected in [
            TimerSetting::Secs3,
            TimerSetting::Secs5,
            TimerSetting::Secs10,
            TimerSetting::Off,
            TimerSetting::Secs3,
        ] {
            app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
            assert_eq!(app.timer_setting, expected);
        }

        // Start photo countdown and cancel with x
        app.selected_menu = MenuItem::Photo;
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraCountdown);
        assert_eq!(
            app.countdown_info().map(|(k, _)| k),
            Some(CaptureKind::Photo)
        );
        app.handle_key(key_event(KeyCode::Char('x'), KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraIdle);
        assert!(app.countdown.is_none());

        // Fast-forward countdown expiry -> captures photo
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::CameraCountdown);
        app.countdown = Some(CountdownState {
            target: CaptureKind::Photo,
            ends_at: Instant::now() - Duration::from_millis(10),
        });
        assert!(app.update_frame(&CameraFeed::default()));
        assert_eq!(app.screen, Screen::ConfirmSave);
        assert!(matches!(
            app.pending_capture,
            Some(PendingCapture::Photo(_))
        ));
    }

    #[test]
    fn format_checkboxes_toggle_and_require_at_least_one_format() {
        let temp_dir = tempfile::tempdir().unwrap();
        let mut app = App::new((60, 20), ColorSupport::TrueColor);
        seed_camera_frame(&mut app);

        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        app.open_folder_selector_at(temp_dir.path().to_path_buf());
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FileName);

        for ch in ['s', 'h', 'o', 't'] {
            app.handle_key(key_event(KeyCode::Char(ch), KeyEventKind::Press));
        }

        // Move to format checkboxes and uncheck png, cast, txt
        app.handle_key(key_event(KeyCode::Down, KeyEventKind::Press));
        assert_eq!(app.name_input.focus, FileNameFocus::Formats);
        app.handle_key(key_event(KeyCode::Char(' '), KeyEventKind::Press)); // uncheck png
        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Char(' '), KeyEventKind::Press)); // uncheck cast
        app.handle_key(key_event(KeyCode::Right, KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Char(' '), KeyEventKind::Press)); // uncheck txt

        // Reject saving with zero formats selected
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        assert_eq!(app.screen, Screen::FileName);
        assert_eq!(
            app.name_input.error.as_deref(),
            Some("Select at least one format.")
        );

        // Re-check txt only and save
        app.handle_key(key_event(KeyCode::Char(' '), KeyEventKind::Press));
        app.handle_key(key_event(KeyCode::Enter, KeyEventKind::Press));
        wait_for_save(&mut app);
        assert_eq!(app.screen, Screen::CameraIdle);
        assert!(temp_dir.path().join("shot.txt").exists());
        assert!(!temp_dir.path().join("shot.png").exists());
        assert!(!temp_dir.path().join("shot.cast").exists());
    }
}
