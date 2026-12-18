pub mod browser;
pub mod camera_view;
pub mod confirm;
pub mod name_input;
pub mod player;
pub mod saving;

use ratatui::{Frame, widgets::Paragraph};

use crate::app::{App, Screen, is_size_too_small};

pub const TOO_SMALL_MESSAGE: &str = "Terminal too small. Please enlarge it.";

/// Renders the active screen or the minimum-size warning when the terminal is too small.
pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    if is_size_too_small(area.width, area.height) {
        frame.render_widget(Paragraph::new(TOO_SMALL_MESSAGE), area);
        return;
    }

    match app.screen {
        Screen::CameraIdle | Screen::CameraCountdown | Screen::CameraRecording => {
            camera_view::render(frame, app);
        }
        Screen::ConfirmSave => confirm::render(frame, app),
        Screen::FolderSelector | Screen::OpenSelector => browser::render(frame, app),
        Screen::FileName => name_input::render(frame, app),
        Screen::Saving => saving::render(frame, app),
        Screen::Viewer => player::render(frame, app),
    }
}
