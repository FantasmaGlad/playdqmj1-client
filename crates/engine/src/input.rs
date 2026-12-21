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

impl Key {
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
