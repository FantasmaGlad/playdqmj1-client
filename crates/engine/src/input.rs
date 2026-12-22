#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    F3,
    Up,
    Down,
    Left,
    Right,
    Enter,
    Letter(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub key: Key,
    pub repeat: bool,
    pub command: bool,
    pub shift: bool,
}

impl From<Key> for KeyPress {
    fn from(key: Key) -> Self {
        Self {
            key,
            repeat: false,
            command: false,
            shift: false,
        }
    }
}

impl Key {
    pub const fn repeats(self) -> bool {
        matches!(
            self,
            Self::Up | Self::Down | Self::Left | Self::Right | Self::Enter
        )
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "Escape" => Some(Self::Escape),
            "F3" => Some(Self::F3),
            "ArrowUp" => Some(Self::Up),
            "ArrowDown" => Some(Self::Down),
            "ArrowLeft" => Some(Self::Left),
            "ArrowRight" => Some(Self::Right),
            "Enter" | "NumpadEnter" => Some(Self::Enter),
            _ => code
                .strip_prefix("Key")
                .and_then(|rest| match rest.as_bytes() {
                    [letter] if letter.is_ascii_uppercase() => Some(Self::Letter(*letter)),
                    _ => None,
                }),
        }
    }
}
