use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::{
    app::{App, DeleteChoice, RightPane},
    search::{Entry, SearchMode},
};

pub fn render(frame: &mut Frame, app: &App) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(4),
        ])
        .split(frame.area());

    let header = Block::bordered().title(Line::from(format!(
        " Chaos-FM — {} ",
        app.current_dir.display()
    )));
    frame.render_widget(header, layout[0]);

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(40),
            Constraint::Percentage(35),
        ])
        .split(layout[1]);

    render_parent_column(frame, app, columns[0]);
    render_current_column(frame, app, columns[1]);
    render_right_column(frame, app, columns[2]);
    render_search_dialog(frame, app);
    render_ctrl_menu(frame, app);

    frame.render_widget(
        Paragraph::new(vec![
            Line::from(app.message.as_str()),
            Line::from("Ctrl menu (Ctrl+Espace secours) · Ctrl+Q quitter · f/F · s/S"),
        ])
        .block(Block::bordered().title(" État "))
        .wrap(Wrap { trim: true }),
        layout[2],
    );
}

fn render_ctrl_menu(frame: &mut Frame, app: &App) {
    let Some(menu) = &app.ctrl_menu else {
        return;
    };

    let area = centered_rect(48, 60, frame.area());
    frame.render_widget(Clear, area);
    if menu.delete_confirmation {
        let choices = [
            (DeleteChoice::Permanent, "Définitif"),
            (DeleteChoice::No, "Non"),
            (DeleteChoice::Trash, "Corbeille"),
        ];
        let spans = choices
            .into_iter()
            .flat_map(|(choice, label)| {
                let selected = choice == menu.delete_choice;
                let style = if selected {
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(Color::White)
                };
                [
                    Span::raw("  "),
                    Span::styled(format!(" {label} "), style),
                    Span::raw("  "),
                ]
            })
            .collect::<Vec<_>>();
        let dialog = Paragraph::new(vec![
            Line::from("Confirmer l’effacement de l’élément sélectionné ?"),
            Line::from(""),
            Line::from(spans),
            Line::from(""),
            Line::from("← définitif · → corbeille · Entrée confirmer · Échap annuler"),
        ])
        .block(Block::bordered().title(" Effacer "))
        .wrap(Wrap { trim: true });
        frame.render_widget(dialog, area);
        return;
    }

    let actions = [
        "Copier (inactif)",
        "Coller (inactif)",
        "Déplacer (inactif)",
        "Exécuter (inactif)",
        "Effacer…",
    ];
    let lines = actions
        .iter()
        .enumerate()
        .map(|(index, action)| {
            let style = if index == menu.selected {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else if index == 4 {
                Style::default().fg(Color::Red)
            } else {
                Style::default().fg(Color::DarkGray)
            };
            Line::from(Span::styled(
                format!(
                    " {} {action}",
                    if index == menu.selected { ">" } else { " " }
                ),
                style,
            ))
        })
        .collect::<Vec<_>>();
    let dialog = Paragraph::new(lines)
        .block(
            Block::bordered()
                .title(" Ctrl menu ")
                .title_bottom(Line::from("↑/↓ choisir · Entrée valider · Échap fermer").centered()),
        )
        .wrap(Wrap { trim: true });
    frame.render_widget(dialog, area);
}

fn render_search_dialog(frame: &mut Frame, app: &App) {
    let Some(search) = app
        .search_input
        .as_ref()
        .filter(|search| search.mode.is_recursive() && !search.started)
    else {
        return;
    };

    let area = centered_rect(60, 30, frame.area());
    let dialog = Paragraph::new(vec![
        Line::from("Rechercher dans le dossier courant et ses sous-dossiers."),
        Line::from(""),
        Line::from(format!("> {}_", search.query)),
        Line::from("Entrée : lancer | Échap : annuler"),
    ])
    .block(Block::bordered().title(format!(" {} ", search.mode.label())))
    .wrap(Wrap { trim: true });
    frame.render_widget(Clear, area);
    frame.render_widget(dialog, area);
}

pub fn selected_entry_at(
    area: ratatui::layout::Rect,
    selected: usize,
    column: u16,
    row: u16,
) -> bool {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(4),
        ])
        .split(area);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(40),
            Constraint::Percentage(35),
        ])
        .split(layout[1]);
    let current = columns[1];
    let inner_height = current.height.saturating_sub(2);
    if inner_height == 0
        || column <= current.x
        || column >= current.x + current.width.saturating_sub(1)
    {
        return false;
    }
    let visible_row = selected.min(inner_height as usize - 1) as u16;
    row == current.y + 1 + visible_row
}

