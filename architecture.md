# Architecture

This document describes the architecture, data flows, state machine, and core invariants of **azcii**. All contributors are expected to read this guide before making changes.

---

## 1. Overview & Execution Model

`azcii` is a Rust terminal camera that captures webcam frames, renders them as live mirrored ASCII art, records/plays back differential asciicast v2 (`.cast`) files, and exports photos/videos to `.png`, `.mp4`, `.cast`, and plain `.txt`.

At runtime, the application uses three execution contexts:

1. **Capture thread (`"azcii-camera"`)**: owns the native `nokhwa::Camera`, reads frames continuously, decodes them to RGB24, and overwrites a single shared slot (`Arc<Mutex<Option<RawFrame>>>`). Older unread frames are always dropped to keep latency low.
2. **Main thread (~30 fps event loop)**: reads `crossterm` events, updates the `App` state machine, converts the latest frame into an `AsciiGrid`, advances playback or polls save jobs, and draws the active screen with `ratatui`.
3. **Export worker thread (`"azcii-save"`, on demand)**: spawned when saving a photo or video so PNG rasterization and H.264/MP4 transcoding never freeze the terminal UI. Progress is shared back to the main thread through an atomic `SaveProgress` counter and a bounded `mpsc::sync_channel(1)`.

```text
+-------------------+     latest RawFrame      +---------------------------------------+
|  Camera thread    | -----------------------> |  Main thread (~30 fps event loop)     |
|  "azcii-camera"   |  Arc<Mutex<Option<...>>> |                                       |
+-------------------+                          |  input -> App state -> AsciiRenderer  |
                                               |                  |         |          |
                                               |                  |         v          |
                                               |                  |    ratatui UI      |
                                               |                  v                    |
                                               |           CastRecorder (temp file)    |
                                               +------------------+--------------------+
                                                                  |
                                                  spawn on save   |  SaveProgress (atomics)
                                                                  v  mpsc result channel
                                               +------------------+--------------------+
                                               |  Save worker ("azcii-save")           |
                                               |  PNG / H.264 MP4 / .cast / .txt       |
                                               +---------------------------------------+
```

---

## 2. Project Structure & Module Responsibilities

```text
azcii/
├── Cargo.toml
├── Cargo.lock
├── dist-workspace.toml
├── README.md
├── architecture.md
├── LICENSE
├── .github/
│   └── workflows/
│       ├── ci.yml
│       ├── pages.yml
│       └── release.yml
├── landing-page/
│   ├── index.html
│   ├── styles.css
│   ├── script.js
│   └── media/
└── src/
    ├── main.rs
    ├── app.rs
    ├── camera.rs
    ├── ascii.rs
    ├── cast.rs
    ├── media.rs
    ├── storage.rs
    └── ui/
        ├── mod.rs
        ├── camera_view.rs
        ├── confirm.rs
        ├── browser.rs
        ├── name_input.rs
        ├── saving.rs
        └── player.rs
```

