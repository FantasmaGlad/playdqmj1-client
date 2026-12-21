use playdqmj1_audio::AudioCommand;
use playdqmj1_engine::clock::{DS_CPU_HZ, DS_FRAME_CYCLES};
use playdqmj1_engine::{
    DisplayMode, DsClock, MasterVolume, QualityPreset, Session, SettingChange, SettingKind,
    Settings, VsyncMode, Window, screen_layout,
};

#[test]
fn ds_clock_runs_exactly_the_hardware_frame_rate_at_every_display_rate() {
    let second = 1_000_000_000u64;
    let expected = 10 * DS_CPU_HZ / DS_FRAME_CYCLES;
    for hz in [60u64, 75, 120, 144, 165] {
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
                SettingChange::from_ids(kind.id(), change.value_id()),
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
    assert_eq!(settings.value_id(SettingKind::Volume), "5");
    let previous = Settings::default().cycled(SettingKind::Vsync, false);
    assert_eq!(previous, SettingChange::Vsync(VsyncMode::Unlocked));
    let after_last = settings
        .with(SettingChange::Quality(QualityPreset::Ultra))
        .cycled(SettingKind::Quality, true);
    assert_eq!(after_last, SettingChange::Quality(QualityPreset::Classic));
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
fn layouts_place_both_screens_in_one_surface_or_across_windows() -> Result<(), String> {
    let adaptive = screen_layout(DisplayMode::Adaptive, Window::Main, 1920, 1080);
    let top = adaptive.top.ok_or("adaptive top")?;
    assert_eq!((top.width, top.height), (1920, 1080));
    assert!(adaptive.bottom.is_none());

    let classic = screen_layout(DisplayMode::ClassicDs, Window::Main, 1280, 960);
    let (top, bottom) = (classic.top.ok_or("top")?, classic.bottom.ok_or("bottom")?);
    assert_eq!((top.width, top.height), (512, 384));
    assert_eq!((bottom.width, bottom.height), (512, 384));
    assert_eq!(bottom.y, top.y + top.height);
    assert_eq!(top.x, (1280 - 512) / 2);

    let split = screen_layout(DisplayMode::SplitScreen, Window::Main, 1280, 720);
    let (left, right) = (split.top.ok_or("left")?, split.bottom.ok_or("right")?);
    assert_eq!((left.width, right.x, right.width), (640, 640, 640));

    let dual_main = screen_layout(DisplayMode::DualWindow, Window::Main, 800, 600);
    let dual_second = screen_layout(DisplayMode::DualWindow, Window::Secondary, 768, 576);
    assert!(dual_main.top.is_some() && dual_main.bottom.is_none());
    assert!(dual_second.top.is_none() && dual_second.bottom.is_some());
    let idle = screen_layout(DisplayMode::Adaptive, Window::Secondary, 10, 10);
    assert!(idle.top.is_none() && idle.bottom.is_none());
    Ok(())
}
