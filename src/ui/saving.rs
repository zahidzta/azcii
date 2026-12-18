use std::time::Duration;

use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    widgets::Paragraph,
};

use crate::app::App;

const PROGRESS_BAR_WIDTH: usize = 28;
const SPINNER_FRAMES: [char; 4] = ['|', '/', '-', '\\'];

/// Returns the ASCII spinner frame for the given elapsed duration.
pub fn spinner_frame(elapsed: Duration) -> char {
    let step = (elapsed.as_millis() / 120) as usize;
    SPINNER_FRAMES[step % SPINNER_FRAMES.len()]
}

/// Formats a plain-ASCII progress bar with trailing percentage (`[####....]   50%`).
pub fn format_progress_bar(percent: u8, width: usize) -> String {
    let clamped = percent.min(100);
    let filled = (usize::from(clamped) * width + 50) / 100;
    let filled = filled.min(width);
    let empty = width.saturating_sub(filled);

    let mut bar = String::with_capacity(width + 8);
    bar.push('[');
    for _ in 0..filled {
        bar.push('#');
    }
    for _ in 0..empty {
        bar.push('.');
    }
    bar.push(']');
    bar.push_str(&format!("  {clamped:>3}%"));
    bar
}

/// Renders the plain-text saving screen with spinner, wait message, and progress bar.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
    ])
    .split(frame.area());

    let (label, percent, elapsed) = app
        .saving_status()
        .unwrap_or(("Saving...", 0, Duration::ZERO));
    let spin = spinner_frame(elapsed);
    let heading = format!("[{spin}] {label} Please wait.");
    let bar = format_progress_bar(percent, PROGRESS_BAR_WIDTH);

    frame.render_widget(Paragraph::new(heading), chunks[0]);
    frame.render_widget(Paragraph::new(bar), chunks[2]);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, buffer::Cell};

    use super::*;
    use crate::app::{ColorSupport, Screen};
    use crate::ui::render as ui_render;

    fn row_text(backend: &TestBackend, row: u16) -> String {
        let buf = backend.buffer();
        (0..buf.area.width)
            .map(|x| buf[(x, row)].symbol())
            .collect()
    }

    #[test]
    fn progress_bar_renders_0_50_and_100_percent() {
        assert_eq!(format_progress_bar(0, 10), "[..........]    0%");
        assert_eq!(format_progress_bar(50, 10), "[#####.....]   50%");
        assert_eq!(format_progress_bar(100, 10), "[##########]  100%");
    }

    #[test]
    fn renders_saving_screen_unstyled() {
        let backend = TestBackend::new(40, 15);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new((40, 15), ColorSupport::TrueColor);
        app.screen = Screen::Saving;

        terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        assert!(row_text(terminal.backend(), 0).starts_with("[|] Saving... Please wait."));
        assert!(
            row_text(terminal.backend(), 2).starts_with("[............................]    0%")
        );

        let buf = terminal.backend().buffer();
        for y in 0..15 {
            for x in 0..40 {
                assert_eq!(buf[(x, y)].style(), Cell::default().style());
            }
        }
    }
}
