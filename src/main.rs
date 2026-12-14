use std::io;

mod app;
mod file_type;
mod keyboard;
mod ui;

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = app::run(&mut terminal);
    ratatui::restore();
    result
}
