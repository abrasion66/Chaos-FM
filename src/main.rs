use std::io;

use crossterm::event::{self, KeyCode};
use ratatui::{
    DefaultTerminal, Frame,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Block,
};

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    loop {
        terminal.draw(render)?;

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

fn render(frame: &mut Frame) {
    let title = Line::from(vec![
        Span::styled(
            " Chaos-FM ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    ]);

    let block = Block::bordered()
        .title(title)
        .title_bottom(Line::from(" q / Esc: quit ").centered());

    frame.render_widget(block, frame.area());
}
