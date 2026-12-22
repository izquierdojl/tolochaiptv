//! Semantic input actions (contracts/input-actions.md; constitution V).
//!
//! Every key, D-pad button, click or touch is first turned into an [`Action`]; views and
//! controllers only handle actions. Mouse and touch map to actions in the `.slint` views.

/// Direction for spatial focus and for moving items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
    /// Tab order.
    Next,
    /// Reverse tab order.
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    MoveFocus(Direction),
    Activate,
    Back,
    ContextMenu,
    OpenSearch,
    OpenPlaylistSwitcher,
    ToggleFavorite,
    ChannelPrev,
    ChannelNext,
    DigitInput(u8),
    ShowOverlay,
    MoveItem(Direction),
    ToggleFullscreen,
    Settings,
    /// Back and forward within the playback buffer.
    SeekBack,
    SeekForward,
    TogglePause,
    ToggleMute,
    ToggleInfo,
    ToggleSideList,
    OpenAudioMenu,
    OpenSubtitleMenu,
}

/// What the focused part of the interface is doing; the same key means different things.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InputContext {
    /// Lists and buttons outside the player.
    Browse,
    /// Full-screen video with nothing focused over it.
    Playback,
    /// The focused player panel, the keypad and the error panel.
    Panel,
    /// The channel list over the video.
    SideList,
    /// The audio or subtitle menu over the video.
    TrackMenu,
    /// A text field has the focus: printable keys are typed, not actions.
    TextInput,
    /// Reordering favorites ("Mover" mode).
    Moving,
}

/// A key, independent of the toolkit. Letters are lower case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Char(char),
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Escape,
    Backspace,
    Tab,
    Backtab,
    Menu,
    /// Android "Back" button.
    Back,
    PageUp,
    PageDown,
    F10,
    F11,
    /// The pause key of a keyboard or the play/pause key of a remote control.
    Pause,
    /// Remote control keys that Slint does not deliver; injected from the Android event
    /// listener (research.md R-01).
    ChannelUp,
    ChannelDown,
    Search,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyPress {
    pub key: Key,
    pub shift: bool,
    pub ctrl: bool,
}

impl KeyPress {
    pub const fn plain(key: Key) -> Self {
        Self {
            key,
            shift: false,
            ctrl: false,
        }
    }
}

impl Key {
    /// Converts the `text` of a Slint `KeyEvent`.
    pub fn from_slint(text: &str) -> Option<Self> {
        use slint::platform::Key as S;
        let mut chars = text.chars();
        let c = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        let is = |k: S| c == char::from(k);
        Some(if is(S::UpArrow) {
            Self::Up
        } else if is(S::DownArrow) {
            Self::Down
        } else if is(S::LeftArrow) {
            Self::Left
        } else if is(S::RightArrow) {
            Self::Right
        } else if is(S::Return) {
            Self::Enter
        } else if is(S::Space) {
            Self::Space
        } else if is(S::Escape) {
            Self::Escape
        } else if is(S::Backspace) {
            Self::Backspace
        } else if is(S::Tab) {
            Self::Tab
        } else if is(S::Backtab) {
            Self::Backtab
        } else if is(S::Menu) {
            Self::Menu
        } else if is(S::Back) {
            Self::Back
        } else if is(S::PageUp) {
            Self::PageUp
        } else if is(S::PageDown) {
            Self::PageDown
        } else if is(S::F10) {
            Self::F10
        } else if is(S::F11) {
            Self::F11
        } else if is(S::Pause) {
            Self::Pause
        } else if ('\u{F700}'..='\u{F8FF}').contains(&c) || c.is_control() {
            return None; // other special keys
        } else {
            Self::Char(c.to_lowercase().next().unwrap_or(c))
        })
    }
}

