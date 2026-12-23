use playdqmj1_engine::{
    DisplayMode, FrameLimit, PictureFormat, Ratio, ScreenLayout, SettingChange, SettingKind,
    Settings, ViewportRect, Window, screen_layout,
};

const DS: (u32, u32) = (256, 192);

fn format(id: &str) -> Result<PictureFormat, String> {
    PictureFormat::from_id(id).ok_or_else(|| format!("{id} is refused"))
}

#[test]
fn a_ratio_keeps_both_terms_and_the_angle_of_the_camera_in_bounds() {
    for (text, accepted) in [
        ("4:3", true),
        ("4:1", true),
        ("99:25", true),
        ("1:3", true),
        ("33:99", true),
        ("99:24", false),
        ("5:1", false),
        ("1:4", false),
        ("32:99", false),
        ("0:1", false),
        ("1:0", false),
        ("100:50", false),
        ("04:3", false),
        ("+4:3", false),
        ("4:3:1", false),
        ("4", false),
        (":", false),
        ("", false),
    ] {
        assert_eq!(Ratio::parse(text).is_some(), accepted, "{text}");
        assert_eq!(PictureFormat::from_id(text).is_some(), accepted, "{text}");
    }
}

#[test]
fn a_step_changes_one_term_and_stops_at_the_bounds() {
    let mut settings = Settings::default();
    let mut step = |width, height| {
        let change = settings.reshaped(width, height)?;
        settings.apply(change);
        Some(settings.format.id().to_string())
    };
    assert_eq!(step(1, 0).as_deref(), Some("5:3"));
    assert_eq!(step(0, 1).as_deref(), Some("5:4"));
    assert_eq!(step(-1, 0).as_deref(), Some("4:4"));
    for _ in 0..3 {
        assert!(step(0, -1).is_some());
    }
    assert_eq!(step(0, -1), None);
    assert_eq!(step(1, 0), None);
    assert_eq!(settings.format.id().to_string(), "4:1");
}

#[test]
fn a_plain_arrow_goes_to_the_listed_neighbor_of_any_value() -> Result<(), String> {
    for (id, before, after) in [
        ("4:3", "window", "3:2"),
        ("8:6", "window", "3:2"),
        ("7:5", "4:3", "3:2"),
        ("17:9", "16:9", "21:9"),
        ("32:18", "16:10", "21:9"),
        ("4:1", "32:9", "1:1"),
        ("7:6", "4:3", "1:1"),
        ("2:3", "3:4", "9:16"),
        ("1:3", "9:16", "auto"),
    ] {
        let settings = Settings::default().with(SettingChange::Format(format(id)?));
        let near = |forward| settings.cycled(SettingKind::Format, forward);
        let near = [false, true].map(|forward| near(forward).value_id().to_string());
        assert_eq!(near, [before, after], "{id}");
    }
    for (id, before, after) in [
        ("30", "ds", "60"),
        ("100", "90", "120"),
        ("130", "120", "144"),
        ("9999", "2000", "stable"),
        ("ds", "unlimited", "60"),
        ("unlimited", "stable", "ds"),
    ] {
        let limit = FrameLimit::from_id(id).ok_or(id)?;
        let settings = Settings::default().with(SettingChange::Limit(limit));
        let near = |forward| settings.cycled(SettingKind::Limit, forward);
        let near = [false, true].map(|forward| near(forward).value_id().to_string());
        assert_eq!(near, [before, after], "{id}");
    }
    Ok(())
}

