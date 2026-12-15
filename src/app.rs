#[cfg(unix)]
use std::time::Instant;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::mpsc::TryRecvError,
    time::Duration,
};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::DefaultTerminal;

#[cfg(unix)]
use crate::kitty::{self, DndEvent, InputEvent};
use crate::{
    file_type,
    keyboard::{self, Action},
    search::{self, Entry, SearchMode},
    ui,
};

pub const CTRL_MENU_ITEMS: [(&str, char); 5] = [
    ("Copier (inactif)", 'C'),
    ("Coller (inactif)", 'L'),
    ("Déplacer (inactif)", 'D'),
    ("Exécuter (inactif)", 'E'),
    ("Effacer…", 'F'),
];

pub fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new()?;
    #[cfg(unix)]
    let mut kitty_input = if env::var_os("KITTY_WINDOW_ID").is_some() {
        Some(kitty::Input::new()?)
    } else {
        None
    };
    #[cfg(unix)]
    let mut kitty_dnd_id = None;
    #[cfg(unix)]
    let mut kitty_dnd_enabled = false;
    #[cfg(unix)]
    let mut kitty_mouse_enabled = false;
    #[cfg(unix)]
    let mut last_mouse_click = None;

    let result = (|| -> io::Result<()> {
        #[cfg(unix)]
        if kitty_input.is_some() {
            kitty::enable_mouse_capture()?;
            kitty_mouse_enabled = true;
            kitty::query_support()?;
        }

        loop {
            terminal.draw(|frame| ui::render(frame, &app))?;

            app.poll_recursive_search();

            #[cfg(unix)]
            if let Some(input) = &mut kitty_input {
                for input_event in input.read_events(Duration::from_millis(50))? {
                    match input_event {
                        InputEvent::Key(key) => {
                            if is_terminal_control_modifier(key.code) {
                                match key.kind {
                                    termina::event::KeyEventKind::Press => {
                                        app.open_ctrl_menu(true);
                                    }
                                    termina::event::KeyEventKind::Release => {
                                        app.release_ctrl_menu()?;
                                    }
                                    termina::event::KeyEventKind::Repeat => {}
                                }
                                continue;
                            }
                            if let Some(key) = kitty::crossterm_key(key)
                                && process_key(&mut app, terminal, key)?
                            {
                                app.cancel_recursive_search();
                                app.save_current_dir()?;
                                return Ok(());
                            }
                        }
                        InputEvent::Mouse(mouse) => {
                            process_mouse(&mut app, terminal, mouse, &mut last_mouse_click)?;
                        }
                        InputEvent::Dnd(DndEvent::Supported(id)) if !kitty_dnd_enabled => {
                            kitty_dnd_id = id;
                            kitty::enable_drag(kitty_dnd_id.as_deref())?;
                            kitty_dnd_enabled = true;
                        }
                        InputEvent::Dnd(DndEvent::Offer { x, y, id }) => {
                            if app.ctrl_menu.is_some()
                                || app.search_input.is_some()
                                || app.recursive_results
                            {
                                continue;
                            }
                            let size = terminal.size()?;
                            let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                            let Some(entry) = app.visible_entries.get(app.selected) else {
                                continue;
                            };
                            if !ui::is_selected_entry_at(
                                area,
                                app.visible_entries.len(),
                                app.selected,
                                x,
                                y,
                            ) {
                                continue;
                            }
                            let id = id.as_deref().or(kitty_dnd_id.as_deref());
                            match kitty::start_drag(&entry.path, id) {
                                Ok(()) => app.message = format!("Glisser : {}", entry.display_name),
                                Err(error) => {
                                    app.message = format!(
                                        "Impossible de glisser {} : {error}",
                                        entry.display_name
                                    )
                                }
                            }
                        }
                        InputEvent::Dnd(DndEvent::Supported(_)) => {}
                    }
                }
                continue;
            }

            if event::poll(Duration::from_millis(50))?
                && let Event::Key(key) = event::read()?
                && process_key(&mut app, terminal, key)?
            {
                app.cancel_recursive_search();
                app.save_current_dir()?;
                break;
            }
        }
        Ok(())
    })();

    #[cfg(unix)]
    let dnd_cleanup = if kitty_dnd_enabled {
        kitty::disable_drag(kitty_dnd_id.as_deref())
    } else {
        Ok(())
    };
    #[cfg(unix)]
    let mouse_cleanup = if kitty_mouse_enabled {
        kitty::disable_mouse_capture()
    } else {
        Ok(())
    };
    result?;
    #[cfg(unix)]
    dnd_cleanup?;
    #[cfg(unix)]
    mouse_cleanup?;
    Ok(())
}

