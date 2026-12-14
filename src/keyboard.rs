use crossterm::event::{KeyCode, KeyEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    MoveUp,
    MoveDown,
    MoveLeft,
    Open,
    GoToParent,
    Filter,
    FuzzyFilter,
    SearchRecursive,
    FuzzySearchRecursive,
    None,
}

pub fn action_for(key: KeyEvent) -> Action {
    match key.code {
        KeyCode::Esc | KeyCode::Char('q') => Action::Quit,
        KeyCode::Up | KeyCode::Char('k') => Action::MoveUp,
        KeyCode::Down | KeyCode::Char('j') => Action::MoveDown,
        KeyCode::Left | KeyCode::Char('h') => Action::MoveLeft,
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => Action::Open,
        KeyCode::Backspace => Action::GoToParent,
        KeyCode::Char('f') => Action::Filter,
        KeyCode::Char('F') => Action::FuzzyFilter,
        KeyCode::Char('s') => Action::SearchRecursive,
        KeyCode::Char('S') => Action::FuzzySearchRecursive,
        _ => Action::None,
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};

    use super::{Action, action_for};

    fn key(code: crossterm::event::KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn maps_navigation_and_quit_keys_to_actions() {
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('q'))),
            Action::Quit
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Up)),
            Action::MoveUp
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('j'))),
            Action::MoveDown
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Enter)),
            Action::Open
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Backspace)),
            Action::GoToParent
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('f'))),
            Action::Filter
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('F'))),
            Action::FuzzyFilter
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('s'))),
            Action::SearchRecursive
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Char('S'))),
            Action::FuzzySearchRecursive
        );
    }
}
