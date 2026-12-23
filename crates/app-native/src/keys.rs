use playdqmj1_engine::{Key, KeyPress};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};

pub fn press_of(key: Key, repeat: bool, modifiers: ModifiersState) -> KeyPress {
    KeyPress {
        key,
        repeat,
        command: modifiers.control_key() || modifiers.super_key(),
        shift: modifiers.shift_key(),
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_carries_the_modifiers_held() {
        for (held, command, shift) in [
            (ModifiersState::empty(), false, false),
            (ModifiersState::SHIFT, false, true),
            (ModifiersState::CONTROL, true, false),
            (ModifiersState::SUPER | ModifiersState::SHIFT, true, true),
            (ModifiersState::ALT, false, false),
        ] {
            let expected = KeyPress {
                key: Key::Up,
                repeat: shift,
                command,
                shift,
            };
            assert_eq!(press_of(Key::Up, shift, held), expected, "{held:?}");
        }
    }

    #[test]
    fn every_letter_and_arrow_keeps_its_own_name() {
        use KeyCode::{
            KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN,
            KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        };
        let letters = [
            KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN,
            KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        ];
        for (code, letter) in letters.into_iter().zip(b'A'..=b'Z') {
            let key = map_key(PhysicalKey::Code(code));
            assert_eq!(key, Some(Key::Letter(letter)), "{code:?}");
        }
        for (code, key) in [
            (KeyCode::Escape, Some(Key::Escape)),
            (KeyCode::F3, Some(Key::F3)),
            (KeyCode::ArrowUp, Some(Key::Up)),
            (KeyCode::ArrowDown, Some(Key::Down)),
            (KeyCode::ArrowLeft, Some(Key::Left)),
            (KeyCode::ArrowRight, Some(Key::Right)),
            (KeyCode::Enter, Some(Key::Enter)),
            (KeyCode::NumpadEnter, Some(Key::Enter)),
            (KeyCode::F1, None),
        ] {
            assert_eq!(map_key(PhysicalKey::Code(code)), key, "{code:?}");
        }
    }
}