fn process_key(app: &mut App, terminal: &mut DefaultTerminal, key: KeyEvent) -> io::Result<bool> {
    let control_key = is_control_modifier(key.code);
    if key.kind != KeyEventKind::Press && !control_key {
        return Ok(false);
    }
    if control_key {
        match key.kind {
            KeyEventKind::Press => app.open_ctrl_menu(true),
            KeyEventKind::Release => app.release_ctrl_menu()?,
            KeyEventKind::Repeat => {}
        }
        return Ok(false);
    }
    let action = keyboard::action_for(key);
    if action == Action::Quit {
        return Ok(true);
    }
    if app.ctrl_menu.is_some() {
        app.handle_ctrl_menu_key(key)?;
    } else if app.search_input.is_some() {
        app.handle_search_key(key)?;
    } else {
        let page_size = terminal.size()?.height.saturating_sub(9).max(1) as usize;
        app.handle(action, page_size)?;
    }
    Ok(false)
}

fn is_control_modifier(code: KeyCode) -> bool {
    matches!(
        code,
        KeyCode::Modifier(
            crossterm::event::ModifierKeyCode::LeftControl
                | crossterm::event::ModifierKeyCode::RightControl
        )
    )
}

#[cfg(unix)]
fn is_terminal_control_modifier(code: termina::event::KeyCode) -> bool {
    matches!(
        code,
        termina::event::KeyCode::Modifier(
            termina::event::ModifierKeyCode::LeftControl
                | termina::event::ModifierKeyCode::RightControl
        )
    )
}

#[cfg(unix)]
fn process_mouse(
    app: &mut App,
    terminal: &mut DefaultTerminal,
    mouse: termina::event::MouseEvent,
    last_click: &mut Option<(usize, Instant)>,
) -> io::Result<()> {
    use termina::event::{MouseButton, MouseEventKind};

    if app.ctrl_menu.is_some() {
        if matches!(mouse.kind, MouseEventKind::Moved | MouseEventKind::Drag(_)) {
            let size = terminal.size()?;
            let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
            let in_delete_submenu = app
                .ctrl_menu
                .as_ref()
                .is_some_and(|menu| menu.delete_confirmation);
            if in_delete_submenu {
                match ui::radial_menu_option_at(area, true, mouse.column, mouse.row) {
                    Some(0) => app.select_delete_choice(DeleteChoice::Trash),
                    Some(_) => app.select_delete_choice(DeleteChoice::Permanent),
                    None => app.select_delete_choice(DeleteChoice::No),
                }
            } else {
                match ui::radial_menu_option_at(area, false, mouse.column, mouse.row) {
                    Some(index) => app.select_ctrl_menu_option(index),
                    None => app.clear_ctrl_menu_selection(),
                }
            }
        }
        *last_click = None;
        return Ok(());
    }

    if app.search_input.is_some() {
        *last_click = None;
        return Ok(());
    }

    let size = terminal.size()?;
    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
    let page_size = size.height.saturating_sub(9).max(1) as usize;
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            let Some(index) = ui::entry_index_at(
                area,
                app.visible_entries.len(),
                app.selected,
                mouse.column,
                mouse.row,
            ) else {
                *last_click = None;
                return Ok(());
            };
            let is_double_click = last_click.is_some_and(|(previous, time)| {
                previous == index && time.elapsed() < Duration::from_millis(400)
            });
            app.selected = index;
            app.refresh_right_pane();
            if is_double_click && app.visible_entries[index].is_dir {
                app.handle(Action::Open, page_size)?;
                *last_click = None;
            } else {
                *last_click = Some((index, Instant::now()));
            }
        }
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp
            if ui::current_column_contains(area, mouse.column, mouse.row) =>
        {
            let action = if mouse.kind == MouseEventKind::ScrollDown {
                Action::MoveDown
            } else {
                Action::MoveUp
            };
            app.handle(action, page_size)?;
            *last_click = None;
        }
        _ => {}
    }
    Ok(())
}

pub struct App {
    pub current_dir: PathBuf,
    pub parent_entries: Vec<Entry>,
    pub entries: Vec<Entry>,
    pub visible_entries: Vec<Entry>,
    pub selected: usize,
    pub right_pane: RightPane,
    pub message: String,
    pub search_input: Option<SearchInput>,
    pub recursive_results: bool,
    pub ctrl_menu: Option<CtrlMenu>,
    search_origin: Option<SearchOrigin>,
    recursive_search: Option<search::RecursiveSearch>,
    state_file: PathBuf,
}

pub struct CtrlMenu {
    pub selected: Option<usize>,
    pub held: bool,
    pub delete_confirmation: bool,
    pub delete_choice: DeleteChoice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteChoice {
    Permanent,
    No,
    Trash,
}

struct SearchOrigin {
    current_dir: PathBuf,
    parent_entries: Vec<Entry>,
    entries: Vec<Entry>,
    visible_entries: Vec<Entry>,
    selected: usize,
    recursive_results: bool,
}

pub struct SearchInput {
    pub mode: SearchMode,
    pub query: String,
    pub candidates: Vec<Entry>,
    previous_visible: Vec<Entry>,
    previous_selected: usize,
    previous_recursive_results: bool,
    pub started: bool,
    pub scanning: bool,
}

pub enum RightPane {
    Directory(Vec<Entry>),
    Preview(String),
}

impl App {
    fn new() -> io::Result<Self> {
        let fallback = env::current_dir()?;
        let state_path = state_file_path()?;
        let (current_dir, restore_message) = load_last_directory(&state_path, &fallback)?;
        let mut app = Self {
            current_dir,
            parent_entries: Vec::new(),
            entries: Vec::new(),
            visible_entries: Vec::new(),
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: restore_message,
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: state_path,
        };
        app.load_entries()?;
        app.refresh_right_pane();
        Ok(app)
    }

