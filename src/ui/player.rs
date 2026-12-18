use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    widgets::{Paragraph, Wrap},
};

use crate::app::{App, MENU_BAR_HEIGHT, PlayerControl, ViewerState};
use crate::ui::camera_view::{AsciiGridWidget, format_elapsed};

pub const BACK_LABEL: &str = "Back (x)";

/// Formats the size mismatch message shown when a `.cast` file exceeds the viewer area.
pub fn format_too_small_for_recording(
    req_w: u16,
    req_h: u16,
    avail_w: u16,
    avail_h: u16,
) -> String {
    format!("This file needs {req_w}x{req_h}. Your terminal is {avail_w}x{avail_h}.")
}

/// Formats the plain-text viewer bottom bar with playback controls for multi-frame `.cast` videos.
pub fn format_player_bar(
    is_video: bool,
    is_playing: bool,
    selected: PlayerControl,
    elapsed: Duration,
    total: Duration,
) -> String {
    if !is_video {
        return BACK_LABEL.to_string();
    }

    let action = if is_playing { "Pause" } else { "Play " };
    let (play_prefix, back_prefix) = match selected {
        PlayerControl::PlayPause => ("> ", "  "),
        PlayerControl::Back => ("  ", "> "),
    };
    format!(
        "{play_prefix}{action}  {back_prefix}{BACK_LABEL}    {} / {}",
        format_elapsed(elapsed),
        format_elapsed(total),
    )
}

/// Renders an opened `.txt` or `.cast` file with playback controls and `Back (x)`.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::vertical([Constraint::Min(0), Constraint::Length(MENU_BAR_HEIGHT)])
        .split(frame.area());

    let mut bottom_bar = BACK_LABEL.to_string();

    match app.viewer.as_ref() {
        Some(ViewerState::Text(text)) => {
            frame.render_widget(Paragraph::new(text.as_str()), chunks[0]);
        }
        Some(ViewerState::Cast(player)) => {
            let (req_w, req_h) = player.dimensions();
            if chunks[0].width < req_w || chunks[0].height < req_h {
                let msg =
                    format_too_small_for_recording(req_w, req_h, chunks[0].width, chunks[0].height);
                frame.render_widget(Paragraph::new(msg).wrap(Wrap { trim: true }), chunks[0]);
            } else {
                frame.render_widget(
                    AsciiGridWidget {
                        grid: player.grid(),
                    },
                    chunks[0],
                );
                bottom_bar = format_player_bar(
                    player.is_video(),
                    player.is_playing(),
                    app.player_control,
                    player.elapsed(),
                    player.total_duration(),
                );
            }
        }
        None => {}
    }

    frame.render_widget(Paragraph::new(bottom_bar), chunks[1]);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, buffer::Cell, style::Color};

    use super::*;
    use crate::app::{ColorSupport, Screen};
    use crate::cast::{CastEnv, CastEvent, CastHeader, CastPlayer, CastRecording};
    use crate::ui::render as ui_render;

    fn row_text(backend: &TestBackend, row: u16) -> String {
        let buf = backend.buffer();
        (0..buf.area.width)
            .map(|x| buf[(x, row)].symbol())
            .collect()
    }

    #[test]
    fn player_bar_formatting_handles_still_playing_and_paused() {
        assert_eq!(
            format_player_bar(
                false,
                false,
                PlayerControl::PlayPause,
                Duration::ZERO,
                Duration::ZERO
            ),
            "Back (x)"
        );
        assert_eq!(
            format_player_bar(
                true,
                true,
                PlayerControl::PlayPause,
                Duration::ZERO,
                Duration::from_secs(5)
            ),
            "> Pause    Back (x)    00:00 / 00:05"
        );
        assert_eq!(
            format_player_bar(
                true,
                false,
                PlayerControl::Back,
                Duration::from_secs(2),
                Duration::from_secs(5)
            ),
            "  Play   > Back (x)    00:02 / 00:05"
        );
    }

    #[test]
    fn renders_plain_txt_viewer_with_back_bar() {
        let backend = TestBackend::new(40, 15);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        app.screen = Screen::Viewer;
        app.viewer = Some(ViewerState::Text("line1\nline2".to_string()));

        terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        assert!(row_text(terminal.backend(), 0).starts_with("line1"));
        assert!(row_text(terminal.backend(), 1).starts_with("line2"));
        assert!(row_text(terminal.backend(), 14).starts_with("Back (x)"));

        let buf = terminal.backend().buffer();
        for x in 0..40u16 {
            assert_eq!(buf[(x, 14)].style(), Cell::default().style());
        }
    }

    #[test]
    fn renders_cast_player_controls_when_fits_and_warns_when_smaller() {
        let recording = CastRecording {
            header: CastHeader {
                version: 2,
                width: 45,
                height: 16,
                timestamp: 0,
                env: Some(CastEnv {
                    term: "xterm-256color".to_string(),
                }),
            },
            events: vec![
                CastEvent {
                    time: 0.0,
                    data: "\x1b[H\x1b[38;2;255;0;0m@".to_string(),
                },
                CastEvent {
                    time: 5.0,
                    data: "\x1b[H#".to_string(),
                },
            ],
        };

        let mut app = App::new((50, 18), ColorSupport::TrueColor);
        app.screen = Screen::Viewer;
        app.viewer = Some(ViewerState::Cast(CastPlayer::new(recording)));

        // Fits in 50x18 (viewer area 50x17 >= 45x16)
        let fit_backend = TestBackend::new(50, 18);
        let mut fit_terminal = Terminal::new(fit_backend).unwrap();
        fit_terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        let fit_buf = fit_terminal.backend().buffer();
        let offset_x = (50 - 45) / 2;
        assert_eq!(fit_buf[(offset_x, 0)].symbol(), "@");
        assert_eq!(fit_buf[(offset_x, 0)].fg, Color::Rgb(255, 0, 0));
        assert!(
            row_text(fit_terminal.backend(), 17)
                .starts_with("> Pause    Back (x)    00:00 / 00:05")
        );
        for x in 0..50u16 {
            assert_eq!(fit_buf[(x, 17)].style(), Cell::default().style());
        }

        // Too small in 40x15 (viewer area 40x14 < 45x16); wraps cleanly across rows 0..2
        let small_backend = TestBackend::new(40, 15);
        let mut small_terminal = Terminal::new(small_backend).unwrap();
        small_terminal.draw(|frame| ui_render(frame, &app)).unwrap();
        let line0 = row_text(small_terminal.backend(), 0);
        let line1 = row_text(small_terminal.backend(), 1);
        let combined = format!("{} {}", line0.trim_end(), line1.trim_end());
        assert_eq!(combined, "This file needs 45x16. Your terminal is 40x14.");
        assert!(row_text(small_terminal.backend(), 14).starts_with("Back (x)"));
    }
}
