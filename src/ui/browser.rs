use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::app::{App, BrowserMode, ColorSupport};
use crate::storage::EntryKind;

pub const SAVE_CONTROLS: &str = "[^/v] Move  [>] Open  [<] Parent  [Enter] Save here  [x] Back";
pub const OPEN_CONTROLS: &str = "[^/v] Move  [>] Open  [<] Parent  [Enter] Open  [x] Back";

/// Returns the pure-ASCII display icon for a browser entry kind.
pub fn entry_icon(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Directory => "[/] ",
        EntryKind::CastFile => "[>] ",
        EntryKind::TextFile => "[=] ",
    }
}

/// Returns the characteristic color style for an entry when terminal color is supported.
pub fn entry_style(kind: EntryKind, _mode: BrowserMode, color_support: ColorSupport) -> Style {
    if color_support == ColorSupport::None {
        return Style::default();
    }

    let color = match kind {
        EntryKind::Directory => Color::Yellow,
        EntryKind::CastFile => Color::Cyan,
        EntryKind::TextFile => Color::Green,
    };
    Style::default().fg(color)
}

/// Renders the folder or open-file selector with ASCII icons, colors, and a controls hint bar.
pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let has_error = app.browser.error.is_some();

    let constraints = if has_error {
        vec![
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ]
    } else {
        vec![
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ]
    };

    let chunks = Layout::vertical(constraints).split(area);

    frame.render_widget(
        Paragraph::new(app.browser.current_dir.display().to_string()),
        chunks[0],
    );

    let list_height = usize::from(chunks[2].height);
    let lines: Vec<Line<'_>> = if app.browser.entries.is_empty() {
        let empty_text = match app.browser.mode {
            BrowserMode::SaveFolder => "  (no subdirectories)",
            BrowserMode::OpenFile => "  (no files or folders)",
        };
        vec![Line::from(empty_text)]
    } else if list_height == 0 {
        Vec::new()
    } else {
        let total = app.browser.entries.len();
        let selected = app.browser.selected.min(total.saturating_sub(1));
        let start = if selected >= list_height {
            selected - list_height + 1
        } else {
            0
        };
        let end = (start + list_height).min(total);

        app.browser.entries[start..end]
            .iter()
            .enumerate()
            .map(|(offset, entry)| {
                let idx = start + offset;
                let prefix = if idx == selected { "> " } else { "  " };
                let icon = entry_icon(entry.kind);
                let name = entry
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| entry.path.display().to_string());
                let style = entry_style(entry.kind, app.browser.mode, app.color_support);
                Line::from(vec![
                    Span::raw(prefix),
                    Span::styled(format!("{icon}{name}"), style),
                ])
            })
            .collect()
    };

    frame.render_widget(Paragraph::new(lines), chunks[2]);

    let controls_text = match app.browser.mode {
        BrowserMode::SaveFolder => SAVE_CONTROLS,
        BrowserMode::OpenFile => OPEN_CONTROLS,
    };

    if let Some(error) = app.browser.error.as_deref() {
        frame.render_widget(Paragraph::new(error), chunks[3]);
        frame.render_widget(Paragraph::new(controls_text), chunks[4]);
    } else {
        frame.render_widget(Paragraph::new(controls_text), chunks[3]);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use crate::app::{ColorSupport, Screen};
    use crate::storage::BrowserEntry;
    use crate::ui::render as ui_render;

    fn row_text(backend: &TestBackend, row: u16) -> String {
        let buf = backend.buffer();
        (0..buf.area.width)
            .map(|x| buf[(x, row)].symbol())
            .collect()
    }

    #[test]
    fn renders_folder_header_ascii_icons_and_controls_bar() {
        let backend = TestBackend::new(72, 15);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = App::new((72, 15), ColorSupport::TrueColor);
        app.screen = Screen::FolderSelector;
        app.browser.current_dir = PathBuf::from("C:/projects");
        app.browser.entries = (0..20)
            .map(|i| BrowserEntry {
                path: PathBuf::from(format!("C:/projects/dir_{i:02}")),
                kind: EntryKind::Directory,
            })
            .collect();
        app.browser.selected = 15;

        terminal.draw(|frame| ui_render(frame, &app)).unwrap();

        assert!(row_text(terminal.backend(), 0).starts_with("C:/projects"));
        assert!(row_text(terminal.backend(), 1).trim().is_empty());

        // List height is 12 rows (rows 2..14); selecting index 15 scrolls start to 4, placing 15 on row 13.
        assert!(row_text(terminal.backend(), 2).starts_with("  [/] dir_04"));
        assert!(row_text(terminal.backend(), 13).starts_with("> [/] dir_15"));
        assert!(row_text(terminal.backend(), 14).starts_with(SAVE_CONTROLS));
    }

    #[test]
    fn ascii_icons_and_colors_distinguish_dirs_cast_and_txt() {
        assert_eq!(entry_icon(EntryKind::Directory), "[/] ");
        assert_eq!(entry_icon(EntryKind::CastFile), "[>] ");
        assert_eq!(entry_icon(EntryKind::TextFile), "[=] ");

        assert_eq!(
            entry_style(
                EntryKind::Directory,
                BrowserMode::OpenFile,
                ColorSupport::TrueColor
            )
            .fg,
            Some(Color::Yellow)
        );
        assert_eq!(
            entry_style(
                EntryKind::CastFile,
                BrowserMode::OpenFile,
                ColorSupport::TrueColor
            )
            .fg,
            Some(Color::Cyan)
        );
        assert_eq!(
            entry_style(
                EntryKind::TextFile,
                BrowserMode::OpenFile,
                ColorSupport::TrueColor
            )
            .fg,
            Some(Color::Green)
        );
        assert_eq!(
            entry_style(
                EntryKind::CastFile,
                BrowserMode::OpenFile,
                ColorSupport::None
            ),
            Style::default()
        );
    }
}
