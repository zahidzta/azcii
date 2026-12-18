use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use ratatui::style::Color;
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

use crate::ascii::{AsciiCell, AsciiGrid};

/// Environment metadata embedded in an asciicast v2 header.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CastEnv {
    #[serde(rename = "TERM")]
    pub term: String,
}

/// Header line of an asciicast v2 recording.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CastHeader {
    pub version: u8,
    pub width: u16,
    pub height: u16,
    #[serde(default)]
    pub timestamp: u64,
    #[serde(default)]
    pub env: Option<CastEnv>,
}

impl CastHeader {
    /// Creates a new asciicast v2 header using the current time and `TERM` environment.
    pub fn new(width: u16, height: u16) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let term = std::env::var("TERM")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "xterm-256color".to_string());

        Self {
            version: 2,
            width,
            height,
            timestamp,
            env: Some(CastEnv { term }),
        }
    }
}

/// Single output event decoded from an asciicast v2 recording.
#[derive(Debug, Clone, PartialEq)]
pub struct CastEvent {
    pub time: f64,
    pub data: String,
}

/// Parsed asciicast v2 recording ready for playback.
#[derive(Debug, Clone, PartialEq)]
pub struct CastRecording {
    pub header: CastHeader,
    pub events: Vec<CastEvent>,
}

#[inline]
fn normalize_fg(fg: Option<Color>) -> Option<Color> {
    match fg {
        Some(c @ (Color::Rgb(_, _, _) | Color::Indexed(_))) => Some(c),
        _ => None,
    }
}

fn write_sgr_transition(out: &mut String, last_fg: &mut Option<Color>, next_fg: Option<Color>) {
    if next_fg == *last_fg {
        return;
    }
    match next_fg {
        None => out.push_str("\x1b[0m"),
        Some(Color::Rgb(r, g, b)) => {
            let _ = write!(out, "\x1b[38;2;{r};{g};{b}m");
        }
        Some(Color::Indexed(idx)) => {
            let _ = write!(out, "\x1b[38;5;{idx}m");
        }
        Some(_) => {}
    }
    *last_fg = next_fg;
}

/// Formats an `AsciiGrid` as plain text without any ANSI escape sequences.
pub fn format_grid_plain(grid: &AsciiGrid) -> String {
    if grid.is_empty() {
        return String::new();
    }

    let mut out = String::with_capacity(usize::from(grid.height) * (usize::from(grid.width) + 1));
    for y in 0..grid.height {
        if y > 0 {
            out.push('\n');
        }
        for x in 0..grid.width {
            out.push(grid.get(x, y).ch);
        }
    }
    out
}

/// Formats an `AsciiGrid` as an asciicast output frame with cursor-home and minimal SGR codes.
pub fn format_grid_ansi(grid: &AsciiGrid) -> String {
    let mut out =
        String::with_capacity(3 + usize::from(grid.height) * (usize::from(grid.width) + 2));
    out.push_str("\x1b[H");

    let mut last_fg: Option<Color> = None;

    for y in 0..grid.height {
        if y > 0 {
            out.push_str("\r\n");
        }
        for x in 0..grid.width {
            let cell = grid.get(x, y);
            let fg = normalize_fg(cell.fg);
            write_sgr_transition(&mut out, &mut last_fg, fg);
            out.push(cell.ch);
        }
    }

    if last_fg.is_some() {
        out.push_str("\x1b[0m");
    }

    out
}

/// Formats only the cells that changed between `prev` and `next` using cursor positioning.
pub fn format_grid_diff(prev: &AsciiGrid, next: &AsciiGrid) -> String {
    if prev.is_empty() || prev.width != next.width || prev.height != next.height {
        return format_grid_ansi(next);
    }

    let mut out = String::new();
    let mut cursor: Option<(u16, u16)> = None;
    let mut last_fg: Option<Color> = None;

    for y in 0..next.height {
        for x in 0..next.width {
            let prev_cell = prev.get(x, y);
            let next_cell = next.get(x, y);
            let prev_fg = normalize_fg(prev_cell.fg);
            let next_fg = normalize_fg(next_cell.fg);

            if prev_cell.ch == next_cell.ch && prev_fg == next_fg {
                continue;
            }

            if cursor != Some((x, y)) {
                let _ = write!(out, "\x1b[{};{}H", y + 1, x + 1);
            }
            write_sgr_transition(&mut out, &mut last_fg, next_fg);
            out.push(next_cell.ch);
            cursor = Some((x + 1, y));
        }
    }

    if last_fg.is_some() {
        out.push_str("\x1b[0m");
    }

    out
}

