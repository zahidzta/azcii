use std::time::Duration;

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Paragraph, Widget},
};

use crate::app::{App, CaptureKind, ColorSupport, MENU_BAR_HEIGHT, MenuItem, Screen, TimerSetting};
use crate::ascii::AsciiGrid;

pub const CAMERA_PLACEHOLDER: &str = "Waiting for camera...";

/// Formats a recording duration as `MM:SS`.
pub fn format_elapsed(duration: Duration) -> String {
    let total_secs = duration.as_secs();
    let minutes = total_secs / 60;
    let seconds = total_secs % 60;
    format!("{minutes:02}:{seconds:02}")
}

/// Formats the bottom menu bar using plain text and a `> ` prefix on the active item.
pub fn format_menu_bar(selected: MenuItem, timer: TimerSetting, color_enabled: bool) -> String {
    MenuItem::ALL
        .iter()
        .map(|&item| {
            let prefix = if item == selected { "> " } else { "  " };
            let label = match item {
                MenuItem::Photo => "Photo",
                MenuItem::Video => "Video",
                MenuItem::Open => "Open",
                MenuItem::Timer => timer.label(),
                MenuItem::Color => {
                    if color_enabled {
                        "Color: ON"
                    } else {
                        "Color: OFF"
                    }
                }
                MenuItem::Exit => "Exit (x)",
            };
            format!("{prefix}{label}")
        })
        .collect::<Vec<_>>()
        .join("  ")
}

/// Zero-allocation widget that draws a centered `AsciiGrid` directly into the buffer.
pub(crate) struct AsciiGridWidget<'a> {
    pub grid: &'a AsciiGrid,
}

impl Widget for AsciiGridWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width == 0 || area.height == 0 || self.grid.is_empty() {
            return;
        }

        let offset_x = area.width.saturating_sub(self.grid.width) / 2;
        let offset_y = area.height.saturating_sub(self.grid.height) / 2;
        let visible_w = self.grid.width.min(area.width.saturating_sub(offset_x));
        let visible_h = self.grid.height.min(area.height.saturating_sub(offset_y));

        for y in 0..visible_h {
            for x in 0..visible_w {
                let ascii_cell = self.grid.get(x, y);
                let cell = &mut buf[(area.x + offset_x + x, area.y + offset_y + y)];
                cell.set_char(ascii_cell.ch);
                cell.set_fg(ascii_cell.fg.unwrap_or(Color::Reset));
            }
        }
    }
}

/// Builds the recording status line with a red dot (or `*` when monochrome).
pub fn format_recording_line<'a>(color_support: ColorSupport, elapsed: Duration) -> Line<'a> {
    let time_str = format_elapsed(elapsed);
    if color_support == ColorSupport::None {
        Line::from(format!("* REC {time_str}    > Stop"))
    } else {
        Line::from(vec![
            Span::styled("●", Style::default().fg(Color::Red)),
            Span::raw(format!(" REC {time_str}    > Stop")),
        ])
    }
}