fn centered_rect(
    percent_x: u16,
    percent_y: u16,
    area: ratatui::layout::Rect,
) -> ratatui::layout::Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn render_parent_column(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let title = app
        .current_dir
        .parent()
        .map(|path| format!(" Parent: {} ", path.display()))
        .unwrap_or_else(|| " Parent ".to_owned());
    let items = app.parent_entries.iter().map(|entry| entry_item(entry));
    let selected = app
        .parent_entries
        .iter()
        .position(|entry| entry.path == app.current_dir);
    let list = file_list(items, Block::bordered().title(title), false);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_current_column(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    let items = app.visible_entries.iter().map(entry_item);
    let footer = app
        .search_input
        .as_ref()
        .map(|search| {
            let key = match search.mode {
                SearchMode::Filter => "f",
                SearchMode::FuzzyFilter => "F",
                SearchMode::SearchRecursive => "s",
                SearchMode::FuzzySearchRecursive => "S",
            };
            let action = if search.scanning {
                "indexation… Échap annuler"
            } else {
                "Entrée valider, Échap annuler"
            };
            format!("{key}: {}_ | {action}", search.query)
        })
        .unwrap_or_else(|| {
            "↑↓ déplacer | PgUp/Dn page | Home/End | Entrée choisir | Kitty ≥0.47 : glisser"
                .to_owned()
        });
    let list = file_list(
        items,
        Block::bordered()
            .title(" Dossier courant ")
            .title_bottom(Line::from(footer).centered()),
        true,
    );
    let mut state = ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_right_column(frame: &mut Frame, app: &App, area: ratatui::layout::Rect) {
    match &app.right_pane {
        RightPane::Directory(entries) => {
            let selected_name = app
                .visible_entries
                .get(app.selected)
                .map(|entry| entry.display_name.as_str())
                .unwrap_or("Dossier");
            let items = entries.iter().map(entry_item);
            let list = file_list(
                items,
                Block::bordered().title(format!(" Contenu: {selected_name} ")),
                false,
            );
            frame.render_widget(list, area);
        }
        RightPane::Preview(description) => {
            let selected_name = app
                .visible_entries
                .get(app.selected)
                .map(|entry| entry.display_name.as_str())
                .unwrap_or("Aperçu");
            let preview = Paragraph::new(description.as_str())
                .block(Block::bordered().title(format!(" Fichier: {selected_name} ")))
                .wrap(Wrap { trim: true });
            frame.render_widget(preview, area);
        }
    }
}

fn entry_item(entry: &Entry) -> ListItem<'static> {
    let marker = if entry.is_dir { "[D] " } else { "" };
    let style = if entry.is_dir {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default()
    };
    ListItem::new(format!("{marker}{}", entry.display_name)).style(style)
}

fn file_list<'a>(
    items: impl Iterator<Item = ListItem<'a>>,
    block: Block<'a>,
    highlight: bool,
) -> List<'a> {
    let mut list = List::new(items).block(block);
    if highlight {
        list = list
            .highlight_style(
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> ");
    }
    list
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use super::selected_entry_at;

    #[test]
    fn hit_tests_the_selected_item_in_the_current_column() {
        let area = Rect::new(0, 0, 100, 30);
        assert!(selected_entry_at(area, 0, 26, 4));
        assert!(!selected_entry_at(area, 0, 26, 5));
        assert!(!selected_entry_at(area, 0, 4, 4));
        assert!(selected_entry_at(area, 30, 26, 24));
    }
}