fn write_header_line<W: Write>(writer: &mut W, header: &CastHeader) -> Result<()> {
    serde_json::to_writer(&mut *writer, header)?;
    writeln!(writer)?;
    Ok(())
}

fn write_event_line<W: Write>(writer: &mut W, elapsed_secs: f64, data: &str) -> Result<()> {
    let ts = (elapsed_secs.max(0.0) * 1000.0).round() / 1000.0;
    serde_json::to_writer(&mut *writer, &(ts, "o", data))?;
    writeln!(writer)?;
    Ok(())
}

/// Writes a single-frame asciicast v2 file representing a frozen photo.
pub fn write_photo_cast<W: Write>(
    writer: &mut W,
    width: u16,
    height: u16,
    ansi_frame: &str,
) -> Result<()> {
    let header = CastHeader::new(width, height);
    write_header_line(writer, &header)?;
    write_event_line(writer, 0.0, ansi_frame)?;
    Ok(())
}

/// Streams recorded video frames directly to an OS temporary file in differential asciicast v2 format.
pub struct CastRecorder {
    writer: BufWriter<NamedTempFile>,
    width: u16,
    height: u16,
    started_at: Instant,
    frame_count: usize,
    prev_grid: Option<AsciiGrid>,
}

impl std::fmt::Debug for CastRecorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CastRecorder")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("frame_count", &self.frame_count)
            .finish()
    }
}

impl CastRecorder {
    /// Creates a temp recording file and writes the asciicast v2 header.
    pub fn start(width: u16, height: u16) -> Result<Self> {
        let temp_file =
            NamedTempFile::new().context("Failed to create temporary recording file")?;
        let mut writer = BufWriter::new(temp_file);
        let header = CastHeader::new(width, height);
        write_header_line(&mut writer, &header)?;

        Ok(Self {
            writer,
            width,
            height,
            started_at: Instant::now(),
            frame_count: 0,
            prev_grid: None,
        })
    }

    /// Returns the fixed `(width, height)` captured at the start of the recording.
    #[cfg(test)]
    pub fn dimensions(&self) -> (u16, u16) {
        (self.width, self.height)
    }

    /// Returns the elapsed duration since recording started.
    pub fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }

    /// Appends one frame (full for frame 0, differential thereafter) to the temp asciicast stream.
    pub fn write_frame(&mut self, grid: &AsciiGrid) -> Result<()> {
        if let Some(prev) = self.prev_grid.as_mut() {
            let diff = format_grid_diff(prev, grid);
            if !diff.is_empty() {
                let elapsed_secs = self.started_at.elapsed().as_secs_f64();
                write_event_line(&mut self.writer, elapsed_secs, &diff)?;
                prev.clone_from(grid);
                self.frame_count += 1;
            }
        } else {
            let full = format_grid_ansi(grid);
            write_event_line(&mut self.writer, 0.0, &full)?;
            self.prev_grid = Some(grid.clone());
            self.frame_count += 1;
        }
        Ok(())
    }

    /// Flushes buffered writes and returns the underlying temporary file.
    pub fn finish(mut self) -> Result<NamedTempFile> {
        self.writer.flush()?;
        self.writer
            .into_inner()
            .map_err(|err| anyhow::anyhow!("Failed to finalize recording file: {}", err.error()))
    }
}

/// Reads and validates an asciicast v2 file from disk.
pub fn read_cast_file(path: &Path) -> Result<CastRecording> {
    let file = File::open(path).with_context(|| format!("Cannot open '{}'", path.display()))?;
    let reader = BufReader::new(file);

    let mut header: Option<CastHeader> = None;
    let mut events = Vec::new();

    for line_res in reader.lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if header.is_none() {
            let parsed: CastHeader =
                serde_json::from_str(trimmed).context("Invalid asciicast header")?;
            if parsed.version != 2 || parsed.width == 0 || parsed.height == 0 {
                bail!("Unsupported asciicast header");
            }
            header = Some(parsed);
            continue;
        }

        let (time, event_type, data): (f64, String, String) =
            serde_json::from_str(trimmed).context("Invalid asciicast event")?;
        if !time.is_finite() || time < 0.0 {
            bail!("Invalid asciicast timestamp");
        }
        if event_type == "o" {
            events.push(CastEvent { time, data });
        }
    }

    let Some(header) = header else {
        bail!("Empty asciicast file");
    };

    Ok(CastRecording { header, events })
}