#[test]
fn a_ds_canvas_holds_the_screen_of_the_console_between_even_margins() -> Result<(), String> {
    let area = (1_920, 1_080);
    for (id, canvas) in [
        ("auto", DS),
        ("window", (342, 192)),
        ("4:3", DS),
        ("16:9", (342, 192)),
        ("32:9", (682, 192)),
        ("4:1", (768, 192)),
        ("1:1", (256, 256)),
        ("9:16", (256, 456)),
        ("1:3", (256, 768)),
    ] {
        assert_eq!(format(id)?.ds_canvas(area), canvas, "{id}");
    }
    for (wide, tall) in (1..=99u8).flat_map(|w| (1..=99u8).map(move |h| (w, h))) {
        let Some(ratio) = Ratio::new(wide, tall) else {
            continue;
        };
        let (width, height) = PictureFormat::Fixed(ratio).ds_canvas(area);
        assert!(width == DS.0 || height == DS.1, "{ratio}");
        assert!((DS.0..=768).contains(&width) && (DS.1..=768).contains(&height));
        assert_eq!(((width - DS.0) % 2, (height - DS.1) % 2), (0, 0));
        let wanted = f64::from(wide) / f64::from(tall);
        let drawn = f64::from(width) / f64::from(height);
        assert!(
            (drawn / wanted - 1.0).abs() < 0.006,
            "{ratio} {width}x{height}"
        );
    }
    for extreme in [(16_384, 1), (1, 16_384)] {
        let (width, height) = PictureFormat::Window.ds_canvas(extreme);
        assert_eq!(width.max(height), 768);
    }
    Ok(())
}

fn holds(layout: ScreenLayout, (width, height): (u32, u32)) -> bool {
    let inside = |r: ViewportRect| {
        r.width > 0 && r.height > 0 && r.x + r.width <= width && r.y + r.height <= height
    };
    let screens = [layout.top, layout.bottom];
    let apart = match screens {
        [Some(top), Some(bottom)] => {
            top.y + top.height <= bottom.y || top.x + top.width <= bottom.x
        }
        _ => true,
    };
    apart && screens.into_iter().flatten().all(inside)
}

#[test]
fn every_format_stays_inside_every_surface_and_fills_one_of_its_sides() {
    let sizes = (0..=900u32)
        .step_by(13)
        .chain([1, 2, 3, 191, 192, 256, 960]);
    let sizes: Vec<u32> = sizes.collect();
    let sizes: Vec<(u32, u32)> = sizes
        .iter()
        .flat_map(|w| sizes.iter().map(move |h| (*w, *h)))
        .collect();
    for format in PictureFormat::LISTED {
        for &size in &sizes {
            for mode in DisplayMode::ALL {
                let layout = screen_layout((mode, format), Window::Main, size);
                assert!(
                    holds(layout, size),
                    "{format:?} {mode:?} {size:?} {layout:?}"
                );
            }
            if size.0 > 0 && size.1 > 0 {
                let (width, height) = format.fit(size);
                assert!(width <= size.0 && height <= size.1, "{format:?} {size:?}");
                assert!(width == size.0 || height == size.1, "{format:?} {size:?}");
            }
        }
    }
}

#[test]
fn a_window_past_the_widest_format_keeps_bands_at_every_quality() -> Result<(), String> {
    for (area, shown) in [
        ((3_840, 600), (2_400, 600)),
        ((2_400, 600), (2_400, 600)),
        ((400, 1_600), (400, 1_200)),
        ((3_440, 1_440), (3_440, 1_440)),
        ((9, 1), (4, 1)),
        ((1, 9), (1, 3)),
    ] {
        for id in ["auto", "window"] {
            assert_eq!(format(id)?.fit(area), shown, "{id} {area:?}");
        }
        let (width, height) = PictureFormat::Window.ds_canvas(area);
        let error = f64::from(width * shown.1) / f64::from(height * shown.0) - 1.0;
        assert!(error.abs() < 0.01, "{area:?} {width}x{height}");
    }
    Ok(())
}

#[test]
fn a_wide_top_screen_keeps_the_pixels_of_the_bottom_one() -> Result<(), String> {
    let format = format("16:9")?;
    let layout = screen_layout((DisplayMode::ClassicDs, format), Window::Main, (1_280, 960));
    let (top, bottom) = (layout.top.ok_or("top")?, layout.bottom.ok_or("bottom")?);
    assert_eq!((top.width, top.height), (684, 384));
    assert_eq!((bottom.width, bottom.height), (512, 384));
    assert_eq!(top.x + (684 - 512) / 2, bottom.x);
    assert_eq!(top.y + top.height, bottom.y);
    let settings = Settings::default().with(SettingChange::Format(format));
    assert_eq!(settings.format, format);
    Ok(())
}