/// Maps a key press to an action in the given context, or `None` if it does nothing there.
pub fn map_key(press: KeyPress, ctx: InputContext) -> Option<Action> {
    use Action as A;
    use Direction as D;
    use Key as K;

    // Keys with the same meaning everywhere.
    match press.key {
        K::Escape | K::Back => return Some(A::Back),
        K::F11 => return Some(A::ToggleFullscreen),
        _ => {}
    }

    match ctx {
        InputContext::TextInput => match press.key {
            K::Up => Some(A::MoveFocus(D::Up)),
            K::Down => Some(A::MoveFocus(D::Down)),
            K::Tab => Some(A::MoveFocus(tab(press))),
            K::Backtab => Some(A::MoveFocus(D::Previous)),
            K::Enter => Some(A::Activate),
            _ => None, // typed into the field (Backspace included)
        },
        InputContext::Moving => match press.key {
            K::Up => Some(A::MoveItem(D::Up)),
            K::Down => Some(A::MoveItem(D::Down)),
            K::Left => Some(A::MoveItem(D::Left)),
            K::Right => Some(A::MoveItem(D::Right)),
            K::Enter | K::Space => Some(A::Activate),
            K::Backspace => Some(A::Back),
            K::Char('f') if !press.ctrl => Some(A::ToggleFullscreen),
            _ => None,
        },
        InputContext::Playback => match press.key {
            K::Up | K::PageUp | K::ChannelUp => Some(A::ChannelPrev),
            K::Down | K::PageDown | K::ChannelDown => Some(A::ChannelNext),
            K::Enter => Some(A::ShowOverlay),
            K::Left => Some(A::SeekBack),
            K::Right => Some(A::SeekForward),
            K::Space => Some(A::TogglePause),
            K::Backspace => Some(A::Back),
            _ => player_shortcuts(press),
        },
        InputContext::Panel | InputContext::SideList | InputContext::TrackMenu => match press.key {
            K::Up => Some(A::MoveFocus(D::Up)),
            K::Down => Some(A::MoveFocus(D::Down)),
            K::Left if ctx != InputContext::TrackMenu => Some(A::MoveFocus(D::Left)),
            K::Right if ctx != InputContext::TrackMenu => Some(A::MoveFocus(D::Right)),
            K::Tab => Some(A::MoveFocus(tab(press))),
            K::Backtab => Some(A::MoveFocus(D::Previous)),
            K::Enter | K::Space => Some(A::Activate),
            K::Backspace => Some(A::Back),
            K::PageUp | K::ChannelUp => Some(A::ChannelPrev),
            K::PageDown | K::ChannelDown => Some(A::ChannelNext),
            // Nothing to mark or to type in the track menu.
            K::Char(c) if ctx == InputContext::TrackMenu && (c == 'b' || c.is_ascii_digit()) => {
                None
            }
            _ => player_shortcuts(press),
        },
        InputContext::Browse => match press.key {
            K::Up => Some(A::MoveFocus(D::Up)),
            K::Down => Some(A::MoveFocus(D::Down)),
            K::Left => Some(A::MoveFocus(D::Left)),
            K::Right => Some(A::MoveFocus(D::Right)),
            K::Tab => Some(A::MoveFocus(tab(press))),
            K::Backtab => Some(A::MoveFocus(D::Previous)),
            K::Enter | K::Space => Some(A::Activate),
            K::Backspace => Some(A::Back),
            K::ChannelUp => Some(A::ChannelPrev),
            K::ChannelDown => Some(A::ChannelNext),
            K::Char('s') if !press.ctrl => Some(A::Settings),
            _ => common_shortcuts(press),
        },
    }
}

fn tab(press: KeyPress) -> Direction {
    if press.shift {
        Direction::Previous
    } else {
        Direction::Next
    }
}

/// Shortcuts of the player on top of the common ones; `s` means subtitles here, not Settings.
fn player_shortcuts(press: KeyPress) -> Option<Action> {
    use Action as A;
    match press.key {
        Key::Pause => Some(A::TogglePause),
        Key::Char('m') if !press.ctrl => Some(A::ToggleMute),
        Key::Char('i') if !press.ctrl => Some(A::ToggleInfo),
        Key::Char('c') if !press.ctrl => Some(A::ToggleSideList),
        Key::Char('a') if !press.ctrl => Some(A::OpenAudioMenu),
        Key::Char('s') if !press.ctrl => Some(A::OpenSubtitleMenu),
        _ => common_shortcuts(press),
    }
}

/// Shortcuts shared by browsing and playback.
fn common_shortcuts(press: KeyPress) -> Option<Action> {
    use Action as A;
    match press.key {
        Key::Menu => Some(A::ContextMenu),
        Key::F10 if press.shift => Some(A::ContextMenu),
        Key::Search | Key::Char('/') => Some(A::OpenSearch),
        Key::Char('f') if press.ctrl => Some(A::OpenSearch),
        Key::Char(_) if press.ctrl => None,
        Key::Char('l') => Some(A::OpenPlaylistSwitcher),
        Key::Char('f') => Some(A::ToggleFullscreen),
        Key::Char('b') => Some(A::ToggleFavorite),
        Key::Char(c) => c
            .to_digit(10)
            .and_then(|d| u8::try_from(d).ok())
            .map(A::DigitInput),
        _ => None,
    }
}