/// Applies one asciicast `"o"` event payload onto a virtual terminal `AsciiGrid`.
pub fn apply_ansi_output(
    grid: &mut AsciiGrid,
    cursor: &mut (u16, u16),
    fg: &mut Option<Color>,
    data: &str,
) {
    let mut idx = 0usize;
    let bytes = data.as_bytes();

    while idx < data.len() {
        if bytes[idx] == 0x1b {
            if idx + 1 < data.len() && bytes[idx + 1] == b'[' {
                let mut scan = idx + 2;
                while scan < data.len() && (0x20..=0x3f).contains(&bytes[scan]) {
                    scan += 1;
                }
                if scan < data.len() && (0x40..=0x7e).contains(&bytes[scan]) {
                    let params = &data[idx + 2..scan];
                    let final_byte = bytes[scan];
                    match final_byte {
                        b'H' | b'f' => apply_cursor_position(params, grid, cursor),
                        b'm' => apply_sgr_params(params, fg),
                        b'J' if params == "2" || params == "3" => {
                            let blank = AsciiCell { ch: ' ', fg: None };
                            for y in 0..grid.height {
                                for x in 0..grid.width {
                                    grid.set(x, y, blank);
                                }
                            }
                        }
                        _ => {}
                    }
                    idx = scan + 1;
                    continue;
                }
            }
            idx += 1;
            continue;
        }

        let ch = data[idx..].chars().next().expect("idx is on char boundary");
        idx += ch.len_utf8();

        match ch {
            '\r' => {
                cursor.0 = 0;
            }
            '\n' => {
                cursor.1 = (cursor.1 + 1).min(grid.height.saturating_sub(1));
            }
            c if !c.is_control() && cursor.0 < grid.width && cursor.1 < grid.height => {
                grid.set(cursor.0, cursor.1, AsciiCell { ch: c, fg: *fg });
                cursor.0 = cursor.0.saturating_add(1);
            }
            _ => {}
        }
    }
}

fn apply_cursor_position(params: &str, grid: &AsciiGrid, cursor: &mut (u16, u16)) {
    let mut parts = params.split(';');
    let row = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(1);
    let col = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|&v| v > 0)
        .unwrap_or(1);

    let x = col.saturating_sub(1).min(grid.width.saturating_sub(1));
    let y = row.saturating_sub(1).min(grid.height.saturating_sub(1));
    *cursor = (x, y);
}

