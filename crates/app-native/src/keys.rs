use playdqmj1_engine::Key;
use winit::keyboard::{KeyCode, PhysicalKey};

pub const fn map_key(key: PhysicalKey) -> Option<Key> {
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    Some(match code {
        KeyCode::Escape => Key::Escape,
        KeyCode::F3 => Key::F3,
        KeyCode::ArrowUp => Key::Up,
        KeyCode::ArrowDown => Key::Down,
        KeyCode::ArrowLeft => Key::Left,
        KeyCode::ArrowRight => Key::Right,
        KeyCode::Enter | KeyCode::NumpadEnter => Key::Enter,
        KeyCode::KeyA => Key::Letter(b'A'),
        KeyCode::KeyB => Key::Letter(b'B'),
        KeyCode::KeyC => Key::Letter(b'C'),
        KeyCode::KeyD => Key::Letter(b'D'),
        KeyCode::KeyE => Key::Letter(b'E'),
        KeyCode::KeyF => Key::Letter(b'F'),
        KeyCode::KeyG => Key::Letter(b'G'),
        KeyCode::KeyH => Key::Letter(b'H'),
        KeyCode::KeyI => Key::Letter(b'I'),
        KeyCode::KeyJ => Key::Letter(b'J'),
        KeyCode::KeyK => Key::Letter(b'K'),
        KeyCode::KeyL => Key::Letter(b'L'),
        KeyCode::KeyM => Key::Letter(b'M'),
        KeyCode::KeyN => Key::Letter(b'N'),
        KeyCode::KeyO => Key::Letter(b'O'),
        KeyCode::KeyP => Key::Letter(b'P'),
        KeyCode::KeyQ => Key::Letter(b'Q'),
        KeyCode::KeyR => Key::Letter(b'R'),
        KeyCode::KeyS => Key::Letter(b'S'),
        KeyCode::KeyT => Key::Letter(b'T'),
        KeyCode::KeyU => Key::Letter(b'U'),
        KeyCode::KeyV => Key::Letter(b'V'),
        KeyCode::KeyW => Key::Letter(b'W'),
        KeyCode::KeyX => Key::Letter(b'X'),
        KeyCode::KeyY => Key::Letter(b'Y'),
        KeyCode::KeyZ => Key::Letter(b'Z'),
        _ => return None,
    })
}