/// Renders the live camera view (or placeholder) and the single-line bottom menu bar.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::vertical([Constraint::Min(0), Constraint::Length(MENU_BAR_HEIGHT)])
        .split(frame.area());

    if app.ascii_grid.is_empty() {
        frame.render_widget(Paragraph::new(CAMERA_PLACEHOLDER), chunks[0]);
    } else {
        frame.render_widget(
            AsciiGridWidget {
                grid: &app.ascii_grid,
            },
            chunks[0],
        );
    }

    if app.screen == Screen::CameraRecording {
        let line = format_recording_line(app.color_support, app.recording_elapsed());
        frame.render_widget(Paragraph::new(line), chunks[1]);
    } else if app.screen == Screen::CameraCountdown
        && let Some((target, remaining)) = app.countdown_info()
    {
        let label = match target {
            CaptureKind::Photo => "Photo",
            CaptureKind::Video => "Video",
        };
        let text = format!("{label} in {remaining}...    Cancel (x)");
        frame.render_widget(Paragraph::new(text), chunks[1]);
    } else if let Some(status) = app.active_status_message() {
        frame.render_widget(Paragraph::new(status), chunks[1]);
    } else {
        frame.render_widget(
            Paragraph::new(format_menu_bar(
                app.selected_menu,
                app.timer_setting,
                app.color_enabled,
            )),
            chunks[1],
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, buffer::Cell};

    use super::*;
    use crate::app::ColorSupport;
    use crate::ui::{TOO_SMALL_MESSAGE, render as ui_render};

    fn buffer_row_text(backend: &TestBackend, row: u16) -> String {
        let buf = backend.buffer();
        (0..buf.area.width)
            .map(|x| buf[(x, row)].symbol())
            .collect::<String>()
    }

    #[test]
    fn menu_bar_formatting_matches_spec() {
        assert_eq!(
            format_menu_bar(MenuItem::Photo, TimerSetting::Off, true),
            "> Photo    Video    Open    Timer: 0s    Color: ON    Exit (x)"
        );
        assert_eq!(
            format_menu_bar(MenuItem::Timer, TimerSetting::Secs5, true),
            "  Photo    Video    Open  > Timer: 5s    Color: ON    Exit (x)"
        );
        assert_eq!(
            format_menu_bar(MenuItem::Color, TimerSetting::Secs10, false),
            "  Photo    Video    Open    Timer: 10s  > Color: OFF    Exit (x)"
        );
        assert_eq!(
            format_menu_bar(MenuItem::Exit, TimerSetting::Off, true),
            "  Photo    Video    Open    Timer: 0s    Color: ON  > Exit (x)"
        );
    }

    #[test]
    fn format_elapsed_renders_mm_ss() {
        assert_eq!(format_elapsed(Duration::from_secs(0)), "00:00");
        assert_eq!(format_elapsed(Duration::from_secs(7)), "00:07");
        assert_eq!(format_elapsed(Duration::from_secs(125)), "02:05");
    }

    #[test]
    fn recording_bar_uses_red_dot_or_plain_asterisk() {
        let backend = TestBackend::new(40, 1);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| {
                let line = format_recording_line(ColorSupport::TrueColor, Duration::from_secs(7));
                frame.render_widget(Paragraph::new(line), frame.area());
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        assert_eq!(buf[(0, 0)].symbol(), "●");
        assert_eq!(buf[(0, 0)].fg, Color::Red);
        assert!(buffer_row_text(terminal.backend(), 0).starts_with("● REC 00:07    > Stop"));
        assert_eq!(buf[(2, 0)].fg, Color::Reset);

        let mono_backend = TestBackend::new(40, 1);
        let mut mono_terminal = Terminal::new(mono_backend).unwrap();
        mono_terminal
            .draw(|frame| {
                let line = format_recording_line(ColorSupport::None, Duration::from_secs(7));
                frame.render_widget(Paragraph::new(line), frame.area());
            })
            .unwrap();
        let mono_buf = mono_terminal.backend().buffer();
        assert_eq!(mono_buf[(0, 0)].symbol(), "*");
        assert_eq!(mono_buf[(0, 0)].style(), Cell::default().style());
    }

    #[test]
    fn renders_placeholder_and_plain_menu_at_minimum_size() {
        let backend = TestBackend::new(70, 15);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        let app = App::new((70, 15), ColorSupport::TrueColor);

        terminal
            .draw(|frame| ui_render(frame, &app))
            .expect("draw should succeed");

        let top_row = buffer_row_text(terminal.backend(), 0);
        assert!(top_row.starts_with(CAMERA_PLACEHOLDER));

        let bottom_row = buffer_row_text(terminal.backend(), 14);
        assert!(
            bottom_row
                .starts_with("> Photo    Video    Open    Timer: 0s    Color: ON    Exit (x)")
        );

        let buf = terminal.backend().buffer();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                assert_eq!(buf[(x, y)].style(), Cell::default().style());
            }
        }

        let min_backend = TestBackend::new(40, 15);
        let mut min_terminal =
            Terminal::new(min_backend).expect("min test terminal should initialize");
        let min_app = App::new((40, 15), ColorSupport::TrueColor);
        min_terminal
            .draw(|frame| ui_render(frame, &min_app))
            .expect("draw at 40x15 should succeed");
        assert!(buffer_row_text(min_terminal.backend(), 0).starts_with(CAMERA_PLACEHOLDER));
        assert!(buffer_row_text(min_terminal.backend(), 14).starts_with("> Photo"));
    }

    #[test]
    fn renders_too_small_message_below_40x15() {
        for (width, height) in [(39, 15), (40, 14)] {
            let backend = TestBackend::new(width, height);
            let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
            let app = App::new((width, height), ColorSupport::TrueColor);

            terminal
                .draw(|frame| ui_render(frame, &app))
                .expect("draw should succeed");

            let first_row = buffer_row_text(terminal.backend(), 0);
            assert!(first_row.starts_with(TOO_SMALL_MESSAGE));
        }
    }

    #[test]
    fn renders_colored_ascii_grid_while_keeping_menu_unstyled() {
        use crate::camera::{CameraFeed, RawFrame};

        let backend = TestBackend::new(40, 15);
        let mut terminal = Terminal::new(backend).expect("test terminal should initialize");
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        let feed = CameraFeed::default();
        feed.push_frame(RawFrame {
            width: 8,
            height: 8,
            rgb: [255, 0, 0].repeat(64),
        });
        assert!(app.update_frame(&feed));

        terminal
            .draw(|frame| ui_render(frame, &app))
            .expect("draw with ascii grid should succeed");

        let buf = terminal.backend().buffer();
        let grid_w = app.ascii_grid.width;
        let grid_h = app.ascii_grid.height;
        let offset_x = (40 - grid_w) / 2;
        let offset_y = (14 - grid_h) / 2;

        let sample_cell = &buf[(offset_x, offset_y)];
        assert_eq!(sample_cell.symbol(), ":");
        assert_eq!(sample_cell.fg, Color::Rgb(255, 0, 0));

        for x in 0..40u16 {
            assert_eq!(buf[(x, 14)].style(), Cell::default().style());
        }
    }
}
