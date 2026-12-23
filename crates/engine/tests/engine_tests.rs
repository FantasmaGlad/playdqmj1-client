use playdqmj1_audio::{AudioCommand, AudioQuality};
use playdqmj1_engine::clock::{DS_CPU_HZ, DS_FRAME_CYCLES};
use playdqmj1_engine::{
    DisplayMode, DsClock, MasterVolume, Orbit, PictureFormat, QualityPreset, ScreenLayout, Session,
    SettingChange, SettingKind, Settings, ValueId, ViewportRect, VsyncMode, Window, screen_layout,
};

#[test]
fn ds_clock_runs_exactly_the_hardware_frame_rate_at_every_display_rate() {
    let second = 1_000_000_000u64;
    let expected = 10 * DS_CPU_HZ / DS_FRAME_CYCLES;
    for hz in [60u64, 75, 120, 144, 165, 240] {
        let mut clock = DsClock::default();
        let mut frames = 0u64;
        let mut previous = 0u64;
        for refresh in 1..=10 * hz {
            let now = refresh * second / hz;
            let step = clock.advance(now - previous);
            previous = now;
            assert!(step.steps <= 1, "{hz} Hz refresh {refresh}");
            assert!(
                (0.0..1.0).contains(&step.alpha),
                "{hz} Hz refresh {refresh}"
            );
            frames += u64::from(step.steps);
        }
        assert_eq!(u128::from(frames), expected, "{hz} Hz");
        assert_eq!(clock.frames, frames, "{hz} Hz");
        assert_eq!(clock.dropped, 0, "{hz} Hz");
    }
}

#[test]
fn a_session_fed_with_float_milliseconds_keeps_the_hardware_frame_rate() {
    for hz in [60u32, 144, 240] {
        let mut session = Session::new(0);
        let seconds = 60;
        for _ in 0..seconds * hz {
            session.advance(1_000.0 / hz as f32, 0.0);
        }
        let expected = u128::from(seconds) * DS_CPU_HZ / DS_FRAME_CYCLES;
        let frames = u128::from(session.clock.frames);
        assert!(
            expected.abs_diff(frames) <= 1,
            "{hz} Hz {frames} {expected}"
        );
        assert_eq!(session.clock.dropped, 0, "{hz} Hz");
    }
}

#[test]
fn ds_clock_bounds_catch_up_and_counts_dropped_frames() {
    let mut clock = DsClock::new(4);
    let steps = clock.advance(1_000_000_000);
    assert_eq!(steps.steps, 4);
    assert_eq!(clock.dropped, 59 - 4);
    assert!((0.0..1.0).contains(&steps.alpha));
    assert_eq!(DsClock::new(0).advance(0).steps, 0);
}

#[test]
fn settings_accept_only_their_stable_ids() {
    for kind in SettingKind::ALL {
        for change in kind.changes() {
            assert_eq!(
                SettingChange::from_ids(kind.id(), &change.value_id().to_string()),
                Some(*change)
            );
        }
    }
    let aliases = [
        ("display_mode", "Adaptive"),
        ("display_mode", "classic"),
        ("display_mode", "split"),
        ("display_mode", "dual"),
        ("display_mode", "ds"),
        ("display_mode", "ultra"),
        ("picture_format", "Auto"),
        ("picture_format", "4/3"),
        ("picture_format", "16:9 "),
        ("render_resolution", "100%"),
        ("render_resolution", "50.0"),
        ("render_resolution", "125"),
        ("quality_preset", "Ultra"),
        ("quality_preset", "low"),
        ("quality_preset", "max"),
        ("vsync_mode", "off"),
        ("master_volume", "7"),
        ("master_volume", "105"),
        ("volume", "50"),
    ];
    for (setting, value) in aliases {
        assert_eq!(
            SettingChange::from_ids(setting, value),
            None,
            "{setting} {value}"
        );
    }
}

#[test]
fn volume_stops_at_its_ends_and_the_other_settings_wrap() {
    let mut settings = Settings::default();
    let louder = settings.cycled(SettingKind::Volume, true);
    assert_eq!(louder, SettingChange::Volume(MasterVolume::FULL));
    for _ in 0..=MasterVolume::MAX_STEP {
        settings.apply(settings.cycled(SettingKind::Volume, false));
    }
    assert_eq!(settings.volume, MasterVolume::MUTE);
    settings.apply(settings.cycled(SettingKind::Volume, true));
    assert_eq!(settings.value_id(SettingKind::Volume), ValueId::Name("5"));
    assert_eq!(settings.vsync, VsyncMode::Auto);
    for forward in [true, false] {
        let other = settings.cycled(SettingKind::Vsync, forward);
        assert_eq!(other, SettingChange::Vsync(VsyncMode::Unlocked));
    }
    let after_last = settings
        .with(SettingChange::Quality(QualityPreset::Ultra))
        .cycled(SettingKind::Quality, true);
    assert_eq!(after_last, SettingChange::Quality(QualityPreset::Classic));
}

