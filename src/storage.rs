use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use tempfile::NamedTempFile;

use crate::ascii::AsciiGrid;
use crate::cast::write_photo_cast;
use crate::media;

/// Kind of entry displayed in the folder/file browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Directory,
    CastFile,
    TextFile,
}

/// Directory or openable file entry returned by storage listings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserEntry {
    pub path: PathBuf,
    pub kind: EntryKind,
}

/// Thread-safe progress counter shared between a background save job and the UI loop.
#[derive(Debug)]
pub struct SaveProgress {
    completed: AtomicUsize,
    total: AtomicUsize,
}

impl SaveProgress {
    /// Creates a new progress tracker with at least one total step.
    pub fn new(total: usize) -> Self {
        Self {
            completed: AtomicUsize::new(0),
            total: AtomicUsize::new(total.max(1)),
        }
    }

    /// Updates the total step count (clamped to at least 1).
    pub fn set_total(&self, total: usize) {
        self.total.store(total.max(1), Ordering::Relaxed);
    }

    /// Advances completed steps by 1.
    pub fn increment(&self) {
        self.completed.fetch_add(1, Ordering::Relaxed);
    }

    /// Sets completed steps explicitly.
    #[cfg(test)]
    pub fn set_completed(&self, completed: usize) {
        self.completed.store(completed, Ordering::Relaxed);
    }

    /// Returns progress as a ratio clamped to `0.0..=1.0`.
    pub fn ratio(&self) -> f64 {
        let total = self.total.load(Ordering::Relaxed).max(1) as f64;
        let completed = self.completed.load(Ordering::Relaxed) as f64;
        (completed / total).clamp(0.0, 1.0)
    }

    /// Returns progress rounded to an integer percentage `0..=100`.
    pub fn percent(&self) -> u8 {
        (self.ratio() * 100.0).round() as u8
    }
}

/// Selected output formats when saving a photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhotoFormatSelection {
    pub png: bool,
    pub cast: bool,
    pub txt: bool,
}

impl Default for PhotoFormatSelection {
    fn default() -> Self {
        Self {
            png: true,
            cast: true,
            txt: true,
        }
    }
}

impl PhotoFormatSelection {
    /// Returns whether at least one photo output format is enabled.
    pub fn any_selected(self) -> bool {
        self.png || self.cast || self.txt
    }

    fn selected_count(self) -> usize {
        usize::from(self.png) + usize::from(self.cast) + usize::from(self.txt)
    }
}

/// Selected output formats when saving a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFormatSelection {
    pub mp4: bool,
    pub cast: bool,
}

impl Default for VideoFormatSelection {
    fn default() -> Self {
        Self {
            mp4: true,
            cast: true,
        }
    }
}

impl VideoFormatSelection {
    /// Returns whether at least one video output format is enabled.
    pub fn any_selected(self) -> bool {
        self.mp4 || self.cast
    }
}

/// Lists only subdirectories inside `dir`, sorted case-insensitively.
pub fn list_directory_entries(dir: &Path) -> Result<Vec<BrowserEntry>> {
    let mut entries = Vec::new();
    for entry in
        fs::read_dir(dir).with_context(|| format!("Cannot read directory '{}'", dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) || path.is_dir();
        if is_dir {
            entries.push(BrowserEntry {
                path,
                kind: EntryKind::Directory,
            });
        }
    }

    entries.sort_by_cached_key(|entry| {
        entry
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });

    Ok(entries)
}

/// Lists only subdirectories (first) and `.cast`/`.txt` files (second) inside `dir`.
pub fn list_openable_entries(dir: &Path) -> Result<Vec<BrowserEntry>> {
    let mut entries = Vec::new();
    for entry in
        fs::read_dir(dir).with_context(|| format!("Cannot read directory '{}'", dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) || path.is_dir();

        if is_dir {
            entries.push(BrowserEntry {
                path,
                kind: EntryKind::Directory,
            });
            continue;
        }

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        match ext.as_deref() {
            Some("cast") => entries.push(BrowserEntry {
                path,
                kind: EntryKind::CastFile,
            }),
            Some("txt") => entries.push(BrowserEntry {
                path,
                kind: EntryKind::TextFile,
            }),
            _ => {}
        }
    }

    entries.sort_by_cached_key(|entry| {
        let rank = if entry.kind == EntryKind::Directory {
            0u8
        } else {
            1u8
        };
        let name = entry
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        (rank, name)
    });

    Ok(entries)
}

