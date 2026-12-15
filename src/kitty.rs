use std::{
    fs, io,
    path::Path,
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use termina::{
    Event, Parser,
    event::{
        KeyCode as TerminalKeyCode, KeyEvent as TerminalKeyEvent, MouseEvent as TerminalMouseEvent,
    },
};

const OSC_PREFIX: &[u8] = b"\x1b]72;";
const OSC_TERMINATOR: &[u8] = b"\x1b\\";
const INPUT_BUFFER_SIZE: usize = 4096;
const MAX_OSC_SIZE: usize = 64 * 1024;
const DATA_CHUNK_SIZE: usize = 3072;

pub struct Input {
    receiver: Receiver<io::Result<Vec<u8>>>,
    parser: Parser,
    dnd_scanner: DndScanner,
}

pub enum InputEvent {
    Key(TerminalKeyEvent),
    Mouse(TerminalMouseEvent),
    Dnd(DndEvent),
}

#[derive(Debug, PartialEq, Eq)]
pub enum DndEvent {
    Supported(Option<String>),
    Offer { x: u16, y: u16, id: Option<String> },
}

impl Input {
    pub fn new() -> io::Result<Self> {
        let mut tty = fs::File::open("/dev/tty")?;
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let mut buffer = [0; INPUT_BUFFER_SIZE];
            loop {
                match io::Read::read(&mut tty, &mut buffer) {
                    Ok(0) => {
                        let _ = sender.send(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "la lecture du terminal s'est interrompue",
                        )));
                        break;
                    }
                    Ok(length) => {
                        if sender.send(Ok(buffer[..length].to_vec())).is_err() {
                            break;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => {
                        let _ = sender.send(Err(error));
                        break;
                    }
                }
            }
        });

        Ok(Self {
            receiver,
            parser: Parser::default(),
            dnd_scanner: DndScanner::default(),
        })
    }

    pub fn read_events(&mut self, timeout: Duration) -> io::Result<Vec<InputEvent>> {
        let mut events = Vec::new();
        match self.receiver.recv_timeout(timeout) {
            Ok(Ok(bytes)) => {
                for byte in &bytes {
                    self.parser.parse(std::slice::from_ref(byte), true);
                    events.extend(
                        self.dnd_scanner
                            .push(std::slice::from_ref(byte))
                            .into_iter()
                            .map(InputEvent::Dnd),
                    );
                    self.append_terminal_events(&mut events);
                }
            }
            Ok(Err(error)) => return Err(error),
            Err(RecvTimeoutError::Timeout) => self.parser.parse(&[], false),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "la lecture du terminal s'est interrompue",
                ));
            }
        }
        self.append_terminal_events(&mut events);
        Ok(events)
    }

    fn append_terminal_events(&mut self, events: &mut Vec<InputEvent>) {
        while let Some(event) = self.parser.pop() {
            match event {
                Event::Key(key) => events.push(InputEvent::Key(key)),
                Event::Mouse(mouse) => events.push(InputEvent::Mouse(mouse)),
                _ => {}
            }
        }
    }
}

#[derive(Default)]
struct DndScanner {
    matched_prefix: usize,
    active_sequence: Option<Vec<u8>>,
}

impl DndScanner {
    fn push(&mut self, bytes: &[u8]) -> Vec<DndEvent> {
        let mut events = Vec::new();
        for byte in bytes {
            if let Some(sequence) = &mut self.active_sequence {
                sequence.push(*byte);
                if sequence.ends_with(OSC_TERMINATOR) || sequence.ends_with(b"\x07") {
                    let sequence = self.active_sequence.take().unwrap_or_default();
                    if let Some(event) = parse_dnd_sequence(&sequence) {
                        events.push(event);
                    }
                } else if sequence.len() > MAX_OSC_SIZE {
                    self.active_sequence = None;
                }
                continue;
            }

            if *byte == OSC_PREFIX[self.matched_prefix] {
                self.matched_prefix += 1;
                if self.matched_prefix == OSC_PREFIX.len() {
                    self.active_sequence = Some(OSC_PREFIX.to_vec());
                    self.matched_prefix = 0;
                }
            } else {
                self.matched_prefix = usize::from(*byte == OSC_PREFIX[0]);
            }
        }
        events
    }
}

