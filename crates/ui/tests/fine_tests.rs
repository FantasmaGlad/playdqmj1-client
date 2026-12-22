use playdqmj1_engine::{FrameLimit, Key, KeyPress, SettingChange, SettingKind, Settings};
use playdqmj1_ui::{EscMenu, MenuAction, MenuRow};

#[test]
fn shift_and_an_arrow_set_any_format_without_leaving_the_row() {
    let settings = Settings::default();
    let mut menu = EscMenu::default();
    let press = |key, shift| KeyPress {
        shift,
        ..KeyPress::from(key)
    };
    assert_eq!(menu.handle(press(Key::Down, true), settings), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Format));
    let mut shaped = settings;
    for (key, expected) in [
        (Key::Right, "5:3"),
        (Key::Up, "5:4"),
        (Key::Left, "4:4"),
        (Key::Down, "4:3"),
    ] {
        let action = menu.handle(press(key, true), shaped);
        let Some(MenuAction::Setting(change)) = action else {
            unreachable!("{key:?} {action:?}");
        };
        shaped.apply(change);
        assert_eq!(shaped.format.id().to_string(), expected);
        assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Format));
    }
    assert_eq!(menu.handle(press(Key::Down, false), shaped), None);
    assert_eq!(menu.selected(), MenuRow::Setting(SettingKind::Quality));
    for _ in 0..3 {
        assert_eq!(menu.handle(Key::Down, shaped), None);
    }
    let sixty = FrameLimit::from_id("60").map(SettingChange::Limit);
    let limited = sixty.map_or(shaped, |change| shaped.with(change));
    for (key, expected) in [
        (Key::Right, "61"),
        (Key::Left, "59"),
        (Key::Up, "70"),
        (Key::Down, "50"),
    ] {
        let expected = FrameLimit::from_id(expected).map(SettingChange::Limit);
        let action = menu.handle(press(key, true), limited);
        assert_eq!(action, expected.map(MenuAction::Setting), "{key:?}");
    }
}