| Path | Responsibility |
|---|---|
| `src/main.rs` | Entry point. Starts the camera before entering raw mode, installs the panic hook, manages the RAII `TerminalSession`, runs the event loop, and restores the terminal before printing post-exit errors (`Camera lost.`). |
| `src/app.rs` | Core application state (`App`), environment color detection (`ColorSupport`), `Screen` state machine, ~30 fps event loop, keyboard handling (including Windows release filtering), countdown timer, background `SaveJob` coordination, and viewer auto-pause logic. |
| `src/camera.rs` | Native webcam access via `nokhwa` (`input-msmf` on Windows, `input-v4l` on Linux, `input-avfoundation` on macOS). Requests MJPEG `640x480 @ 30 fps` with fallback chain, exposes `CameraFeed`, classifies startup errors, and signals runtime disconnects. |
| `src/ascii.rs` | Fast RGB-to-ASCII conversion using `fast_image_resize` (`FilterType::Box`), 2:1 cell aspect-ratio correction, horizontal mirror mode, compile-time Rec. 709 `BRIGHTNESS_LUT` over ` .:-=+*#%@`, reusable pixel/`AsciiGrid` buffers, and Monochrome / ANSI 256 / Truecolor output. |
| `src/cast.rs` | Asciicast v2 (`.cast`) writer and reader. Streams uncompressed differential frames (`format_grid_diff`) to an OS temp file (`CastRecorder`), parses `.cast` files (`read_cast_file`), interprets ANSI output onto a virtual grid (`apply_ansi_output`), and provides the pausable `CastPlayer`. |
| `src/media.rs` | Embedded 8×16 monospace bitmap font rasterizer, RGB8 PNG export (`png`), Annex-B → AVCC NAL unit splitter, automatic 1080p aspect-preserving downscaling for oversized grids, and H.264/AVC MP4 transcoding (`openh264` + `mp4`) with per-frame progress reporting. |
| `src/storage.rs` | Strictly filtered directory listings (`list_directory_entries` for save, `list_openable_entries` for open), filename validation, `PhotoFormatSelection`/`VideoFormatSelection`, selective overwrite checks, atomic `SaveProgress`, multi-format saving, and cross-drive/overwrite-safe temp file persistence. |
| `src/ui/mod.rs` | Top-level renderer. Enforces the minimum `40x15` terminal size warning before dispatching to the active screen module. |
| `src/ui/camera_view.rs` | Zero-allocation `AsciiGridWidget` (shared with `confirm.rs` and `player.rs`), live countdown status, red recording indicator (`● REC MM:SS`, or `*` without color), timed `Saved: ...` feedback, and bottom menu bar. |
| `src/ui/confirm.rs` | Frozen capture preview with the plain-text yes/no save prompt and shared overwrite confirmation formatter. |
| `src/ui/browser.rs` | Shared scrollable browser for saving (folders only) and opening (folders + `.cast` + `.txt`), with pure-ASCII icons (`[/]`, `[>]`, `[=]`), characteristic colors, and ASCII key-badge controls bar. |
| `src/ui/name_input.rs` | File name entry, interactive format checkboxes (`png`/`cast`/`txt` for photos; `mp4`/`cast` for videos), overwrite prompt, and ASCII key-badge controls bar. |
| `src/ui/saving.rs` | Non-blocking save screen with animated ASCII spinner, wait message, and `[####....]  XX%` progress bar. |
| `src/ui/player.rs` | Built-in viewer/player for `.txt` and `.cast` files, `This file needs WxH. Your terminal is WxH.` size warning (wrapped for 40-column terminals), and `Pause`/`Play` + `Back (x)` + `MM:SS / MM:SS` bar. |
| `landing-page/` | Static marketing/documentation site deployed to GitHub Pages via `.github/workflows/pages.yml`. |
| `.github/workflows/` | Automated CI (`ci.yml`), multi-platform release packaging (`release.yml`), and GitHub Pages deployment (`pages.yml`). |

---

## 3. Screen State Machine

The UI is driven by the `Screen` enum in `src/app.rs` (9 variants):

