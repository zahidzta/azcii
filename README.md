# <img src="landing-page/media/azcii.png" alt="azcii logo" width="40" align="middle" /> azcii

A terminal camera that renders your webcam feed as live ASCII art. Take photos, record videos, and play them back right inside the terminal.

![azcii demo](landing-page/media/main-video.gif)

**[Live Landing Page](https://zahidzta.github.io/azcii/)**

## Features

- **Live mirrored ASCII webcam** with optional Truecolor / 256-color rendering and automatic 2:1 terminal cell aspect-ratio correction.
- **Self-timer**: cycle between `0s`, `3s`, `5s`, and `10s` before capturing a photo or starting a video.
- **Multi-format export**:
  - **Photos**: choose any combination of `png`, `cast` (asciicast v2), and plain `txt` (no escape codes).
  - **Videos**: choose any combination of `mp4` (H.264, automatically scaled within 1080p) and differential `cast` (100% compatible with `asciinema play`).
- **Visual ASCII file browser**: uses pure-ASCII icons (`[/]` folders, `[>]` `.cast`, `[=]` `.txt`) with colors for openable files and ASCII key badges in the bottom controls bar. Save mode lists folders only; Open mode lists folders, `.cast`, and `.txt` files only.
- **Non-blocking save progress**: PNG/MP4 encoding runs on a background thread with a live spinner, wait message, and ASCII progress bar.
- **Built-in file viewer and player**: open and replay saved `.cast` and `.txt` captures without installing `asciinema`, including Play/Pause controls and automatic pause/resume when resizing the terminal.

## Controls

| Context | Key | Action |
|---|---|---|
| **Camera** | `Left` / `Right` | Move between `Photo`, `Video`, `Open`, `Timer`, `Color`, `Exit` |
| **Camera** | `Enter` | Activate option (`Timer` cycles `0s → 3s → 5s → 10s → 0s`) |
| **Countdown** | `x` / `Esc` | Cancel countdown |
| **Camera** | `x` | Quit |
| **Recording** | `Enter` | Stop recording |
| **Save question** | `Left` / `Right` / `Enter`, `y` / `n` | Save or discard capture |
| **Folder / Open browser** | `Up` / `Down` | Move through list |
| **Folder / Open browser** | `Right` / `Left` | Enter folder / go to parent folder |
| **Folder / Open browser** | `Enter` | Select folder (save) or open item (open) |
| **Folder / Open browser** | `x` | Go back |
| **File name & formats** | `Up` / `Down` / `Tab` | Switch between file name input and format checkboxes |
| **File name & formats** | `Left` / `Right` + `Space` | Select and toggle formats (`png`, `cast`, `txt` / `mp4`, `cast`) |
| **File name & formats** | `Enter` / `Esc` | Confirm save / go back to folder selector |
| **Video player** | `Space` | Pause / Play (or restart at end) |
| **Video player** | `Left` / `Right` + `Enter` | Select `Pause`/`Play` or `Back (x)` |
| **Viewer / Player** | `x` | Return to file browser |

> Minimum terminal size: **40×15**. Playback automatically pauses if the terminal becomes smaller than a recording and resumes once enlarged.

## Installation

### Homebrew (macOS & Linux)

```bash
brew install zahidzta/tap/azcii
```

### npm (macOS, Linux & Windows)

```bash
npm install -g azcii
```

Or run without installing globally:

```bash
npx azcii
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/zahidzta/azcii/main/install.ps1 | iex
```

### Windows (Scoop)

```powershell
scoop bucket add azcii https://github.com/zahidzta/azcii
scoop install azcii/azcii
```

### macOS / Linux (Shell)

```bash
curl -fsSL https://raw.githubusercontent.com/zahidzta/azcii/main/install.sh | sh
```

### Prebuilt binaries (GitHub Releases)

Download the archive for your platform (Linux `x86_64`, macOS `arm64`/`x86_64`, Windows `x86_64`) from the [latest release](https://github.com/zahidzta/azcii/releases/latest), extract it, and place `azcii` (`azcii.exe` on Windows) on your `PATH`.

### Directly from GitHub with Cargo

```bash
cargo install --git https://github.com/zahidzta/azcii
```

### Build from source

```bash
git clone https://github.com/zahidzta/azcii.git
cd azcii
cargo install --path .
```

> On Linux, install V4L2/Clang development headers first (`libv4l-dev libclang-dev pkg-config` on Debian/Ubuntu).

## Usage

```bash
azcii
```

## Contributing

Before contributing, **you must read [architecture.md](architecture.md)** to understand the module layout, screen state machine, core media pipelines, and project invariants (terminal lifecycle safety, Windows compatibility, minimum `40x15` UI rules, and non-blocking exports).

Run these checks before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Development & Releases

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

To publish a release on GitHub, push a semantic version tag (e.g. `v1.0.0`):

```bash
git tag v1.0.0
git push origin v1.0.0
```

Optionally, configure a Homebrew tap in `dist-workspace.toml` and run `dist generate` to generate `cargo-dist` shell, PowerShell, and Homebrew installer scripts.

## License

Licensed under the [MIT License](LICENSE).
