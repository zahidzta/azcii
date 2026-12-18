use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    widgets::Paragraph,
};

use crate::app::{App, FileNameFocus, FormatSelection};
use crate::ui::confirm::format_overwrite_question;

pub const NAME_CONTROLS: &str =
    "[^/v] Switch  [</>] Format  [Space] Toggle  [Enter] Save  [Esc] Back";

/// Formats the interactive format checkbox line for photo or video saving.
pub fn format_checkboxes(formats: FormatSelection, focused: bool, selected_index: usize) -> String {
    let row_prefix = if focused { "> " } else { "  " };
    let items = formats
        .items()
        .into_iter()
        .enumerate()
        .map(|(idx, (label, checked))| {
            let marker = if focused && idx == selected_index {
                "> "
            } else {
                "  "
            };
            let check = if checked { 'x' } else { ' ' };
            format!("{marker}[{check}] {label}")
        })
        .collect::<Vec<_>>()
        .join("  ");
    format!("{row_prefix}Formats:  {items}")
}

/// Renders the file name input screen, format checkboxes, optional overwrite/error, and controls.
pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .split(frame.area());

    let save_in = format!("Save in: {}", app.name_input.save_dir.display());
    let name_focused = app.name_input.focus == FileNameFocus::Name;
    let name_prefix = if name_focused { "> " } else { "  " };
    let cursor = if name_focused { "_" } else { "" };
    let file_name = format!("{name_prefix}File name: {}{cursor}", app.name_input.input);
    let formats_line = format_checkboxes(
        app.name_input.formats,
        app.name_input.focus == FileNameFocus::Formats,
        app.name_input.selected_format,
    );

    frame.render_widget(Paragraph::new(save_in), chunks[0]);
    frame.render_widget(Paragraph::new(file_name), chunks[2]);
    frame.render_widget(Paragraph::new(formats_line), chunks[4]);

    if let Some(choice) = app.name_input.overwrite_prompt {
        frame.render_widget(Paragraph::new(format_overwrite_question(choice)), chunks[6]);
    } else if let Some(error) = app.name_input.error.as_deref() {
        frame.render_widget(Paragraph::new(error), chunks[6]);
    }

    frame.render_widget(Paragraph::new(NAME_CONTROLS), chunks[7]);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ratatui::{Terminal, backend::TestBackend, buffer::Cell};

    use super::*;
    use crate::app::{ColorSupport, ConfirmChoice, Screen};
    use crate::storage::{PhotoFormatSelection, VideoFormatSelection};
    use crate::ui::render as ui_render;

    fn row_text(backend: &TestBackend, row: u16) -> String {
        let buf = backend.buffer();
        (0..buf.area.width)
            .map(|x| buf[(x, row)].symbol())
            .collect()
    }

    #[test]
    fn checkbox_formatting_covers_photo_and_video_modes() {
        assert_eq!(
            format_checkboxes(
                FormatSelection::Photo(PhotoFormatSelection {
                    png: true,
                    cast: false,
                    txt: true
                }),
                false,
                0
            ),
            "  Formats:    [x] png    [ ] cast    [x] txt"
        );
        assert_eq!(
            format_checkboxes(
                FormatSelection::Video(VideoFormatSelection::default()),
                true,
                0
            ),
            "> Formats:  > [x] mp4    [x] cast"
        );
    }

    #[test]
    fn renders_save_in_filename_checkboxes_overwrite_and_controls_unstyled() {
        let backend = TestBackend::new(78, 15);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new((78, 15), ColorSupport::TrueColor);
        app.screen = Screen::FileName;
        app.name_input.save_dir = PathBuf::from("C:/photos");
        app.name_input.input = "my_photo".to_string();
        app.name_input.overwrite_prompt = Some(ConfirmChoice::Yes);

        terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        assert!(row_text(terminal.backend(), 0).starts_with("Save in: C:/photos"));
        assert!(row_text(terminal.backend(), 2).starts_with("> File name: my_photo_"));
        assert!(
            row_text(terminal.backend(), 4)
                .starts_with("  Formats:    [x] png    [x] cast    [x] txt")
        );
        assert!(
            row_text(terminal.backend(), 6)
                .starts_with("File already exists. Overwrite?  > Yes   No")
        );
        assert!(row_text(terminal.backend(), 14).starts_with(NAME_CONTROLS));

        let buf = terminal.backend().buffer();
        for y in 0..15 {
            for x in 0..78 {
                assert_eq!(buf[(x, y)].style(), Cell::default().style());
            }
        }
    }
}
