use std::{fs, io, path::PathBuf};

use crossterm::event::{self, Event, KeyEventKind};
use ratatui::DefaultTerminal;

use crate::{file_type, keyboard, ui};

pub fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new()?;

    loop {
        terminal.draw(|frame| ui::render(frame, &app))?;

        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press {
                let action = keyboard::action_for(key);
                if action == keyboard::Action::Quit {
                    break;
                }
                app.handle(action)?;
            }
        }
    }

    Ok(())
}

pub struct App {
    pub current_dir: PathBuf,
    pub entries: Vec<Entry>,
    pub selected: usize,
    pub message: String,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

impl App {
    fn new() -> io::Result<Self> {
        let current_dir = std::env::current_dir()?;
        let mut app = Self {
            current_dir,
            entries: Vec::new(),
            selected: 0,
            message: String::from("Sélectionnez un fichier ou un dossier."),
        };
        app.load_entries()?;
        Ok(app)
    }

    fn handle(&mut self, action: keyboard::Action) -> io::Result<()> {
        match action {
            keyboard::Action::MoveUp => {
                self.selected = self.selected.saturating_sub(1);
            }
            keyboard::Action::MoveDown => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(self.entries.len().saturating_sub(1));
            }
            keyboard::Action::Open => self.open_selected()?,
            keyboard::Action::MoveLeft | keyboard::Action::GoToParent => self.go_to_parent()?,
            keyboard::Action::Quit | keyboard::Action::None => {}
        }

        Ok(())
    }

    fn load_entries(&mut self) -> io::Result<()> {
        let mut entries = fs::read_dir(&self.current_dir)?
            .map(|entry| {
                let entry = entry?;
                let metadata = entry.metadata()?;
                Ok(Entry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    path: entry.path(),
                    is_dir: metadata.is_dir(),
                })
            })
            .collect::<io::Result<Vec<_>>>()?;

        entries.sort_by(|left, right| {
            right
                .is_dir
                .cmp(&left.is_dir)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });

        self.entries = entries;
        self.selected = 0;
        self.message = format!("{} élément(s)", self.entries.len());
        Ok(())
    }

    fn open_selected(&mut self) -> io::Result<()> {
        let Some(entry) = self.entries.get(self.selected) else {
            return Ok(());
        };

        if entry.is_dir {
            self.current_dir = entry.path.clone();
            self.load_entries()?;
        } else {
            self.message = match file_type::detect_file(&entry.path) {
                Ok(kind) => format!("{} : {}", entry.name, kind.description()),
                Err(error) => format!("Impossible de lire l'en-tête de {} : {error}", entry.name),
            };
        }

        Ok(())
    }

    fn go_to_parent(&mut self) -> io::Result<()> {
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.load_entries()?;
        }
        Ok(())
    }
}