/// Reads a plain-text `.txt` capture file from disk.
pub fn read_text_file(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("Cannot read '{}'", path.display()))
}

/// Returns whether `ch` is permitted in a user-entered file name stem.
pub fn is_valid_filename_char(ch: char) -> bool {
    !ch.is_control() && !matches!(ch, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*')
}

/// Validates and trims a file name stem entered by the user.
pub fn validate_filename(raw: &str) -> std::result::Result<&str, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("File name cannot be empty.");
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Invalid file name.");
    }
    if !trimmed.chars().all(is_valid_filename_char) {
        return Err("File name contains invalid characters.");
    }
    Ok(trimmed)
}

/// Returns the `.cast` path for a capture in `dir`.
pub fn cast_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.cast"))
}

/// Returns the `.txt` path for a photo in `dir`.
pub fn txt_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.txt"))
}

/// Returns the `.png` path for a photo in `dir`.
pub fn png_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.png"))
}

/// Returns the `.mp4` path for a video in `dir`.
pub fn mp4_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}.mp4"))
}

/// Returns whether saving the selected photo formats in `dir` would overwrite an existing file.
pub fn target_exists_for_photo_formats(
    dir: &Path,
    stem: &str,
    formats: PhotoFormatSelection,
) -> bool {
    (formats.png && png_path(dir, stem).exists())
        || (formats.cast && cast_path(dir, stem).exists())
        || (formats.txt && txt_path(dir, stem).exists())
}

/// Returns whether saving the selected video formats in `dir` would overwrite an existing file.
pub fn target_exists_for_video_formats(
    dir: &Path,
    stem: &str,
    formats: VideoFormatSelection,
) -> bool {
    (formats.mp4 && mp4_path(dir, stem).exists()) || (formats.cast && cast_path(dir, stem).exists())
}

/// Saves a frozen photo in the selected formats (`png`, `cast`, `txt`), updating `progress`.
pub fn save_photo_formats_with_progress(
    dir: &Path,
    stem: &str,
    grid: &AsciiGrid,
    ansi_frame: &str,
    plain_text: &str,
    formats: PhotoFormatSelection,
    progress: Option<&SaveProgress>,
) -> Result<Vec<PathBuf>> {
    if !formats.any_selected() {
        bail!("Select at least one format.");
    }

    if let Some(p) = progress {
        p.set_total(formats.selected_count());
    }

    let mut saved = Vec::new();

    if formats.png {
        let path = png_path(dir, stem);
        media::save_grid_as_png(grid, &path)?;
        saved.push(path);
        if let Some(p) = progress {
            p.increment();
        }
    }

    if formats.cast {
        let path = cast_path(dir, stem);
        let cast_file =
            File::create(&path).with_context(|| format!("Cannot create '{}'", path.display()))?;
        let mut cast_writer = BufWriter::new(cast_file);
        write_photo_cast(&mut cast_writer, grid.width, grid.height, ansi_frame)?;
        std::io::Write::flush(&mut cast_writer)?;
        saved.push(path);
        if let Some(p) = progress {
            p.increment();
        }
    }

    if formats.txt {
        let path = txt_path(dir, stem);
        fs::write(&path, plain_text)
            .with_context(|| format!("Cannot write '{}'", path.display()))?;
        saved.push(path);
        if let Some(p) = progress {
            p.increment();
        }
    }

    Ok(saved)
}

/// Saves a frozen photo in the selected formats without progress tracking.
#[cfg(test)]
pub fn save_photo_formats(
    dir: &Path,
    stem: &str,
    grid: &AsciiGrid,
    ansi_frame: &str,
    plain_text: &str,
    formats: PhotoFormatSelection,
) -> Result<Vec<PathBuf>> {
    save_photo_formats_with_progress(dir, stem, grid, ansi_frame, plain_text, formats, None)
}

