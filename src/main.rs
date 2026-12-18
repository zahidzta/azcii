mod app;
mod ascii;
mod camera;
mod cast;
mod media;
mod storage;
mod ui;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use crossterm::{
    cursor::{Hide, Show},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::app::{App, AppExit, ColorSupport};
use crate::camera::CameraHandle;

static TERMINAL_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Restores raw mode, alternate screen, and cursor visibility idempotently.
fn restore_terminal() {
    if TERMINAL_ACTIVE.swap(false, Ordering::SeqCst) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
    }
}

/// RAII guard that enters raw mode and alternate screen and restores them on drop.
struct TerminalSession {
    terminal: Terminal<CrosstermBackend<io::Stdout>>,
}

impl TerminalSession {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        TERMINAL_ACTIVE.store(true, Ordering::SeqCst);

        if let Err(err) = execute!(io::stdout(), EnterAlternateScreen, Hide) {
            restore_terminal();
            return Err(err.into());
        }

        let backend = CrosstermBackend::new(io::stdout());
        let mut terminal = match Terminal::new(backend) {
            Ok(terminal) => terminal,
            Err(err) => {
                restore_terminal();
                return Err(err.into());
            }
        };

        if let Err(err) = terminal.clear() {
            restore_terminal();
            return Err(err.into());
        }

        Ok(Self { terminal })
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn main() -> Result<()> {
    let camera = match CameraHandle::start() {
        Ok(handle) => handle,
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    };

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        default_hook(info);
    }));

    let exit_reason = {
        let mut session = TerminalSession::enter()?;
        let size = crossterm::terminal::size()?;
        let color_support = ColorSupport::detect();
        let mut app = App::new(size, color_support);

        app.run(&mut session.terminal, &camera.feed())?
    };

    drop(camera);

    if exit_reason == AppExit::CameraLost {
        eprintln!("Camera lost.");
    }

    Ok(())
}
