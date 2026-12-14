use std::{
    io::{self, IsTerminal},
    process::Command,
};

use crossterm::{
    event::{KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags},
    execute,
};

mod app;
mod file_type;
mod keyboard;
mod search;
mod ui;

fn main() -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        launch_in_terminal()?;
        return Ok(());
    }

    let mut terminal = ratatui::init();
    if let Err(error) = execute!(
        io::stdout(),
        PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
        )
    ) {
        ratatui::restore();
        return Err(error);
    }
    let result = app::run(&mut terminal);
    let keyboard_result = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    ratatui::restore();
    result?;
    keyboard_result
}

fn launch_in_terminal() -> io::Result<()> {
    const TERMINALS: &[(&str, &[&str])] = &[
        ("kitty", &[]),
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xterm", &["-e"]),
        ("alacritty", &["-e"]),
        ("xfce4-terminal", &["--disable-server", "--execute"]),
    ];

    let executable = std::env::current_exe()?;
    let mut last_error = None;

    for (terminal, arguments) in TERMINALS {
        match Command::new(terminal)
            .args(*arguments)
            .arg(&executable)
            .spawn()
        {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => last_error = Some(error),
        }
    }

    Err(last_error.unwrap_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "Aucun émulateur de terminal trouvé. Installez-en un (par exemple xfce4-terminal, gnome-terminal ou xterm) pour lancer Chaos-FM.",
        )
    }))
}