/// Saves a recorded video in the selected formats (`mp4`, `cast`), updating `progress`.
///
/// On failure, returns the intact `NamedTempFile` alongside the error so the user can retry.
pub fn save_video_formats_with_progress(
    temp_file: NamedTempFile,
    dir: &Path,
    stem: &str,
    formats: VideoFormatSelection,
    progress: Option<&SaveProgress>,
) -> std::result::Result<Vec<PathBuf>, (NamedTempFile, anyhow::Error)> {
    if !formats.any_selected() {
        return Err((temp_file, anyhow::anyhow!("Select at least one format.")));
    }

    let mut saved = Vec::new();
    let cast_step = usize::from(formats.cast);

    if formats.mp4 {
        let dest = mp4_path(dir, stem);
        if let Err(err) =
            media::export_cast_to_mp4_with_progress(temp_file.path(), &dest, cast_step, progress)
        {
            return Err((temp_file, err));
        }
        saved.push(dest);
    } else if let Some(p) = progress {
        p.set_total(cast_step.max(1));
    }

    if formats.cast {
        let dest = cast_path(dir, stem);
        match temp_file.persist(&dest) {
            Ok(_) => saved.push(dest),
            Err(persist_err) => {
                if let Err(copy_err) = fs::copy(persist_err.file.path(), &dest) {
                    return Err((persist_err.file, copy_err.into()));
                }
                drop(persist_err.file);
                saved.push(dest);
            }
        }
        if let Some(p) = progress {
            p.increment();
        }
    } else {
        drop(temp_file);
    }

    Ok(saved)
}

/// Saves a recorded video in the selected formats without progress tracking.
#[cfg(test)]
pub fn save_video_formats(
    temp_file: NamedTempFile,
    dir: &Path,
    stem: &str,
    formats: VideoFormatSelection,
) -> std::result::Result<Vec<PathBuf>, (NamedTempFile, anyhow::Error)> {
    save_video_formats_with_progress(temp_file, dir, stem, formats, None)
}

