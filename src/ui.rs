use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

use crate::{
    app::{App, CTRL_MENU_ITEMS, DeleteChoice, RightPane},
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

    let area = radial_menu_area(frame.area());
    frame.render_widget(Clear, area);
    if menu.delete_confirmation {
        render_radial_items(
            frame,
            area,
            &["Corbeille [T/←]", "Définitif [P/→]"],
            &[
                menu.delete_choice == DeleteChoice::Trash,
                menu.delete_choice == DeleteChoice::Permanent,
            ],
        );
        render_radial_center(frame, area, "Effacer · relâcher");
        return;
    }

    let labels = CTRL_MENU_ITEMS.map(|(label, shortcut)| format!("{label} [{shortcut}]"));
    let selected = (0..labels.len())
        .map(|index| menu.selected == Some(index))
        .collect::<Vec<_>>();
    render_radial_items(frame, area, &labels, &selected);
    render_radial_center(frame, area, "Relâcher Ctrl");
}

fn radial_menu_area(area: ratatui::layout::Rect) -> ratatui::layout::Rect {
    centered_rect(85, 75, area)
}

fn render_radial_items(
    frame: &mut Frame,
    area: ratatui::layout::Rect,
    labels: &[impl AsRef<str>],
    selected: &[bool],
) {
    let centers = radial_item_centers(area, labels.len());
    for (index, ((center_x, center_y), label)) in centers.iter().zip(labels).enumerate() {
        let label = label.as_ref();
        let width = (label.chars().count() as u16 + 4).min(area.width);
        let x = center_x.saturating_sub(width / 2).max(area.x);
        let y = center_y.saturating_sub(1).max(area.y);
        let item_area = ratatui::layout::Rect::new(
            x,
            y,
            width.min(area.x + area.width - x),
            3.min(area.y + area.height - y),
        );
        let style = if selected.get(index).copied().unwrap_or(false) {
            Style::default()
                .fg(Color::Black)
                .bg(Color::Yellow)
                .add_modifier(Modifier::BOLD)
        } else if label.contains("Effacer") || label.contains("Définitif") {
            Style::default().fg(Color::Red)
        } else {
            Style::default().fg(Color::White)
        };
        frame.render_widget(
            Paragraph::new(label)
                .alignment(ratatui::layout::Alignment::Center)
                .style(style)
                .block(Block::bordered().style(style)),
            item_area,
        );
    }
}

fn render_radial_center(frame: &mut Frame, area: ratatui::layout::Rect, title: &str) {
    let center = rect_center(area);
    let label = title.to_owned();
    let width = (label.chars().count() as u16 + 2).min(area.width);
    let x = center.x.saturating_sub(width / 2).max(area.x);
    let y = center.y;
    frame.render_widget(
        Paragraph::new(label)
            .alignment(ratatui::layout::Alignment::Center)
            .block(Block::bordered().title(" CTRL ")),
        ratatui::layout::Rect::new(
            x,
            y,
            width.min(area.x + area.width - x),
            3.min(area.y + area.height - y),
        ),
    );
}

fn radial_item_centers(area: ratatui::layout::Rect, item_count: usize) -> Vec<(u16, u16)> {
    let center = rect_center(area);
    let radius_x = (area.width / 2).saturating_sub(11).max(4);
    let radius_y = (area.height / 2).saturating_sub(2).max(2);
    radial_item_centers_normalized(item_count)
        .iter()
        .map(|(x, y)| {
            (
                (f32::from(center.x) + x * f32::from(radius_x))
                    .round()
                    .clamp(f32::from(area.x), f32::from(area.x + area.width - 1))
                    as u16,
                (f32::from(center.y) + y * f32::from(radius_y))
                    .round()
                    .clamp(f32::from(area.y), f32::from(area.y + area.height - 1))
                    as u16,
            )
        })
        .collect()
}

pub fn radial_menu_option_at(
    area: ratatui::layout::Rect,
    delete_submenu: bool,
    column: u16,
    row: u16,
) -> Option<usize> {
    let area = radial_menu_area(area);
    let center = rect_center(area);
    let radius_x = (area.width / 2).saturating_sub(11).max(4);
    let radius_y = (area.height / 2).saturating_sub(2).max(2);
    let dx = (f32::from(column) - f32::from(center.x)) / f32::from(radius_x);
    let dy = (f32::from(row) - f32::from(center.y)) / f32::from(radius_y);
    let distance = (dx * dx + dy * dy).sqrt();
    if distance < 0.2 || distance > 1.4 {
        return None;
    }
    let count = if delete_submenu { 2 } else { 5 };
    radial_item_centers_normalized(count)
        .iter()
        .enumerate()
        .min_by(|(_, (left_x, left_y)), (_, (right_x, right_y))| {
            let left_distance = (dx - left_x).powi(2) + (dy - left_y).powi(2);
            let right_distance = (dx - right_x).powi(2) + (dy - right_y).powi(2);
            left_distance.total_cmp(&right_distance)
        })
        .map(|(index, _)| index)
}

