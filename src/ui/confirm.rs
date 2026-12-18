use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    widgets::Paragraph,
};

use crate::app::{App, CaptureKind, ConfirmChoice, MENU_BAR_HEIGHT};
use crate::ui::camera_view::{AsciiGridWidget, CAMERA_PLACEHOLDER};

/// Formats the save confirmation prompt keeping `Yes` and `No` columns aligned.
pub fn format_save_question(kind: CaptureKind, choice: ConfirmChoice) -> String {
    let question = match kind {
        CaptureKind::Photo => "Do you want to save this photo?",
        CaptureKind::Video => "Do you want to save this video?",
    };
    let (yes_prefix, no_prefix) = match choice {
        ConfirmChoice::Yes => ("> ", "  "),
        ConfirmChoice::No => ("  ", "> "),
    };
    format!("{question}    {yes_prefix}Yes  {no_prefix}No")
}

/// Formats the overwrite confirmation prompt in plain text.
pub fn format_overwrite_question(choice: ConfirmChoice) -> String {
    let (yes_prefix, no_prefix) = match choice {
        ConfirmChoice::Yes => ("> ", "  "),
        ConfirmChoice::No => ("  ", "> "),
    };
    format!("File already exists. Overwrite?  {yes_prefix}Yes {no_prefix}No")
}

/// Renders the frozen capture (or placeholder) with the yes/no save prompt at the bottom.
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

    let kind = app
        .pending_capture
        .as_ref()
        .map_or(CaptureKind::Photo, |capture| capture.kind());
    let prompt = format_save_question(kind, app.confirm_choice);
    frame.render_widget(Paragraph::new(prompt), chunks[1]);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend, buffer::Cell};

    use super::*;
    use crate::app::{CapturedPhoto, ColorSupport, PendingCapture, Screen};
    use crate::ui::render as ui_render;

    #[test]
    fn save_and_overwrite_prompts_match_spec() {
        assert_eq!(
            format_save_question(CaptureKind::Photo, ConfirmChoice::Yes),
            "Do you want to save this photo?    > Yes    No"
        );
        assert_eq!(
            format_save_question(CaptureKind::Video, ConfirmChoice::No),
            "Do you want to save this video?      Yes  > No"
        );
        assert_eq!(
            format_overwrite_question(ConfirmChoice::Yes),
            "File already exists. Overwrite?  > Yes   No"
        );
        assert_eq!(
            format_overwrite_question(ConfirmChoice::No),
            "File already exists. Overwrite?    Yes > No"
        );
    }

    #[test]
    fn confirm_screen_renders_unstyled_bottom_prompt() {
        let backend = TestBackend::new(60, 15);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new((60, 15), ColorSupport::TrueColor);
        app.screen = Screen::ConfirmSave;
        app.pending_capture = Some(PendingCapture::Photo(CapturedPhoto {
            grid: crate::ascii::AsciiGrid::filled(2, 1),
            ansi_frame: String::new(),
            plain_text: String::new(),
        }));
        app.confirm_choice = ConfirmChoice::Yes;

        terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        let buf = terminal.backend().buffer();
        let row14: String = (0..60).map(|x| buf[(x, 14)].symbol()).collect();
        assert!(row14.starts_with("Do you want to save this photo?    > Yes    No"));
        for x in 0..60u16 {
            assert_eq!(buf[(x, 14)].style(), Cell::default().style());
        }
    }
}
