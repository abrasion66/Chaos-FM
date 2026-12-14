use ratatui::{
    Frame,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Block,
};

pub fn render(frame: &mut Frame) {
    let title = Line::from(vec![Span::styled(
        " Chaos-FM ",
        Style::default()
            .fg(Color::Black)
            .bg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )]);

    let block = Block::bordered()
        .title(title)
        .title_bottom(Line::from(" q / Esc: quit ").centered());

    frame.render_widget(block, frame.area());
}