fn radial_item_centers_normalized(item_count: usize) -> &'static [(f32, f32)] {
    const MAIN: &[(f32, f32)] = &[
        (0.0, -0.85),
        (0.95, -0.05),
        (0.55, 0.8),
        (-0.55, 0.8),
        (-0.95, -0.05),
    ];
    const DELETE: &[(f32, f32)] = &[(-0.65, 0.0), (0.65, 0.0)];
    if item_count == 2 { DELETE } else { MAIN }
}

fn rect_center(area: ratatui::layout::Rect) -> ratatui::layout::Position {
    ratatui::layout::Position::new(area.x + area.width / 2, area.y + area.height / 2)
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

pub fn entry_index_at(
    area: ratatui::layout::Rect,
    entries_len: usize,
    selected: usize,
    column: u16,
    row: u16,
) -> Option<usize> {
    let current = current_column(area);
    let inner_width = current.width.saturating_sub(2);
    let inner_height = current.height.saturating_sub(2);
    if inner_width == 0
        || inner_height == 0
        || column <= current.x
        || column >= current.x + current.width.saturating_sub(1)
        || row <= current.y
        || row >= current.y + current.height.saturating_sub(1)
    {
        return None;
    }
    let offset = selected.saturating_sub(inner_height as usize - 1);
    let index = offset + usize::from(row - current.y - 1);
    (index < entries_len).then_some(index)
}

pub fn is_selected_entry_at(
    area: ratatui::layout::Rect,
    entries_len: usize,
    selected: usize,
    column: u16,
    row: u16,
) -> bool {
    let matches_selected =
        |column, row| entry_index_at(area, entries_len, selected, column, row) == Some(selected);
    matches_selected(column, row)
        || column
            .checked_sub(1)
            .zip(row.checked_sub(1))
            .is_some_and(|(column, row)| matches_selected(column, row))
}

pub fn current_column_contains(area: ratatui::layout::Rect, column: u16, row: u16) -> bool {
    let current = current_column(area);
    column > current.x
        && column < current.x + current.width.saturating_sub(1)
        && row > current.y
        && row < current.y + current.height.saturating_sub(1)
}

fn current_column(area: ratatui::layout::Rect) -> ratatui::layout::Rect {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(4),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Percentage(40),
            Constraint::Percentage(35),
        ])
        .split(layout[1])[1]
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
            "Clic choisir | double-clic dossier | molette déplacer | Kitty ≥0.47 : glisser"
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

    use super::{entry_index_at, is_selected_entry_at, radial_menu_option_at};

    #[test]
    fn hit_tests_the_selected_item_in_the_current_column() {
        let area = Rect::new(0, 0, 100, 30);
        assert_eq!(entry_index_at(area, 40, 0, 26, 4), Some(0));
        assert_eq!(entry_index_at(area, 40, 0, 26, 5), Some(1));
        assert_eq!(entry_index_at(area, 40, 0, 4, 4), None);
        assert_eq!(entry_index_at(area, 40, 30, 26, 24), Some(30));
        assert_eq!(entry_index_at(area, 100, 0, 26, 5), Some(1));
        assert_eq!(entry_index_at(area, 10, 0, 26, 24), None);
        assert!(is_selected_entry_at(area, 40, 0, 26, 4));
        assert!(is_selected_entry_at(area, 40, 0, 27, 5));
        assert!(!is_selected_entry_at(area, 40, 0, 26, 5));
    }

    #[test]
    fn radial_menu_maps_directions_to_wheel_options() {
        let area = Rect::new(0, 0, 100, 30);
        assert_eq!(radial_menu_option_at(area, false, 50, 7), Some(0));
        assert_eq!(radial_menu_option_at(area, false, 80, 15), Some(1));
        assert_eq!(radial_menu_option_at(area, false, 68, 22), Some(2));
        assert_eq!(radial_menu_option_at(area, false, 32, 22), Some(3));
        assert_eq!(radial_menu_option_at(area, false, 20, 15), Some(4));
        assert_eq!(radial_menu_option_at(area, true, 29, 15), Some(0));
        assert_eq!(radial_menu_option_at(area, true, 71, 15), Some(1));
        assert_eq!(radial_menu_option_at(area, false, 50, 15), None);
    }
}