#[test]
fn a_new_session_first_sends_its_sound_settings_to_the_player() {
    assert_eq!(
        Session::new(0).drain_audio_commands(),
        [
            AudioCommand::SetQuality(AudioQuality::Ultra),
            AudioCommand::SetMasterVolume(MasterVolume::FULL),
        ]
    );
}

#[test]
fn a_volume_change_reaches_the_audio_player() {
    let mut session = Session::new(0);
    session.drain_audio_commands();
    session.apply(SettingChange::Volume(MasterVolume::MUTE));
    assert_eq!(
        session.drain_audio_commands(),
        [AudioCommand::SetMasterVolume(MasterVolume::MUTE)]
    );
}

#[test]
fn the_camera_turns_at_its_speed_and_moves_between_two_steps() {
    let mut orbit = Orbit::default();
    let start = orbit.angle;
    orbit.step(60);
    let turned = 60.0 * 0.45 * 560_190.0 / 33_513_982.0;
    assert!((orbit.angle - start - turned).abs() < 1e-4, "{orbit:?}");
    let angle = |alpha: f32| {
        let eye = orbit.cameras(alpha).top.map(|camera| camera.eye);
        eye.map(|eye| eye.x.atan2(eye.z))
    };
    let step = 0.45 * 560_190.0 / 33_513_982.0;
    for (alpha, behind) in [(1.0, 0.0), (0.5, 0.5), (0.0, 1.0)] {
        let expected = orbit.angle - behind * step;
        let near = angle(alpha).is_some_and(|angle| (angle - expected).abs() < 1e-4);
        assert!(near, "{alpha} {:?} {expected}", angle(alpha));
    }
}

fn laid(mode: DisplayMode, window: Window, size: (u32, u32)) -> ScreenLayout {
    screen_layout((mode, PictureFormat::Auto), window, size)
}

#[test]
fn layouts_place_both_screens_in_one_surface_or_across_windows() -> Result<(), String> {
    let adaptive = laid(DisplayMode::Adaptive, Window::Main, (1920, 1080));
    let top = adaptive.top.ok_or("adaptive top")?;
    assert_eq!((top.width, top.height), (1920, 1080));
    assert!(adaptive.bottom.is_none());

    let classic = laid(DisplayMode::ClassicDs, Window::Main, (1280, 960));
    let (top, bottom) = (classic.top.ok_or("top")?, classic.bottom.ok_or("bottom")?);
    assert_eq!((top.width, top.height), (512, 384));
    assert_eq!((bottom.width, bottom.height), (512, 384));
    assert_eq!(bottom.y, top.y + top.height);
    assert_eq!(top.x, (1280 - 512) / 2);

    let split = laid(DisplayMode::SplitScreen, Window::Main, (1280, 720));
    let (left, right) = (split.top.ok_or("left")?, split.bottom.ok_or("right")?);
    assert_eq!((left.width, right.x, right.width), (640, 640, 640));

    let dual_main = laid(DisplayMode::DualWindow, Window::Main, (800, 600));
    let dual_second = laid(DisplayMode::DualWindow, Window::Secondary, (768, 576));
    assert!(dual_main.top.is_some() && dual_main.bottom.is_none());
    assert!(dual_second.top.is_none() && dual_second.bottom.is_some());
    let idle = laid(DisplayMode::Adaptive, Window::Secondary, (10, 10));
    assert!(idle.top.is_none() && idle.bottom.is_none());
    Ok(())
}

fn is_inside(rect: ViewportRect, width: u32, height: u32) -> bool {
    rect.width > 0
        && rect.height > 0
        && rect.x + rect.width <= width
        && rect.y + rect.height <= height
}

fn overlaps(a: ViewportRect, b: ViewportRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

#[test]
fn every_screen_stays_inside_every_surface_from_nothing_to_600_pixels() {
    for (width, height) in (0..=600u32).flat_map(|w| (0..=600u32).map(move |h| (w, h))) {
        for mode in DisplayMode::ALL {
            for window in Window::ALL {
                let layout = laid(mode, window, (width, height));
                let case = (mode, window, width, height);
                for rect in [layout.top, layout.bottom].into_iter().flatten() {
                    assert!(is_inside(rect, width, height), "{case:?} {rect:?}");
                }
                if let (Some(top), Some(bottom)) = (layout.top, layout.bottom) {
                    assert!(!overlaps(top, bottom), "{case:?} {layout:?}");
                }
            }
        }
    }
}

#[test]
fn stacked_screens_keep_the_ds_shape_when_the_surface_is_smaller() -> Result<(), String> {
    for (width, height, expected) in [
        (256, 384, (256, 192)),
        (200, 1_000, (200, 150)),
        (1_000, 200, (133, 100)),
        (1_080, 2_340, (1_024, 768)),
        (1, 2, (1, 1)),
    ] {
        let layout = laid(DisplayMode::ClassicDs, Window::Main, (width, height));
        let (top, bottom) = (layout.top.ok_or("top")?, layout.bottom.ok_or("bottom")?);
        assert_eq!((top.width, top.height), expected, "{width}x{height}");
        assert_eq!((bottom.width, bottom.height), expected, "{width}x{height}");
    }
    Ok(())
}
