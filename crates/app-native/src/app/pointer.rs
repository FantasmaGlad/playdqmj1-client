use playdqmj1_ui::{Frontend, UiEvent};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};

fn move_to(frontend: &mut Frontend, position: PhysicalPosition<f64>) {
    let position = position.cast::<i32>();
    frontend.pointer_moved(Some((position.x, position.y)));
}

pub(super) fn point(frontend: &mut Frontend, event: &WindowEvent) -> Option<UiEvent> {
    match event {
        WindowEvent::CursorMoved { position, .. } => move_to(frontend, *position),
        WindowEvent::CursorLeft { .. } => frontend.pointer_moved(None),
        WindowEvent::MouseInput {
            state: ElementState::Pressed,
            button: MouseButton::Left,
            ..
        } => return frontend.pointer_down(),
        WindowEvent::Touch(touch) => match touch.phase {
            TouchPhase::Started => {
                move_to(frontend, touch.location);
                return frontend.pointer_down();
            }
            TouchPhase::Moved => move_to(frontend, touch.location),
            TouchPhase::Ended | TouchPhase::Cancelled => frontend.pointer_moved(None),
        },
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use playdqmj1_engine::{Key, PlatformReport, Session};
    use playdqmj1_ui::{FrameTiming, MenuLayout};
    use winit::event::{DeviceId, Touch};

    use super::*;

    const WINDOW: (u32, u32) = (1_280, 720);

    fn opened() -> Frontend {
        let mut frontend = Frontend::new(Session::new(0));
        frontend.key_down(Key::Escape);
        draw(&mut frontend);
        frontend
    }

    fn draw(frontend: &mut Frontend) {
        let timing = FrameTiming {
            dt_ms: 20.0,
            cpu_ms: 1.0,
            acquire_ms: None,
        };
        let report = || PlatformReport::new("native", "test");
        frontend.begin_frame(timing, WINDOW, report);
    }

    fn middle(row: usize, part: usize) -> PhysicalPosition<f64> {
        let zone = MenuLayout::for_surface(WINDOW).row_parts(row)[part];
        PhysicalPosition::new(
            f64::from(zone.x + zone.width / 2),
            f64::from(zone.y + zone.height / 2),
        )
    }

    fn press(button: MouseButton, state: ElementState) -> WindowEvent {
        WindowEvent::MouseInput {
            device_id: DeviceId::dummy(),
            state,
            button,
        }
    }

    #[test]
    fn the_left_button_acts_where_the_cursor_is_and_the_others_do_nothing() {
        let mut frontend = opened();
        let moved = WindowEvent::CursorMoved {
            device_id: DeviceId::dummy(),
            position: middle(2, 2),
        };
        assert_eq!(point(&mut frontend, &moved), None);
        for other in [
            press(MouseButton::Right, ElementState::Pressed),
            press(MouseButton::Left, ElementState::Released),
        ] {
            assert_eq!(point(&mut frontend, &other), None);
            assert_eq!(frontend.menu.index(), 0);
        }
        let click = press(MouseButton::Left, ElementState::Pressed);
        let event = point(&mut frontend, &click);
        assert!(matches!(event, Some(UiEvent::SettingChanged(_))));
        assert_eq!(frontend.menu.index(), 2);
        let left = WindowEvent::CursorLeft {
            device_id: DeviceId::dummy(),
        };
        point(&mut frontend, &left);
        assert_eq!(point(&mut frontend, &click), None);
    }

    #[test]
    fn a_click_or_a_finger_on_the_word_opens_the_menu() {
        let at = PhysicalPosition::new(1_250.0, 15.0);
        let device_id = DeviceId::dummy();
        let moved = WindowEvent::CursorMoved {
            device_id,
            position: at,
        };
        let touch = |phase| {
            WindowEvent::Touch(Touch {
                device_id,
                phase,
                location: at,
                force: None,
                id: 0,
            })
        };
        let click = press(MouseButton::Left, ElementState::Pressed);
        for (calls, press) in [
            ([moved.clone(), moved], click),
            (
                [touch(TouchPhase::Started), touch(TouchPhase::Ended)],
                touch(TouchPhase::Started),
            ),
        ] {
            let mut frontend = Frontend::in_page(Session::new(0));
            for call in calls {
                assert_eq!(point(&mut frontend, &call), None);
            }
            assert!(!frontend.menu.open);
            draw(&mut frontend);
            assert_eq!(point(&mut frontend, &press), None);
            assert!(frontend.menu.open);
        }
    }

    #[test]
    fn a_finger_acts_where_it_lands_once_and_leaves_nothing_lit() {
        let mut frontend = opened();
        let touch = |phase| {
            WindowEvent::Touch(Touch {
                device_id: DeviceId::dummy(),
                phase,
                location: middle(4, 1),
                force: None,
                id: 0,
            })
        };
        let event = point(&mut frontend, &touch(TouchPhase::Started));
        assert!(matches!(event, Some(UiEvent::SettingChanged(_))));
        assert_eq!(frontend.menu.index(), 4);
        for phase in [TouchPhase::Moved, TouchPhase::Ended] {
            assert_eq!(point(&mut frontend, &touch(phase)), None);
        }
        assert_eq!(frontend.menu.pointer, None);
    }
}
