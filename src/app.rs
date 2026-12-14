use std::io;

use crossterm::event::{self, KeyCode};
use ratatui::DefaultTerminal;

use crate::ui;

pub fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    loop {
        terminal.draw(ui::render)?;

        if let event::Event::Key(key) = event::read()? {
            if key.kind == event::KeyEventKind::Press
                && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
            {
                break;
            }
        }
    }

    Ok(())
}
