use std::io;

mod app;
mod ui;

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = app::run(&mut terminal);
    ratatui::restore();
    result
}