    fn handle(&mut self, action: Action, page_size: usize) -> io::Result<()> {
        match action {
            Action::MoveUp => {
                self.selected = self.selected.saturating_sub(1);
                self.refresh_right_pane();
            }
            Action::MoveDown => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(self.visible_entries.len().saturating_sub(1));
                self.refresh_right_pane();
            }
            Action::PageUp => {
                self.selected = self.selected.saturating_sub(page_size);
                self.refresh_right_pane();
            }
            Action::PageDown => {
                self.selected = self
                    .selected
                    .saturating_add(page_size)
                    .min(self.visible_entries.len().saturating_sub(1));
                self.refresh_right_pane();
            }
            Action::First => {
                self.selected = 0;
                self.refresh_right_pane();
            }
            Action::Last => {
                self.selected = self.visible_entries.len().saturating_sub(1);
                self.refresh_right_pane();
            }
            Action::Open => self.open_selected()?,
            Action::OpenCtrlMenu => {
                self.open_ctrl_menu(false);
            }
            Action::MoveLeft | Action::GoToParent => self.go_to_parent()?,
            Action::Escape => self.restore_search_origin()?,
            Action::Filter => self.begin_search(SearchMode::Filter)?,
            Action::FuzzyFilter => self.begin_search(SearchMode::FuzzyFilter)?,
            Action::SearchRecursive => self.begin_search(SearchMode::SearchRecursive)?,
            Action::FuzzySearchRecursive => self.begin_search(SearchMode::FuzzySearchRecursive)?,
            Action::Quit | Action::None => {}
        }

        Ok(())
    }

    fn handle_ctrl_menu_key(&mut self, key: KeyEvent) -> io::Result<()> {
        let Some(menu) = &self.ctrl_menu else {
            return Ok(());
        };
        let delete_confirmation = menu.delete_confirmation;
        let selected = menu.selected;
        let delete_choice = menu.delete_choice;
        let held = menu.held;

        if delete_confirmation {
            match key.code {
                KeyCode::Esc => {
                    if let Some(menu) = &mut self.ctrl_menu {
                        menu.delete_confirmation = false;
                        menu.delete_choice = DeleteChoice::No;
                        menu.selected = None;
                    }
                }
                KeyCode::Left => {
                    self.select_delete_choice(DeleteChoice::Trash);
                }
                KeyCode::Right => {
                    self.select_delete_choice(DeleteChoice::Permanent);
                }
                KeyCode::Char('t' | 'T') => self.select_delete_choice(DeleteChoice::Trash),
                KeyCode::Char('p' | 'P') => self.select_delete_choice(DeleteChoice::Permanent),
                KeyCode::Enter if !held && delete_choice != DeleteChoice::No => {
                    self.delete_selected(delete_choice)?
                }
                KeyCode::Enter if !held => {
                    self.message = "Effacement annulé.".to_owned();
                    self.ctrl_menu = None;
                }
                KeyCode::Char('q' | 'Q') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.ctrl_menu = None;
                }
                _ => {}
            }
            return Ok(());
        }

        if let KeyCode::Char(character) = key.code
            && let Some(index) = ctrl_menu_item_for_shortcut(character)
        {
            self.select_ctrl_menu_option(index);
            return Ok(());
        }