/// Formats a concise `Saved: ...` status message for one or more saved files.
pub fn format_saved_summary(paths: &[PathBuf]) -> String {
    match paths {
        [] => "Saved.".to_string(),
        [only] => format!("Saved: {}", only.display()),
        [first, ..] => {
            let exts: Vec<String> = paths
                .iter()
                .filter_map(|p| p.extension().map(|e| format!(".{}", e.to_string_lossy())))
                .collect();
            let base = first.with_extension("");
            format!("Saved: {} ({})", base.display(), exts.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ascii::AsciiCell;
    use crate::cast::{CastRecorder, format_grid_ansi, format_grid_plain};

    #[test]
    fn list_directory_and_openable_entries_filter_strictly() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("zeta")).unwrap();
        fs::create_dir(root.path().join("Alpha")).unwrap();
        fs::write(root.path().join("movie.CAST"), "").unwrap();
        fs::write(root.path().join("ascii.txt"), "hi").unwrap();
        fs::write(root.path().join("pic.png"), "png").unwrap();
        fs::write(root.path().join("clip.mp4"), "mp4").unwrap();
        fs::write(root.path().join("notes.md"), "md").unwrap();

        let dir_only = list_directory_entries(root.path()).unwrap();
        let dir_names: Vec<String> = dir_only
            .iter()
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(dir_names, vec!["Alpha", "zeta"]);

        let openable = list_openable_entries(root.path()).unwrap();
        let summary: Vec<(EntryKind, String)> = openable
            .iter()
            .map(|e| {
                (
                    e.kind,
                    e.path.file_name().unwrap().to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                (EntryKind::Directory, "Alpha".to_string()),
                (EntryKind::Directory, "zeta".to_string()),
                (EntryKind::TextFile, "ascii.txt".to_string()),
                (EntryKind::CastFile, "movie.CAST".to_string()),
            ]
        );
    }

    #[test]
    fn save_progress_reports_bounded_percentages() {
        let progress = SaveProgress::new(4);
        assert_eq!(progress.percent(), 0);
        progress.increment();
        assert_eq!(progress.percent(), 25);
        progress.set_completed(2);
        assert_eq!(progress.percent(), 50);
        progress.set_completed(10);
        assert_eq!(progress.percent(), 100);
    }

    #[test]
    fn validate_filename_checks_empty_dots_and_illegal_chars() {
        assert!(validate_filename("").is_err());
        assert!(validate_filename("   ").is_err());
        assert!(validate_filename(".").is_err());
        assert!(validate_filename("..").is_err());
        assert!(validate_filename("bad/name").is_err());
        assert!(validate_filename("bad\\name").is_err());
        assert!(validate_filename("bad:name").is_err());
        assert!(validate_filename("bad*name").is_err());
        assert_eq!(validate_filename("  my_photo_1  "), Ok("my_photo_1"));
    }

    #[test]
    fn save_photo_formats_writes_selected_outputs_and_checks_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let grid = AsciiGrid {
            width: 2,
            height: 1,
            cells: vec![
                AsciiCell { ch: '@', fg: None },
                AsciiCell { ch: '#', fg: None },
            ],
        };
        let ansi = format_grid_ansi(&grid);
        let plain = format_grid_plain(&grid);

        let png_only = PhotoFormatSelection {
            png: true,
            cast: false,
            txt: false,
        };
        let saved = save_photo_formats(dir.path(), "snap", &grid, &ansi, &plain, png_only).unwrap();
        assert_eq!(saved.len(), 1);
        assert!(png_path(dir.path(), "snap").exists());
        assert!(!cast_path(dir.path(), "snap").exists());
        assert!(!txt_path(dir.path(), "snap").exists());

        assert!(target_exists_for_photo_formats(
            dir.path(),
            "snap",
            png_only
        ));
        assert!(!target_exists_for_photo_formats(
            dir.path(),
            "snap",
            PhotoFormatSelection {
                png: false,
                cast: true,
                txt: true,
            }
        ));

        let saved_all = save_photo_formats(
            dir.path(),
            "full",
            &grid,
            &ansi,
            &plain,
            PhotoFormatSelection::default(),
        )
        .unwrap();
        assert_eq!(saved_all.len(), 3);
        assert!(png_path(dir.path(), "full").exists());
        assert!(cast_path(dir.path(), "full").exists());
        assert!(txt_path(dir.path(), "full").exists());
        assert!(format_saved_summary(&saved_all).contains("(.png, .cast, .txt)"));
    }

    #[test]
    fn save_video_formats_exports_mp4_cast_and_preserves_temp_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let mut frame0 = AsciiGrid::filled(4, 2);
        frame0.set(0, 0, AsciiCell { ch: '@', fg: None });
        let mut frame1 = frame0.clone();
        frame1.set(3, 1, AsciiCell { ch: '#', fg: None });

        let mut rec = CastRecorder::start(4, 2).unwrap();
        rec.write_frame(&frame0).unwrap();
        rec.write_frame(&frame1).unwrap();
        let temp = rec.finish().unwrap();

        let progress = SaveProgress::new(1);
        let saved = save_video_formats_with_progress(
            temp,
            dir.path(),
            "clip",
            VideoFormatSelection::default(),
            Some(&progress),
        )
        .expect("video save should succeed");
        assert_eq!(saved.len(), 2);
        assert_eq!(progress.percent(), 100);
        assert!(mp4_path(dir.path(), "clip").exists());
        assert!(cast_path(dir.path(), "clip").exists());
        assert!(target_exists_for_video_formats(
            dir.path(),
            "clip",
            VideoFormatSelection {
                mp4: true,
                cast: false,
            }
        ));

        // Failing destination preserves the temp file.
        let mut rec2 = CastRecorder::start(4, 2).unwrap();
        rec2.write_frame(&frame0).unwrap();
        let temp2 = rec2.finish().unwrap();
        let missing_dir = dir.path().join("missing");
        let err = save_video_formats(temp2, &missing_dir, "clip", VideoFormatSelection::default());
        assert!(err.is_err());
        let (returned_temp, _) = err.unwrap_err();
        assert!(returned_temp.path().exists());
    }
}