fn parse_dnd_sequence(sequence: &[u8]) -> Option<DndEvent> {
    let payload = sequence
        .strip_prefix(OSC_PREFIX)?
        .strip_suffix(OSC_TERMINATOR)
        .or_else(|| sequence.strip_prefix(OSC_PREFIX)?.strip_suffix(b"\x07"))?;
    let metadata = std::str::from_utf8(payload.split(|byte| *byte == b';').next()?).ok()?;
    let mut fields = metadata.split(':');
    let event_type = fields.next()?.strip_prefix("t=")?;
    let mut x = None;
    let mut y = None;
    let mut id = None;
    for field in fields {
        let (key, value) = field.split_once('=')?;
        match key {
            "x" => x = value.parse().ok(),
            "y" => y = value.parse().ok(),
            "i" => id = safe_id(value),
            _ => {}
        }
    }
    match event_type {
        "q" => Some(DndEvent::Supported(id)),
        "o" => Some(DndEvent::Offer { x: x?, y: y?, id }),
        _ => None,
    }
}

fn safe_id(value: &str) -> Option<String> {
    (!value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')))
    .then(|| value.to_owned())
}

pub fn query_support() -> io::Result<()> {
    write_sequence("\x1b]72;t=q:i=1\x1b\\")
}

pub fn enable_drag(id: Option<&str>) -> io::Result<()> {
    write_sequence(&format!("\x1b]72;t=o:x=1{}\x1b\\", id_field(id)))
}

pub fn disable_drag(id: Option<&str>) -> io::Result<()> {
    write_sequence(&format!("\x1b]72;t=o:x=2{}\x1b\\", id_field(id)))
}

pub fn enable_mouse_capture() -> io::Result<()> {
    crossterm::execute!(io::stdout(), crossterm::event::EnableMouseCapture)
}

pub fn disable_mouse_capture() -> io::Result<()> {
    crossterm::execute!(io::stdout(), crossterm::event::DisableMouseCapture)
}

pub fn start_drag(path: &Path, id: Option<&str>) -> io::Result<()> {
    for sequence in drag_sequences(path, id)? {
        write_sequence(&sequence)?;
    }
    Ok(())
}

fn drag_sequences(path: &Path, id: Option<&str>) -> io::Result<Vec<String>> {
    let uri = file_uri(path)?;
    let id = id_field(id);
    let mut sequences = vec![format!("\x1b]72;t=o:o=1{id};text/uri-list\x1b\\")];
    sequences.extend(
        uri.as_bytes()
            .chunks(DATA_CHUNK_SIZE)
            .map(|chunk| format!("\x1b]72;t=p:x=0:m=1{id};{}\x1b\\", STANDARD.encode(chunk))),
    );
    sequences.push(format!("\x1b]72;t=p:x=0:m=0{id};\x1b\\"));
    sequences.push(format!("\x1b]72;t=P:x=-1{id}\x1b\\"));
    Ok(sequences)
}

fn id_field(id: Option<&str>) -> String {
    id.map(|id| format!(":i={id}")).unwrap_or_default()
}

fn write_sequence(sequence: &str) -> io::Result<()> {
    use io::Write;
    let mut stdout = io::stdout().lock();
    stdout.write_all(sequence.as_bytes())?;
    stdout.flush()
}

fn file_uri(path: &Path) -> io::Result<String> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let link_metadata = fs::symlink_metadata(&path)?;
    if !link_metadata.file_type().is_symlink()
        && !link_metadata.is_file()
        && !link_metadata.is_dir()
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "seuls les fichiers, dossiers et liens symboliques peuvent être glissés",
        ));
    }
    let metadata = fs::metadata(&path).ok();
    let raw_path = path_bytes(&path);
    let mut uri = String::from("file://");
    for byte in raw_path {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            uri.push(char::from(*byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    if metadata.is_some_and(|metadata| metadata.is_dir()) && !uri.ends_with('/') {
        uri.push('/');
    }
    uri.push_str("\r\n");
    Ok(uri)
}

#[cfg(unix)]
fn path_bytes(path: &Path) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str().as_bytes()
}

#[cfg(not(unix))]
fn path_bytes(path: &Path) -> &[u8] {
    path.to_str().unwrap_or_default().as_bytes()
}

pub fn crossterm_key(key: TerminalKeyEvent) -> Option<crossterm::event::KeyEvent> {
    use crossterm::event::{
        KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, ModifierKeyCode,
    };
    use termina::event::{KeyEventKind as TerminalKeyEventKind, Modifiers};

    let code = match key.code {
        TerminalKeyCode::Char(character) => KeyCode::Char(character),
        TerminalKeyCode::Enter => KeyCode::Enter,
        TerminalKeyCode::Backspace => KeyCode::Backspace,
        TerminalKeyCode::Tab => KeyCode::Tab,
        TerminalKeyCode::Escape => KeyCode::Esc,
        TerminalKeyCode::Left => KeyCode::Left,
        TerminalKeyCode::Right => KeyCode::Right,
        TerminalKeyCode::Up => KeyCode::Up,
        TerminalKeyCode::Down => KeyCode::Down,
        TerminalKeyCode::Home => KeyCode::Home,
        TerminalKeyCode::End => KeyCode::End,
        TerminalKeyCode::BackTab => KeyCode::BackTab,
        TerminalKeyCode::PageUp => KeyCode::PageUp,
        TerminalKeyCode::PageDown => KeyCode::PageDown,
        TerminalKeyCode::Insert => KeyCode::Insert,
        TerminalKeyCode::Delete => KeyCode::Delete,
        TerminalKeyCode::Function(number) => KeyCode::F(number),
        TerminalKeyCode::Modifier(modifier) => KeyCode::Modifier(match modifier {
            termina::event::ModifierKeyCode::LeftShift => ModifierKeyCode::LeftShift,
            termina::event::ModifierKeyCode::LeftControl => ModifierKeyCode::LeftControl,
            termina::event::ModifierKeyCode::LeftAlt => ModifierKeyCode::LeftAlt,
            termina::event::ModifierKeyCode::LeftSuper => ModifierKeyCode::LeftSuper,
            termina::event::ModifierKeyCode::LeftHyper => ModifierKeyCode::LeftHyper,
            termina::event::ModifierKeyCode::LeftMeta => ModifierKeyCode::LeftMeta,
            termina::event::ModifierKeyCode::RightShift => ModifierKeyCode::RightShift,
            termina::event::ModifierKeyCode::RightControl => ModifierKeyCode::RightControl,
            termina::event::ModifierKeyCode::RightAlt => ModifierKeyCode::RightAlt,
            termina::event::ModifierKeyCode::RightSuper => ModifierKeyCode::RightSuper,
            termina::event::ModifierKeyCode::RightHyper => ModifierKeyCode::RightHyper,
            termina::event::ModifierKeyCode::RightMeta => ModifierKeyCode::RightMeta,
            termina::event::ModifierKeyCode::IsoLevel3Shift => ModifierKeyCode::IsoLevel3Shift,
            termina::event::ModifierKeyCode::IsoLevel5Shift => ModifierKeyCode::IsoLevel5Shift,
        }),
        _ => return None,
    };
    let mut modifiers = KeyModifiers::NONE;
    for (terminal_flag, crossterm_flag) in [
        (Modifiers::SHIFT, KeyModifiers::SHIFT),
        (Modifiers::CONTROL, KeyModifiers::CONTROL),
        (Modifiers::ALT, KeyModifiers::ALT),
        (Modifiers::SUPER, KeyModifiers::SUPER),
        (Modifiers::HYPER, KeyModifiers::HYPER),
        (Modifiers::META, KeyModifiers::META),
    ] {
        if key.modifiers.contains(terminal_flag) {
            modifiers.insert(crossterm_flag);
        }
    }
    let kind = match key.kind {
        TerminalKeyEventKind::Press => KeyEventKind::Press,
        TerminalKeyEventKind::Repeat => KeyEventKind::Repeat,
        TerminalKeyEventKind::Release => KeyEventKind::Release,
    };
    Some(KeyEvent {
        code,
        modifiers,
        kind,
        state: KeyEventState::NONE,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::TerminalKeyCode;
    use super::{DndEvent, DndScanner, drag_sequences, file_uri, parse_dnd_sequence};

    #[test]
    fn finds_split_kitty_osc_offers() {
        let mut scanner = DndScanner::default();
        assert!(scanner.push(b"\x1b]72;t=o:x=12").is_empty());
        assert_eq!(
            scanner.push(b":y=4:i=1\x1b\\"),
            vec![DndEvent::Offer {
                x: 12,
                y: 4,
                id: Some("1".to_owned())
            }]
        );
    }

    #[test]
    fn parses_support_response_and_rejects_unsafe_ids() {
        assert_eq!(
            parse_dnd_sequence(b"\x1b]72;t=q:i=kitty-1;T=1\x1b\\"),
            Some(DndEvent::Supported(Some("kitty-1".to_owned())))
        );
        assert_eq!(
            parse_dnd_sequence(b"\x1b]72;t=o:x=1:y=2:i=1\x1b\\\x1b"),
            None
        );
    }

    #[test]
    fn encodes_paths_as_file_uris_and_terminates_directories() {
        let directory = std::env::temp_dir().join(format!("chaos fm {}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let uri = file_uri(&directory).unwrap();
        assert!(uri.starts_with("file:///"));
        assert!(uri.contains("%20"));
        assert!(uri.ends_with("/\r\n"));
        fs::remove_dir(&directory).unwrap();
    }

    #[test]
    fn builds_a_copy_only_uri_list_drag_and_terminates_the_payload() {
        let path = std::env::temp_dir().join(format!("chaos file {}", std::process::id()));
        fs::write(&path, b"").unwrap();
        let sequences = drag_sequences(&path, Some("1")).unwrap();
        assert_eq!(
            sequences.first().unwrap(),
            "\x1b]72;t=o:o=1:i=1;text/uri-list\x1b\\"
        );
        assert_eq!(sequences.last().unwrap(), "\x1b]72;t=P:x=-1:i=1\x1b\\");
        assert!(sequences[1].starts_with("\x1b]72;t=p:x=0:m=1:i=1;"));
        assert_eq!(sequences[2], "\x1b]72;t=p:x=0:m=0:i=1;\x1b\\");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_unknown_or_malformed_dnd_sequences() {
        assert_eq!(parse_dnd_sequence(b"\x1b]72;t=z:x=1\x1b\\"), None);
        assert_eq!(parse_dnd_sequence(b"\x1b]72;t=o:x=nope:y=2\x1b\\"), None);
        assert_eq!(
            parse_dnd_sequence(b"\x1b]72;t=o:x=1:y=2:i=bad!\x1b\\"),
            Some(DndEvent::Offer {
                x: 1,
                y: 2,
                id: None
            })
        );
    }

    #[test]
    fn converts_kitty_keyboard_events_for_existing_shortcuts() {
        let mut parser = termina::Parser::default();
        parser.parse(b"\x1b[113;5u", false);
        let Some(termina::Event::Key(key)) = parser.pop() else {
            panic!("expected a Kitty keyboard event");
        };
        let key = super::crossterm_key(key).expect("character keys are supported");
        assert_eq!(
            crate::keyboard::action_for(key),
            crate::keyboard::Action::Quit
        );
    }

    #[test]
    fn parses_sgr_mouse_events_with_zero_based_coordinates() {
        let mut parser = termina::Parser::default();
        parser.parse(b"\x1b[<0;27;5M", false);
        let Some(termina::Event::Mouse(mouse)) = parser.pop() else {
            panic!("expected an SGR mouse event");
        };
        assert_eq!(mouse.column, 26);
        assert_eq!(mouse.row, 4);
        assert_eq!(
            mouse.kind,
            termina::event::MouseEventKind::Down(termina::event::MouseButton::Left)
        );
    }

    #[test]
    fn reports_control_key_press_and_release_events() {
        let mut parser = termina::Parser::default();
        parser.parse(b"\x1b[57442;1:1u\x1b[57442;1:3u", false);
        let Some(termina::Event::Key(press)) = parser.pop() else {
            panic!("expected a Control key press");
        };
        let Some(termina::Event::Key(release)) = parser.pop() else {
            panic!("expected a Control key release");
        };
        assert_eq!(
            press.code,
            TerminalKeyCode::Modifier(termina::event::ModifierKeyCode::LeftControl)
        );
        assert_eq!(press.kind, termina::event::KeyEventKind::Press);
        assert_eq!(release.kind, termina::event::KeyEventKind::Release);
    }
}