        match key.code {
            KeyCode::Esc => self.ctrl_menu = None,
            KeyCode::Up => {
                self.select_ctrl_menu_option(0);
            }
            KeyCode::Down => {
                self.select_ctrl_menu_option(2);
            }
            KeyCode::Right => {
                self.select_ctrl_menu_option(1);
            }
            KeyCode::Left => {
                self.select_ctrl_menu_option(4);
            }
            KeyCode::Enter if !held => {
                self.activate_ctrl_menu_item(selected.unwrap_or(usize::MAX))?
            }
            KeyCode::Char('q' | 'Q') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.ctrl_menu = None;
            }
            _ => {}
        }
        Ok(())
    }

    fn activate_ctrl_menu_item(&mut self, selected: usize) -> io::Result<()> {
        match selected {
            0..=3 => self.message = "Cette action sera activée ultérieurement.".to_owned(),
            4 => {
                if let Some(menu) = &mut self.ctrl_menu {
                    menu.delete_confirmation = true;
                    menu.delete_choice = DeleteChoice::No;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn open_ctrl_menu(&mut self, held: bool) {
        if self.visible_entries.get(self.selected).is_some() {
            self.ctrl_menu = Some(CtrlMenu {
                selected: None,
                held,
                delete_confirmation: false,
                delete_choice: DeleteChoice::No,
            });
        } else {
            self.message = "Aucun élément sélectionné.".to_owned();
        }
    }

    fn select_ctrl_menu_option(&mut self, selected: usize) {
        if let Some(menu) = &mut self.ctrl_menu {
            if menu.selected == Some(selected) {
                return;
            }
            menu.selected = Some(selected);
            menu.delete_confirmation = selected == 4;
            menu.delete_choice = DeleteChoice::No;
        }
    }

    fn clear_ctrl_menu_selection(&mut self) {
        if let Some(menu) = &mut self.ctrl_menu {
            menu.selected = None;
            menu.delete_confirmation = false;
            menu.delete_choice = DeleteChoice::No;
        }
    }

    fn select_delete_choice(&mut self, choice: DeleteChoice) {
        if let Some(menu) = &mut self.ctrl_menu
            && menu.delete_confirmation
        {
            menu.delete_choice = choice;
        }
    }

    fn release_ctrl_menu(&mut self) -> io::Result<()> {
        let Some(menu) = self.ctrl_menu.as_ref().filter(|menu| menu.held) else {
            return Ok(());
        };
        let selected = menu.selected;
        let delete_confirmation = menu.delete_confirmation;
        let delete_choice = menu.delete_choice;
        self.ctrl_menu = None;

        if delete_confirmation {
            if delete_choice == DeleteChoice::No {
                self.message = "Effacement annulé.".to_owned();
            } else {
                self.delete_selected(delete_choice)?;
            }
        } else if let Some(selected) = selected {
            if selected == 4 {
                self.message = "Effacement annulé.".to_owned();
            } else {
                self.message = "Cette action sera activée ultérieurement.".to_owned();
            }
        }
        Ok(())
    }

    fn delete_selected(&mut self, choice: DeleteChoice) -> io::Result<()> {
        let Some(entry) = self.visible_entries.get(self.selected) else {
            self.ctrl_menu = None;
            self.message = "Aucun élément sélectionné.".to_owned();
            return Ok(());
        };
        let path = entry.path.clone();
        let display_name = entry.display_name.clone();
        let previous_selected = self.selected;

        let result = match choice {
            DeleteChoice::Trash => trash::delete(&path).map_err(io::Error::other),
            DeleteChoice::Permanent => remove_path_permanently(&path),
            DeleteChoice::No => Ok(()),
        };

        self.ctrl_menu = None;
        match result {
            Ok(()) => {
                if choice == DeleteChoice::No {
                    self.message = "Effacement annulé.".to_owned();
                } else if self.recursive_results {
                    self.restore_search_origin()?;
                    self.message = match choice {
                        DeleteChoice::Trash => format!("{display_name} déplacé à la corbeille."),
                        DeleteChoice::Permanent => {
                            format!("{display_name} effacé définitivement.")
                        }
                        DeleteChoice::No => unreachable!(),
                    };
                } else {
                    self.load_entries()?;
                    self.selected = previous_selected.min(self.entries.len().saturating_sub(1));
                    self.refresh_right_pane();
                    self.message = match choice {
                        DeleteChoice::Trash => format!("{display_name} déplacé à la corbeille."),
                        DeleteChoice::Permanent => {
                            format!("{display_name} effacé définitivement.")
                        }
                        DeleteChoice::No => unreachable!(),
                    };
                }
            }
            Err(error) => {
                self.message = format!("Impossible d'effacer {display_name} : {error}");
            }
        }
        Ok(())
    }

    fn load_entries(&mut self) -> io::Result<()> {
        self.entries = search::read_directory(&self.current_dir)?;
        self.visible_entries.clone_from(&self.entries);
        self.parent_entries = parent_directory_entries(&self.current_dir)?;
        self.search_input = None;
        self.recursive_results = false;
        self.selected = 0;
        if self.message.is_empty() {
            self.message = format!("{} élément(s)", self.entries.len());
        } else {
            self.message = format!("{} — {} élément(s)", self.message, self.entries.len());
        }
        Ok(())
    }

    fn open_selected(&mut self) -> io::Result<()> {
        if self.recursive_results {
            return self.teleport_to_selected();
        }

        let Some(entry) = self.visible_entries.get(self.selected) else {
            return Ok(());
        };

        if entry.is_dir {
            self.current_dir = entry.path.clone();
            self.message.clear();
            self.load_entries()?;
            self.refresh_right_pane();
            self.save_current_dir()?;
        }

        Ok(())
    }

    fn go_to_parent(&mut self) -> io::Result<()> {
        if let Some(parent) = self.current_dir.parent() {
            let previous_dir = self.current_dir.clone();
            self.current_dir = parent.to_path_buf();
            self.message.clear();
            self.load_entries()?;
            if let Some(index) = self
                .visible_entries
                .iter()
                .position(|entry| entry.path == previous_dir)
            {
                self.selected = index;
            }
            self.refresh_right_pane();
            self.save_current_dir()?;
        }
        Ok(())
    }

    fn refresh_right_pane(&mut self) {
        let Some(entry) = self.visible_entries.get(self.selected) else {
            self.right_pane = RightPane::Preview("Aucune sélection.".to_owned());
            return;
        };

        if entry.is_dir {
            self.right_pane = match search::read_directory(&entry.path) {
                Ok(entries) => RightPane::Directory(entries),
                Err(error) => {
                    RightPane::Preview(format!("Impossible de lire ce dossier : {error}"))
                }
            };
        } else {
            let description = match file_type::detect_file(&entry.path) {
                Ok(kind) => format!("Format détecté : {}", kind.description()),
                Err(error) => format!("Impossible de lire l'en-tête : {error}"),
            };
            self.right_pane = RightPane::Preview(description);
        }
    }

    fn begin_search(&mut self, mode: SearchMode) -> io::Result<()> {
        self.cancel_recursive_search();
        let recursive = mode.is_recursive();
        let candidates = if recursive {
            Vec::new()
        } else {
            self.entries.clone()
        };
        self.search_input = Some(SearchInput {
            mode,
            query: String::new(),
            candidates,
            previous_visible: self.visible_entries.clone(),
            previous_selected: self.selected,
            previous_recursive_results: self.recursive_results,
            started: !recursive,
            scanning: false,
        });
        if recursive {
            self.message = format!("Saisissez une recherche {}.", mode.label());
        } else {
            self.apply_search_input();
        }
        Ok(())
    }

    fn handle_search_key(&mut self, key: KeyEvent) -> io::Result<()> {
        match key.code {
            KeyCode::Esc => {
                self.cancel_recursive_search();
                let recursive_search_started = self
                    .search_input
                    .as_ref()
                    .is_some_and(|search| search.mode.is_recursive() && search.started);
                if recursive_search_started && self.search_origin.is_some() {
                    self.search_input = None;
                    self.restore_search_origin()?;
                    return Ok(());
                }
                if let Some(search) = self.search_input.take() {
                    self.visible_entries = search.previous_visible;
                    self.selected = search
                        .previous_selected
                        .min(self.visible_entries.len().saturating_sub(1));
                    self.recursive_results = search.previous_recursive_results;
                }
                self.message = "Recherche annulée.".to_owned();
                self.refresh_right_pane();
            }
            KeyCode::Enter => {
                let Some(search) = self.search_input.as_ref() else {
                    return Ok(());
                };
                if search.mode.is_recursive() && !search.started {
                    self.start_recursive_search();
                } else if search.scanning {
                    self.message = "Recherche en cours; Échap pour annuler.".to_owned();
                } else if let Some(search) = self.search_input.take() {
                    self.recursive_results = false;
                    self.message = format!(
                        "{} «{}» — {} résultat(s)",
                        search.mode.label(),
                        search.query,
                        self.visible_entries.len()
                    );
                }
            }
            KeyCode::Backspace => {
                if let Some(search) = &mut self.search_input {
                    search.query.pop();
                }
                self.apply_search_input();
            }
            KeyCode::Char(character)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                if let Some(search) = &mut self.search_input {
                    search.query.push(character);
                }
                self.apply_search_input();
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_search_input(&mut self) {
        let Some(search) = &self.search_input else {
            return;
        };
        let mode = search.mode;
        let query = search.query.clone();
        let started = search.started;
        let scanning = search.scanning;
        if mode.is_recursive() && !started {
            return;
        }
        let results = search::filter_entries(&search.candidates, mode, &query);
        self.visible_entries = results;
        self.selected = 0;
        if scanning {
            self.message = format!("{} «{}» — indexation en cours…", mode.label(), query);
            self.right_pane = RightPane::Preview("Recherche récursive en cours…".to_owned());
        } else {
            self.message = format!(
                "{} «{}» — {} résultat(s)",
                mode.label(),
                query,
                self.visible_entries.len()
            );
            self.refresh_right_pane();
        }
    }

    fn start_recursive_search(&mut self) {
        self.search_origin = Some(SearchOrigin {
            current_dir: self.current_dir.clone(),
            parent_entries: self.parent_entries.clone(),
            entries: self.entries.clone(),
            visible_entries: self.visible_entries.clone(),
            selected: self.selected,
            recursive_results: self.recursive_results,
        });
        if let Some(search) = &mut self.search_input {
            search.started = true;
            search.scanning = true;
        }
        self.recursive_results = false;
        self.visible_entries.clear();
        self.selected = 0;
        self.recursive_search = Some(search::RecursiveSearch::start(self.current_dir.clone()));
        self.apply_search_input();
    }

    fn poll_recursive_search(&mut self) {
        let outcome = match self.recursive_search.as_ref() {
            Some(search) => search.try_recv(),
            None => return,
        };

        match outcome {
            Ok(Ok(entries)) => {
                self.recursive_search = None;
                if let Some(search) = &mut self.search_input {
                    search.candidates = entries;
                    search.scanning = false;
                }
                self.apply_search_input();
                if let Some(search) = self.search_input.take() {
                    self.message = format!(
                        "{} «{}» — {} résultat(s)",
                        search.mode.label(),
                        search.query,
                        self.visible_entries.len()
                    );
                    self.recursive_results = true;
                }
            }
            Ok(Err(error)) => {
                self.recursive_search = None;
                if let Some(search) = &mut self.search_input {
                    search.scanning = false;
                }
                self.visible_entries.clear();
                self.message = format!("Échec de la recherche récursive : {error}");
                self.right_pane = RightPane::Preview(self.message.clone());
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.recursive_search = None;
                if let Some(search) = &mut self.search_input {
                    search.scanning = false;
                }
                self.message = "La recherche récursive s'est interrompue.".to_owned();
                self.right_pane = RightPane::Preview(self.message.clone());
            }
        }
    }

    fn cancel_recursive_search(&mut self) {
        if let Some(search) = self.recursive_search.take() {
            search.cancel();
        }
    }

    fn teleport_to_selected(&mut self) -> io::Result<()> {
        let Some(entry) = self.visible_entries.get(self.selected) else {
            return Ok(());
        };
        let target_path = entry.path.clone();
        let Some(parent) = target_path.parent() else {
            return Ok(());
        };

        self.current_dir = parent.to_path_buf();
        self.message.clear();
        self.load_entries()?;
        if let Some(index) = self
            .visible_entries
            .iter()
            .position(|entry| entry.path == target_path)
        {
            self.selected = index;
        }
        self.refresh_right_pane();
        self.save_current_dir()
    }

    fn restore_search_origin(&mut self) -> io::Result<()> {
        let Some(origin) = self.search_origin.take() else {
            return Ok(());
        };
        self.cancel_recursive_search();
        self.search_input = None;
        self.current_dir = origin.current_dir;
        self.parent_entries = origin.parent_entries;
        self.entries = origin.entries;
        self.visible_entries = origin.visible_entries;
        self.selected = origin.selected;
        self.recursive_results = origin.recursive_results;
        self.message = "Retour au point de départ de la recherche.".to_owned();
        self.refresh_right_pane();
        self.save_current_dir()
    }

    fn save_current_dir(&self) -> io::Result<()> {
        save_last_directory(&self.state_file, &self.current_dir)
    }
}

fn parent_directory_entries(current_dir: &Path) -> io::Result<Vec<Entry>> {
    let Some(parent) = current_dir.parent() else {
        return Ok(Vec::new());
    };
    Ok(search::read_directory(parent)?
        .into_iter()
        .filter(|entry| entry.is_dir)
        .collect())
}

fn ctrl_menu_item_for_shortcut(character: char) -> Option<usize> {
    CTRL_MENU_ITEMS
        .iter()
        .position(|(_, shortcut)| shortcut.eq_ignore_ascii_case(&character))
}

fn state_file_path() -> io::Result<PathBuf> {
    let config_dir = match env::var_os("XDG_CONFIG_HOME") {
        Some(path) => PathBuf::from(path),
        None => env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| {
                io::Error::other("Impossible de déterminer le dossier de configuration.")
            })?
            .join(".config"),
    };

    Ok(config_dir.join("chaos-fm").join("last_directory"))
}

fn remove_path_permanently(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || metadata.is_file() {
        fs::remove_file(path)
    } else if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn load_last_directory(state_path: &Path, fallback: &Path) -> io::Result<(PathBuf, String)> {
    let saved_path = match fs::read_to_string(state_path) {
        Ok(path) => path,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok((fallback.to_path_buf(), String::new()));
        }
        Err(error) => return Err(error),
    };

    let saved_path = PathBuf::from(saved_path.trim());
    if saved_path.is_dir() {
        Ok((saved_path, "Dossier précédent restauré.".to_owned()))
    } else {
        Ok((
            fallback.to_path_buf(),
            "Le dossier précédent n'est plus accessible.".to_owned(),
        ))
    }
}

fn save_last_directory(state_path: &Path, directory: &Path) -> io::Result<()> {
    let parent = state_path
        .parent()
        .ok_or_else(|| io::Error::other("Chemin de configuration invalide."))?;
    fs::create_dir_all(parent)?;
    fs::write(state_path, directory.to_string_lossy().as_bytes())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf, time::SystemTime};

    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use super::{
        App, CtrlMenu, DeleteChoice, RightPane, SearchOrigin, ctrl_menu_item_for_shortcut,
        load_last_directory, parent_directory_entries, save_last_directory,
    };
    use crate::keyboard::Action;
    use crate::search::{self, Entry, SearchMode};

    fn temporary_directory() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("chaos-fm-test-{}-{unique}", std::process::id()))
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    fn test_entry(name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            display_name: name.to_owned(),
            path: PathBuf::from(name),
            is_dir: false,
        }
    }

    #[test]
    fn saves_and_restores_last_directory() {
        let root = temporary_directory();
        let directory = root.join("remembered");
        fs::create_dir_all(&directory).unwrap();
        let state_file = root.join("config").join("last_directory");

        save_last_directory(&state_file, &directory).unwrap();
        assert_eq!(
            load_last_directory(&state_file, &root).unwrap().0,
            directory.canonicalize().unwrap()
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn falls_back_when_saved_directory_is_missing() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        let state_file = root.join("last_directory");
        let missing = root.join("missing").to_string_lossy().into_owned();
        fs::write(&state_file, missing).unwrap();

        let (directory, message) = load_last_directory(&state_file, &root).unwrap();
        assert_eq!(directory, root);
        assert!(message.contains("n'est plus accessible"));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn parent_column_lists_only_directories() {
        let root = temporary_directory();
        let child = root.join("child");
        fs::create_dir_all(&child).unwrap();
        fs::write(root.join("note.txt"), "file").unwrap();

        let entries = parent_directory_entries(&child).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, child);
        assert!(entries[0].is_dir);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ctrl_menu_shortcuts_are_unique_and_effacer_opens_confirmation() {
        assert_eq!(ctrl_menu_item_for_shortcut('c'), Some(0));
        assert_eq!(ctrl_menu_item_for_shortcut('L'), Some(1));
        assert_eq!(ctrl_menu_item_for_shortcut('d'), Some(2));
        assert_eq!(ctrl_menu_item_for_shortcut('e'), Some(3));
        assert_eq!(ctrl_menu_item_for_shortcut('f'), Some(4));

        let entries = vec![test_entry("selected.txt")];
        let mut app = App {
            current_dir: PathBuf::from("."),
            parent_entries: Vec::new(),
            visible_entries: entries.clone(),
            entries,
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: Some(CtrlMenu {
                selected: Some(0),
                held: false,
                delete_confirmation: false,
                delete_choice: DeleteChoice::No,
            }),
            search_origin: None,
            recursive_search: None,
            state_file: PathBuf::from("test-config/last-directory"),
        };
        app.handle_ctrl_menu_key(key(KeyCode::Char('F'))).unwrap();
        assert!(app.ctrl_menu.as_ref().unwrap().delete_confirmation);
        assert_eq!(
            app.ctrl_menu.as_ref().unwrap().delete_choice,
            DeleteChoice::No
        );
    }

    #[test]
    fn holding_ctrl_and_releasing_on_a_disabled_action_closes_the_wheel() {
        let entries = vec![test_entry("selected.txt")];
        let mut app = App {
            current_dir: PathBuf::from("."),
            parent_entries: Vec::new(),
            visible_entries: entries.clone(),
            entries,
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: PathBuf::from("test-config/last-directory"),
        };
        app.open_ctrl_menu(true);
        app.select_ctrl_menu_option(0);
        app.release_ctrl_menu().unwrap();

        assert!(app.ctrl_menu.is_none());
        assert_eq!(app.message, "Cette action sera activée ultérieurement.");
    }

    #[test]
    fn holding_ctrl_through_delete_submenu_and_releasing_on_permanent_deletes_the_file() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        let file = root.join("delete.txt");
        fs::write(&file, "delete").unwrap();
        let entry = Entry {
            name: "delete.txt".to_owned(),
            display_name: "delete.txt".to_owned(),
            path: file.clone(),
            is_dir: false,
        };
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            entries: vec![entry.clone()],
            visible_entries: vec![entry],
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.open_ctrl_menu(true);
        app.select_ctrl_menu_option(4);
        assert!(app.ctrl_menu.as_ref().unwrap().delete_confirmation);
        app.select_delete_choice(DeleteChoice::Permanent);
        app.release_ctrl_menu().unwrap();

        assert!(app.ctrl_menu.is_none());
        assert!(!file.exists());
        assert!(app.message.contains("effacé définitivement"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn releasing_ctrl_without_a_delete_choice_never_deletes_the_file() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        let file = root.join("keep.txt");
        fs::write(&file, "keep").unwrap();
        let entry = Entry {
            name: "keep.txt".to_owned(),
            display_name: "keep.txt".to_owned(),
            path: file.clone(),
            is_dir: false,
        };
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            entries: vec![entry.clone()],
            visible_entries: vec![entry],
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.open_ctrl_menu(true);
        app.select_ctrl_menu_option(4);
        app.release_ctrl_menu().unwrap();

        assert!(file.exists());
        assert!(app.ctrl_menu.is_none());
        assert_eq!(app.message, "Effacement annulé.");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn search_filters_live_and_escape_restores_the_previous_list() {
        let entries = vec![test_entry("label.txt"), test_entry("notes.txt")];
        let mut app = App {
            current_dir: PathBuf::from("."),
            parent_entries: Vec::new(),
            visible_entries: entries.clone(),
            entries,
            selected: 1,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: PathBuf::from("test-config/last-directory"),
        };

        app.begin_search(SearchMode::Filter).unwrap();
        for character in "lab".chars() {
            app.handle_search_key(key(KeyCode::Char(character)))
                .unwrap();
        }
        assert_eq!(app.visible_entries.len(), 1);
        assert_eq!(app.visible_entries[0].name, "label.txt");

        app.handle_search_key(key(KeyCode::Esc)).unwrap();
        assert_eq!(app.visible_entries.len(), 2);
        assert_eq!(app.selected, 1);
    }

    #[test]
    fn recursive_search_waits_for_enter_before_starting() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("label.txt"), "test").unwrap();
        let entries = vec![test_entry("label.txt")];
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            visible_entries: entries.clone(),
            entries,
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.begin_search(SearchMode::SearchRecursive).unwrap();
        assert!(!app.search_input.as_ref().unwrap().started);
        assert!(app.recursive_search.is_none());

        app.handle_search_key(key(KeyCode::Enter)).unwrap();
        assert!(app.search_input.as_ref().unwrap().started);
        assert!(app.search_input.as_ref().unwrap().scanning);
        assert!(app.recursive_search.is_some());

        app.handle_search_key(key(KeyCode::Esc)).unwrap();
        assert!(app.search_input.is_none());
        assert!(app.recursive_search.is_none());
        assert_eq!(app.visible_entries.len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn selecting_a_recursive_file_teleports_to_its_parent_and_selects_it() {
        let root = temporary_directory();
        let directory = root.join("nested");
        fs::create_dir_all(&directory).unwrap();
        let file_path = directory.join("target.txt");
        fs::write(&file_path, "test").unwrap();

        let result = Entry {
            name: "target.txt".to_owned(),
            display_name: "nested/target.txt".to_owned(),
            path: file_path.clone(),
            is_dir: false,
        };
        let origin_entries = search::read_directory(&root).unwrap();
        let origin_selected = origin_entries
            .iter()
            .position(|entry| entry.path == directory)
            .unwrap();
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            entries: Vec::new(),
            visible_entries: vec![result],
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: true,
            ctrl_menu: None,
            search_origin: Some(SearchOrigin {
                current_dir: root.clone(),
                parent_entries: Vec::new(),
                entries: origin_entries.clone(),
                visible_entries: origin_entries,
                selected: origin_selected,
                recursive_results: false,
            }),
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.teleport_to_selected().unwrap();

        assert_eq!(app.current_dir, directory);
        assert_eq!(app.visible_entries[app.selected].path, file_path);
        assert!(!app.recursive_results);

        app.restore_search_origin().unwrap();
        assert_eq!(app.current_dir, root);
        assert_eq!(app.visible_entries[app.selected].path, directory);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn page_home_and_end_keys_move_the_selection_through_the_list() {
        let entries: Vec<_> = (0..20)
            .map(|index| test_entry(&format!("file-{index}.txt")))
            .collect();
        let mut app = App {
            current_dir: PathBuf::from("."),
            parent_entries: Vec::new(),
            visible_entries: entries.clone(),
            entries,
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: None,
            search_origin: None,
            recursive_search: None,
            state_file: PathBuf::from("test-config/last-directory"),
        };

        app.handle(Action::PageDown, 5).unwrap();
        assert_eq!(app.selected, 5);
        app.handle(Action::PageUp, 5).unwrap();
        assert_eq!(app.selected, 0);
        app.handle(Action::Last, 5).unwrap();
        assert_eq!(app.selected, 19);
        app.handle(Action::First, 5).unwrap();
        assert_eq!(app.selected, 0);
    }

    #[test]
    fn delete_confirmation_defaults_to_no() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        let file = root.join("keep.txt");
        fs::write(&file, "keep").unwrap();
        let entry = Entry {
            name: "keep.txt".to_owned(),
            display_name: "keep.txt".to_owned(),
            path: file.clone(),
            is_dir: false,
        };
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            entries: vec![entry.clone()],
            visible_entries: vec![entry],
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: Some(CtrlMenu {
                selected: Some(4),
                held: false,
                delete_confirmation: true,
                delete_choice: DeleteChoice::No,
            }),
            search_origin: None,
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.handle_ctrl_menu_key(key(KeyCode::Enter)).unwrap();
        assert!(file.exists());
        assert!(app.ctrl_menu.is_none());
        assert_eq!(app.message, "Effacement annulé.");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn permanent_delete_removes_selected_file_only_after_confirmation() {
        let root = temporary_directory();
        fs::create_dir_all(&root).unwrap();
        let file = root.join("delete.txt");
        fs::write(&file, "delete").unwrap();
        let entry = Entry {
            name: "delete.txt".to_owned(),
            display_name: "delete.txt".to_owned(),
            path: file.clone(),
            is_dir: false,
        };
        let mut app = App {
            current_dir: root.clone(),
            parent_entries: Vec::new(),
            entries: vec![entry.clone()],
            visible_entries: vec![entry],
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: String::new(),
            search_input: None,
            recursive_results: false,
            ctrl_menu: Some(CtrlMenu {
                selected: Some(4),
                held: false,
                delete_confirmation: true,
                delete_choice: DeleteChoice::No,
            }),
            search_origin: None,
            recursive_search: None,
            state_file: root.join("config").join("last-directory"),
        };

        app.handle_ctrl_menu_key(key(KeyCode::Right)).unwrap();
        assert_eq!(
            app.ctrl_menu.as_ref().unwrap().delete_choice,
            DeleteChoice::Permanent
        );
        app.handle_ctrl_menu_key(key(KeyCode::Enter)).unwrap();
        assert!(!file.exists());
        assert!(app.message.contains("effacé définitivement"));
        fs::remove_dir_all(root).unwrap();
    }
}
