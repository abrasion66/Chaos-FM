use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, List, ListItem, ListState, Paragraph},
};

use crate::app::App;

pub fn render(frame: &mut Frame, app: &App) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(frame.area());

    let title = Line::from(vec![Span::styled(
        format!(" {} ", app.current_dir.display()),
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )]);

    let header = Block::bordered().title(title);
    frame.render_widget(header, layout[0]);

    let items = app.entries.iter().map(|entry| {
        let marker = if entry.is_dir { "[DIR]  " } else { "[FILE] " };
        let style = if entry.is_dir {
            Style::default().fg(Color::Cyan)
        } else {
            Style::default()
        };
        ListItem::new(format!("{marker}{}", entry.name)).style(style)
    });

    let list = List::new(items)
        .block(
            Block::bordered().title(" Contenu ").title_bottom(
                Line::from(
                    " ↑/k ↓/j : parcourir | Entrée/l : ouvrir | ←/h/Retour : parent | q : quitter ",
                )
                .centered(),
            ),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    let mut state = ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(list, layout[1], &mut state);

    frame.render_widget(
        Paragraph::new(app.message.clone()).block(Block::bordered().title(" Information ")),
        layout[2],
    );
}