```text
                             +---------------------------------------------------+
                             |                                                   |
          +----------------> |  CameraIdle                                       | <-----------------+
          |                  |  (Photo / Video / Open / Timer / Color / Exit)    |                   |
          |                  +---+--------+--------------+-----------+-----------+                   |
          |                      |        |              |           |                               |
          |        Timer > 0     |        | Timer == 0   |           | Open                          |
          |                      v        |              |           v                               |
          |             +-----------------+   Video      |     +--------------+  Enter (file)  +-----+----+
          |    x / Esc  | CameraCountdown |------+       |     | OpenSelector |--------------->|  Viewer  |
          +-------------+                 |      |       |     +--------------+                +----------+
          |             +-----------------+      v       |            ^                               |
          |               | Photo      +-----------------+            +--------------- x -------------+
          |               | expires    | CameraRecording |            (or Right+Enter on Back)
          |               |            +--------+--------+
          |               |                     | Enter (Stop)
          |               v                     v
          |           +-------------------------+
          |    No / n |  ConfirmSave            |
          +-----------+  (photo / video)        |
          |           +------------+------------+
          |                        | Yes / y
          |                        v
          |           +-------------------------+  x
          |           |  FolderSelector         |-----> ConfirmSave
          |           +------------+------------+
          |                        | Enter
          |                        v
          |           +-------------------------+  Esc
          |           |  FileName               |-----> FolderSelector
          |           |  (name + format boxes)  |
          |           +------------+------------+
          |                        | Enter (valid name & formats, overwrite confirmed)
          |                        v
          |           +-------------------------+
          |           |  Saving                 |  (Failed -> FolderSelector, capture kept)
          |           +------------+------------+
          |                        | Saved
          +------------------------+
```

### Transitions

| From | Event | To |
|---|---|---|
| `CameraIdle` | `Photo` / `Video` (`Timer == 0s`) | `ConfirmSave` (photo) / `CameraRecording` (video) |
| `CameraIdle` | `Photo` / `Video` (`Timer > 0s`) | `CameraCountdown` |
| `CameraIdle` | `Timer` | `CameraIdle` (cycles `0s -> 3s -> 5s -> 10s -> 0s`) |
| `CameraIdle` | `Color` | `CameraIdle` (toggles if `ColorSupport != None`) |
| `CameraIdle` | `Open` | `OpenSelector` |
| `CameraIdle` | `Exit` / `x` | Quit |
| `CameraCountdown` | `x` / `Esc` | `CameraIdle` (cancelled) |
| `CameraCountdown` | Timer expires | `ConfirmSave` (photo) / `CameraRecording` (video) |
| `CameraRecording` | `Enter` (Stop) | `ConfirmSave` (video); all other keys except `Ctrl+C` ignored |
| `ConfirmSave` | `No` / `n` / `x` | `CameraIdle` (capture discarded) |
| `ConfirmSave` | `Yes` / `y` | `FolderSelector` |
| `FolderSelector` | `x` | `ConfirmSave` |
| `FolderSelector` | `Enter` | `FileName` |
| `FileName` | `Esc` | `FolderSelector` |
| `FileName` | `Enter` (valid, no conflict or overwrite confirmed) | `Saving` |
| `Saving` | Job succeeded | `CameraIdle` (shows `Saved: ...` for 3 seconds) |
| `Saving` | Job failed | `FolderSelector` (shows error, preserves pending capture) |
| `OpenSelector` | `x` | `CameraIdle` |
| `OpenSelector` | `Enter` on `.cast` / `.txt` | `Viewer` (invalid files show `Cannot open this file.`) |
| `Viewer` | `x` (or `Back (x)`) | `OpenSelector` |

`Ctrl+C` exits cleanly from any screen.

---

## 4. Core Pipelines

### 4.1 Capture & ASCII Rendering Pipeline

1. `CameraHandle::start()` spawns `"azcii-camera"` and waits on a `sync_channel(1)` for initialization.
2. `nokhwa::query(ApiBackend::Auto)` picks the first camera and opens it with format fallback: `Exact(640x480 MJPEG @ 30fps)` → `Closest(...)` → `AbsoluteHighestFrameRate` → `None`.
3. Every decoded `RgbFormat` frame replaces the previous frame in `CameraFeed` (`latest_frame`), never queuing stale frames. Repeated frame/decode errors (`5` consecutive) mark the stream disconnected so the app exits cleanly with `Camera lost.`.
4. `AsciiRenderer::render_into` resizes the frame with `fast_image_resize` (`FilterType::Box`), halves height to compensate for ~2:1 terminal cell proportions, iterates rows in reverse for horizontal mirror mode, maps Rec. 709 luminance through the compile-time `BRIGHTNESS_LUT`, and attaches `None` / `Color::Indexed` / `Color::Rgb` based on `RenderColorMode`.
5. `AsciiGridWidget` writes centered cells straight into the `ratatui::Buffer` with zero per-frame string allocations.

