use crossterm::event::{KeyCode, KeyEvent, ModifierKeyCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    MoveUp,
    MoveDown,
    PageUp,
    PageDown,
    First,
    Last,
    MoveLeft,
    Open,
    OpenCtrlMenu,
    GoToParent,
    Escape,
    Filter,
    FuzzyFilter,
    SearchRecursive,
    FuzzySearchRecursive,
    None,
}

pub fn action_for(key: KeyEvent) -> Action {
    if matches!(
        key.code,
        KeyCode::Modifier(ModifierKeyCode::LeftControl | ModifierKeyCode::RightControl)
    ) {
        return Action::OpenCtrlMenu;
    }
    if matches!(key.code, KeyCode::Char('q' | 'Q'))
        && key
            .modifiers
            .contains(crossterm::event::KeyModifiers::CONTROL)
    {
        return Action::Quit;
    }
    if key.code == KeyCode::Char(' ')
        && key
            .modifiers
            .contains(crossterm::event::KeyModifiers::CONTROL)
    {
        return Action::OpenCtrlMenu;
    }

    match key.code {
        KeyCode::Esc => Action::Escape,
        KeyCode::Up | KeyCode::Char('k') => Action::MoveUp,
        KeyCode::Down | KeyCode::Char('j') => Action::MoveDown,
        KeyCode::PageUp => Action::PageUp,
        KeyCode::PageDown => Action::PageDown,
        KeyCode::Home => Action::First,
        KeyCode::End => Action::Last,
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
            Action::None
        );
        assert_eq!(
            action_for(KeyEvent {
                code: crossterm::event::KeyCode::Char('q'),
                modifiers: KeyModifiers::CONTROL,
                kind: KeyEventKind::Press,
                state: KeyEventState::NONE,
            }),
            Action::Quit
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Esc)),
            Action::Escape
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Modifier(
                crossterm::event::ModifierKeyCode::LeftControl
            ))),
            Action::OpenCtrlMenu
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Modifier(
                crossterm::event::ModifierKeyCode::RightControl
            ))),
            Action::OpenCtrlMenu
        );
        assert_eq!(
            action_for(KeyEvent {
                code: crossterm::event::KeyCode::Char(' '),
                modifiers: KeyModifiers::CONTROL,
                kind: KeyEventKind::Press,
                state: KeyEventState::NONE,
            }),
            Action::OpenCtrlMenu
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
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::PageUp)),
            Action::PageUp
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::PageDown)),
            Action::PageDown
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::Home)),
            Action::First
        );
        assert_eq!(
            action_for(key(crossterm::event::KeyCode::End)),
            Action::Last
        );
    }
}
