use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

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
                    app.save_current_dir()?;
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
    pub parent_entries: Vec<Entry>,
    pub entries: Vec<Entry>,
    pub selected: usize,
    pub right_pane: RightPane,
    pub message: String,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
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
            selected: 0,
            right_pane: RightPane::Preview(String::new()),
            message: restore_message,
        };
        app.load_entries()?;
        app.refresh_right_pane();
        Ok(app)
    }

    fn handle(&mut self, action: keyboard::Action) -> io::Result<()> {
        match action {
            keyboard::Action::MoveUp => {
                self.selected = self.selected.saturating_sub(1);
                self.refresh_right_pane();
            }
            keyboard::Action::MoveDown => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(self.entries.len().saturating_sub(1));
                self.refresh_right_pane();
            }
            keyboard::Action::Open => self.open_selected()?,
            keyboard::Action::MoveLeft | keyboard::Action::GoToParent => self.go_to_parent()?,
            keyboard::Action::Quit | keyboard::Action::None => {}
        }

        Ok(())
    }

    fn load_entries(&mut self) -> io::Result<()> {
        self.entries = read_directory(&self.current_dir)?;
        self.parent_entries = match self.current_dir.parent() {
            Some(parent) => read_directory(parent)?,
            None => Vec::new(),
        };
        self.selected = 0;
        if self.message.is_empty() {
            self.message = format!("{} élément(s)", self.entries.len());
        } else {
            self.message = format!("{} — {} élément(s)", self.message, self.entries.len());
        }
        Ok(())
    }

    fn open_selected(&mut self) -> io::Result<()> {
        let Some(entry) = self.entries.get(self.selected) else {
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
                .entries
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
        let Some(entry) = self.entries.get(self.selected) else {
            self.right_pane = RightPane::Preview("Aucune sélection.".to_owned());
            return;
        };

        if entry.is_dir {
            self.right_pane = match read_directory(&entry.path) {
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

    fn save_current_dir(&self) -> io::Result<()> {
        save_last_directory(&state_file_path()?, &self.current_dir)
    }
}

fn read_directory(path: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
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

    Ok(entries)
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

    use super::{load_last_directory, save_last_directory};

    fn temporary_directory() -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("chaos-fm-test-{}-{unique}", std::process::id()))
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
}