### 4.2 Recording & Playback Pipeline

1. Starting a recording locks `(width, height)` for the entire session, even if the terminal is resized.
2. Frame `0` is written as a full cursor-home frame (`format_grid_ansi`). Subsequent frames use `format_grid_diff`, emitting `\x1b[row;colH` and minimal SGR changes only for modified cells, skipping identical frames. Events stream directly to an OS `NamedTempFile`.
3. `read_cast_file` validates standard uncompressed asciicast v2 headers (`version == 2`, `width > 0`, `height > 0`) and `"o"` events.
4. `CastPlayer` reconstructs the frame onto an `AsciiGrid` via `apply_ansi_output` and uses a pausable clock with separate `user_paused` and `size_paused` flags. Shrinking the terminal below the recording's `WxH` automatically freezes playback; enlarging resumes from the exact paused timestamp unless the user paused manually.

### 4.3 PNG & H.264 MP4 Export Pipeline

1. `media::rasterize_grid_rgb` renders each `AsciiGrid` cell onto an RGB24 buffer using an embedded 8×16 monospace bitmap font (preserving the 1:2 aspect ratio and exact even multiples of 8/16 px).
2. Photo PNG export encodes the RGB24 buffer directly via the `png` crate.
3. Video MP4 export reads the temporary `.cast` recording, reconstructs each frame, and feeds it into `openh264` (`EncoderConfig` with 4 Mbps target bitrate, 30 fps, `skip_frames(false)`).
   - If rasterized pixel dimensions exceed `1920x1080` (or `1080x1920` for portrait), `mp4_target_dimensions` automatically downscales each frame to even H.264-compatible dimensions using `fast_image_resize` (`FilterType::Bilinear`) to stay well under OpenH264's `3840x2160` limit.
   - Annex-B NAL units are split and converted to AVCC length-prefixed samples with SPS/PPS extracted into `AvcConfig`, then muxed via `mp4::Mp4Writer`.
4. Both exports update `SaveProgress` atomically; on failure, `save_video_formats_with_progress` returns the intact `NamedTempFile` so the user can pick another folder without losing the recording.

---

## 5. Key Invariants & Contributor Guidelines

- **Terminal lifecycle safety**: Initialize the camera before entering raw mode / alternate screen so startup errors print cleanly and exit non-zero. Keep `TerminalSession` RAII cleanup and the idempotent `TERMINAL_ACTIVE` panic hook intact.
- **Windows compatibility**:
  - Keep `nokhwa::Camera` creation, frame polling, and drop on the same `"azcii-camera"` thread for Media Foundation COM safety.
  - Ignore `KeyEventKind::Release` in `App::handle_key`.
  - Keep the `fs::copy` + drop fallback in `save_video_formats_with_progress` when `NamedTempFile::persist` fails across drives or onto an existing destination.
- **UI & minimum size purity**: Rendering functions in `src/ui/` must remain pure (no disk I/O or camera access). Keep every screen usable at the minimum **40×15** size, keep controls unstyled in menus/prompts, and respect `ColorSupport::None`.
- **Browser filtering**: `FolderSelector` must list subdirectories only (`list_directory_entries`); `OpenSelector` must list subdirectories, `.cast`, and `.txt` files only (`list_openable_entries`).
- **Non-blocking exports**: Heavy encoding work belongs in background threads reporting to `Screen::Saving`—never block the main ~30 fps event loop.
- **Language convention**: Write all source code, comments, UI copy, tests, commit messages, and documentation in **English**.
- **Required checks before submitting a PR**:
  ```bash
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  ```