fn apply_sgr_params(params: &str, fg: &mut Option<Color>) {
    if params.is_empty() {
        *fg = None;
        return;
    }

    let codes: Vec<u16> = params
        .split(';')
        .map(|part| {
            if part.is_empty() {
                0
            } else {
                part.parse::<u16>().unwrap_or(0)
            }
        })
        .collect();

    let mut i = 0usize;
    while i < codes.len() {
        match codes[i] {
            0 | 39 => {
                *fg = None;
                i += 1;
            }
            38 => {
                if codes.get(i + 1) == Some(&2) && i + 4 < codes.len() {
                    let r = codes[i + 2].min(255) as u8;
                    let g = codes[i + 3].min(255) as u8;
                    let b = codes[i + 4].min(255) as u8;
                    *fg = Some(Color::Rgb(r, g, b));
                    i += 5;
                } else if codes.get(i + 1) == Some(&5) && i + 2 < codes.len() {
                    let idx = codes[i + 2].min(255) as u8;
                    *fg = Some(Color::Indexed(idx));
                    i += 3;
                } else {
                    i += 1;
                }
            }
            code @ 30..=37 => {
                *fg = Some(Color::Indexed((code - 30) as u8));
                i += 1;
            }
            code @ 90..=97 => {
                *fg = Some(Color::Indexed((code - 90 + 8) as u8));
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
}

/// Real-time, pausable playback state machine for an opened `.cast` recording.
#[derive(Debug, Clone)]
pub struct CastPlayer {
    recording: CastRecording,
    grid: AsciiGrid,
    cursor: (u16, u16),
    fg: Option<Color>,
    next_event: usize,
    elapsed: Duration,
    last_tick: Option<Instant>,
    user_paused: bool,
    size_paused: bool,
}

impl CastPlayer {
    /// Initializes a player and immediately renders any events at timestamp `0.0`.
    pub fn new(recording: CastRecording) -> Self {
        let grid = AsciiGrid::filled(recording.header.width, recording.header.height);
        let mut player = Self {
            recording,
            grid,
            cursor: (0, 0),
            fg: None,
            next_event: 0,
            elapsed: Duration::ZERO,
            last_tick: Some(Instant::now()),
            user_paused: false,
            size_paused: false,
        };
        player.apply_events_up_to_elapsed();
        if player.is_finished() {
            player.last_tick = None;
        }
        player
    }

    /// Returns the recording dimensions `(width, height)` declared in the header.
    pub fn dimensions(&self) -> (u16, u16) {
        (self.recording.header.width, self.recording.header.height)
    }

    /// Returns the current reconstructed ASCII grid.
    pub fn grid(&self) -> &AsciiGrid {
        &self.grid
    }

    /// Returns whether the opened recording contains multiple frames (video vs still photo).
    pub fn is_video(&self) -> bool {
        self.recording.events.len() > 1
    }

    /// Returns whether all events in the recording have been played.
    pub fn is_finished(&self) -> bool {
        self.next_event >= self.recording.events.len()
    }

    /// Returns whether playback is paused either manually or because the terminal is too small.
    pub fn is_paused(&self) -> bool {
        self.user_paused || self.size_paused
    }

    /// Returns whether playback is actively advancing right now.
    pub fn is_playing(&self) -> bool {
        !self.is_paused() && !self.is_finished()
    }

    /// Returns the current playback elapsed time.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// Returns the timestamp of the final event in the recording.
    pub fn total_duration(&self) -> Duration {
        self.recording
            .events
            .last()
            .map_or(Duration::ZERO, |event| {
                Duration::from_secs_f64(event.time.max(0.0))
            })
    }

    /// Pauses or resumes playback automatically when the terminal size becomes too small or fits again.
    pub fn set_size_paused(&mut self, paused: bool) {
        if paused {
            self.size_paused = true;
            self.last_tick = None;
        } else if self.size_paused {
            self.size_paused = false;
            if !self.user_paused && !self.is_finished() {
                self.last_tick = Some(Instant::now());
            }
        }
    }

    /// Toggles manual pause/play, restarting from the beginning if playback already finished.
    pub fn toggle_pause(&mut self) {
        if !self.is_video() {
            return;
        }
        if self.is_finished() {
            self.restart();
            return;
        }
        self.user_paused = !self.user_paused;
        self.last_tick = if self.is_paused() {
            None
        } else {
            Some(Instant::now())
        };
    }

    /// Resets playback to timestamp `0.0` and starts playing (unless size-paused).
    pub fn restart(&mut self) {
        self.grid = AsciiGrid::filled(self.recording.header.width, self.recording.header.height);
        self.cursor = (0, 0);
        self.fg = None;
        self.next_event = 0;
        self.elapsed = Duration::ZERO;
        self.user_paused = false;
        self.last_tick = if self.size_paused {
            None
        } else {
            Some(Instant::now())
        };
        self.apply_events_up_to_elapsed();
        if self.is_finished() {
            self.last_tick = None;
        }
    }

    /// Advances playback up to the current wall-clock time unless paused or finished.
    pub fn advance(&mut self) {
        if self.is_paused() || self.is_finished() {
            self.last_tick = None;
            return;
        }

        let now = Instant::now();
        if let Some(prev) = self.last_tick {
            self.elapsed += now.saturating_duration_since(prev);
        }
        self.last_tick = Some(now);
        self.apply_events_up_to_elapsed();

        if self.is_finished() {
            self.last_tick = None;
        }
    }

    #[cfg(test)]
    pub fn advance_by(&mut self, delta: Duration) {
        if !self.is_paused() && !self.is_finished() {
            self.elapsed += delta;
            self.apply_events_up_to_elapsed();
            if self.is_finished() {
                self.last_tick = None;
            }
        }
    }

    #[cfg(test)]
    pub fn advance_to(&mut self, elapsed_secs: f64) {
        self.elapsed = Duration::from_secs_f64(elapsed_secs.max(0.0));
        self.apply_events_up_to_elapsed();
    }

    fn apply_events_up_to_elapsed(&mut self) {
        let elapsed_secs = self.elapsed.as_secs_f64();
        while self.next_event < self.recording.events.len()
            && self.recording.events[self.next_event].time <= elapsed_secs
        {
            let data = &self.recording.events[self.next_event].data;
            apply_ansi_output(&mut self.grid, &mut self.cursor, &mut self.fg, data);
            self.next_event += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_grid() -> AsciiGrid {
        AsciiGrid {
            width: 3,
            height: 2,
            cells: vec![
                AsciiCell {
                    ch: 'A',
                    fg: Some(Color::Rgb(255, 0, 0)),
                },
                AsciiCell {
                    ch: 'B',
                    fg: Some(Color::Rgb(255, 0, 0)),
                },
                AsciiCell { ch: 'C', fg: None },
                AsciiCell {
                    ch: 'D',
                    fg: Some(Color::Indexed(42)),
                },
                AsciiCell { ch: 'E', fg: None },
                AsciiCell { ch: 'F', fg: None },
            ],
        }
    }

    #[test]
    fn format_grid_plain_has_no_escape_codes() {
        let plain = format_grid_plain(&sample_grid());
        assert_eq!(plain, "ABC\nDEF");
        assert!(!plain.contains('\x1b'));
    }

    #[test]
    fn format_grid_ansi_minimizes_sgr_transitions_and_resets() {
        let ansi = format_grid_ansi(&sample_grid());
        assert_eq!(
            ansi,
            "\x1b[H\x1b[38;2;255;0;0mAB\x1b[0mC\r\n\x1b[38;5;42mD\x1b[0mEF"
        );

        let all_colored = AsciiGrid {
            width: 2,
            height: 1,
            cells: vec![
                AsciiCell {
                    ch: '@',
                    fg: Some(Color::Rgb(1, 2, 3)),
                },
                AsciiCell {
                    ch: '#',
                    fg: Some(Color::Rgb(1, 2, 3)),
                },
            ],
        };
        assert_eq!(
            format_grid_ansi(&all_colored),
            "\x1b[H\x1b[38;2;1;2;3m@#\x1b[0m"
        );
    }

    #[test]
    fn format_grid_diff_emits_only_changes_and_round_trips() {
        let prev = sample_grid();
        assert_eq!(format_grid_diff(&prev, &prev), "");

        let mut next = prev.clone();
        next.set(
            2,
            0,
            AsciiCell {
                ch: 'Z',
                fg: Some(Color::Rgb(10, 20, 30)),
            },
        );
        next.set(1, 1, AsciiCell { ch: '@', fg: None });

        let diff = format_grid_diff(&prev, &next);
        assert_eq!(diff, "\x1b[1;3H\x1b[38;2;10;20;30mZ\x1b[2;2H\x1b[0m@");

        let mut reconstructed = prev.clone();
        let mut cursor = (0, 0);
        let mut fg = None;
        apply_ansi_output(&mut reconstructed, &mut cursor, &mut fg, &diff);
        assert_eq!(reconstructed, next);
    }

    #[test]
    fn write_photo_cast_outputs_valid_asciicast_v2() {
        let mut buf = Vec::new();
        let ansi = format_grid_ansi(&sample_grid());
        write_photo_cast(&mut buf, 3, 2, &ansi).expect("photo cast write should succeed");

        let text = String::from_utf8(buf).expect("cast should be valid utf8");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);

        let header: CastHeader = serde_json::from_str(lines[0]).expect("valid header json");
        assert_eq!(header.version, 2);
        assert_eq!(header.width, 3);
        assert_eq!(header.height, 2);

        let event: (f64, String, String) =
            serde_json::from_str(lines[1]).expect("valid event json");
        assert_eq!(event.0, 0.0);
        assert_eq!(event.1, "o");
        assert_eq!(event.2, ansi);
    }

    #[test]
    fn cast_recorder_and_player_round_trip_differential_frames() {
        let mut recorder = CastRecorder::start(3, 2).expect("recorder should start");
        assert_eq!(recorder.dimensions(), (3, 2));

        let frame0 = sample_grid();
        let mut frame1 = frame0.clone();
        frame1.set(0, 0, AsciiCell { ch: '*', fg: None });
        frame1.set(
            2,
            1,
            AsciiCell {
                ch: '#',
                fg: Some(Color::Rgb(0, 255, 128)),
            },
        );

        recorder
            .write_frame(&frame0)
            .expect("frame 0 write should pass");
        std::thread::sleep(Duration::from_millis(5));
        recorder
            .write_frame(&frame1)
            .expect("frame 1 write should pass");

        let temp = recorder.finish().expect("finish should succeed");
        let temp_path = temp.path().to_path_buf();
        let recording = read_cast_file(&temp_path).expect("recording should parse");
        assert_eq!(recording.events.len(), 2);
        assert_eq!(recording.events[0].time, 0.0);
        assert!(recording.events[1].time >= 0.0);

        let mut player = CastPlayer::new(recording.clone());
        assert_eq!(player.dimensions(), (3, 2));
        assert_eq!(player.grid(), &frame0);

        player.advance_to(recording.events[1].time + 0.001);
        assert_eq!(player.grid(), &frame1);

        drop(temp);
        assert!(!temp_path.exists());
    }

    #[test]
    fn read_cast_file_rejects_invalid_headers_and_corrupt_lines() {
        let dir = tempfile::tempdir().unwrap();

        let empty = dir.path().join("empty.cast");
        std::fs::write(&empty, "").unwrap();
        assert!(read_cast_file(&empty).is_err());

        let v1 = dir.path().join("v1.cast");
        std::fs::write(&v1, "{\"version\":1,\"width\":10,\"height\":5}\n").unwrap();
        assert!(read_cast_file(&v1).is_err());

        let zero_dims = dir.path().join("zero.cast");
        std::fs::write(&zero_dims, "{\"version\":2,\"width\":0,\"height\":5}\n").unwrap();
        assert!(read_cast_file(&zero_dims).is_err());

        let corrupt_event = dir.path().join("corrupt.cast");
        std::fs::write(
            &corrupt_event,
            "{\"version\":2,\"width\":10,\"height\":5}\nnot json\n",
        )
        .unwrap();
        assert!(read_cast_file(&corrupt_event).is_err());
    }

    fn sample_video_recording() -> CastRecording {
        CastRecording {
            header: CastHeader {
                version: 2,
                width: 2,
                height: 1,
                timestamp: 0,
                env: None,
            },
            events: vec![
                CastEvent {
                    time: 0.0,
                    data: "\x1b[HA".to_string(),
                },
                CastEvent {
                    time: 1.0,
                    data: "\x1b[HB".to_string(),
                },
                CastEvent {
                    time: 2.0,
                    data: "\x1b[HC".to_string(),
                },
            ],
        }
    }

    #[test]
    fn size_pause_freezes_playback_and_resumes_when_unpaused() {
        let mut player = CastPlayer::new(sample_video_recording());
        assert!(player.is_playing());
        assert_eq!(player.grid().get(0, 0).ch, 'A');

        player.set_size_paused(true);
        assert!(player.is_paused());
        player.advance_by(Duration::from_secs(5));
        assert_eq!(player.grid().get(0, 0).ch, 'A');
        assert_eq!(player.elapsed(), Duration::ZERO);

        player.set_size_paused(false);
        assert!(player.is_playing());
        player.advance_by(Duration::from_secs(1));
        assert_eq!(player.grid().get(0, 0).ch, 'B');
    }

    #[test]
    fn manual_pause_stays_paused_across_size_pause_toggle() {
        let mut player = CastPlayer::new(sample_video_recording());
        player.toggle_pause();
        assert!(player.is_paused());

        player.set_size_paused(true);
        assert!(player.is_paused());
        player.set_size_paused(false);
        assert!(player.is_paused());

        player.toggle_pause();
        assert!(player.is_playing());
    }

    #[test]
    fn toggle_pause_at_end_restarts_video_playback() {
        let mut player = CastPlayer::new(sample_video_recording());
        player.advance_by(Duration::from_secs(3));
        assert!(player.is_finished());
        assert!(!player.is_playing());
        assert_eq!(player.grid().get(0, 0).ch, 'C');

        player.toggle_pause();
        assert!(player.is_playing());
        assert!(!player.is_finished());
        assert_eq!(player.elapsed(), Duration::ZERO);
        assert_eq!(player.grid().get(0, 0).ch, 'A');
    }
}
