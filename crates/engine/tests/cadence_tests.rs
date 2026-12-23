use core::time::Duration;

use playdqmj1_engine::diagnostics::cause;
use playdqmj1_engine::{Cadence, FrameLimit, FrameRate, Redraws, Session, SettingChange};

fn limit(id: &str) -> Result<FrameLimit, String> {
    FrameLimit::from_id(id).ok_or_else(|| format!("{id} is refused"))
}

#[test]
fn a_limit_accepts_only_its_stable_ids_between_its_bounds() {
    for limit in FrameLimit::LISTED {
        assert_eq!(FrameLimit::from_id(&limit.id().to_string()), Some(limit));
    }
    for (id, accepted) in [
        ("30", true),
        ("9999", true),
        ("61", true),
        ("29", false),
        ("10000", false),
        ("060", false),
        ("+60", false),
        ("stable", true),
        ("Stable", false),
        ("DS", false),
        ("", false),
    ] {
        assert_eq!(FrameLimit::from_id(id).is_some(), accepted, "{id}");
    }
    assert_eq!(FrameLimit::default(), FrameLimit::Unlimited);
}

#[test]
fn a_step_moves_by_one_from_any_limit_and_stops_at_the_bounds() -> Result<(), String> {
    let stepped = |id, change| -> Result<Option<String>, String> {
        let next = limit(id)?.stepped(change);
        Ok(next.map(|limit| limit.id().to_string()))
    };
    assert_eq!(stepped("60", 1)?.as_deref(), Some("61"));
    assert_eq!(stepped("60", -10)?.as_deref(), Some("50"));
    assert_eq!(stepped("ds", 1)?.as_deref(), Some("31"));
    assert_eq!(stepped("unlimited", -1)?.as_deref(), Some("9998"));
    assert_eq!(stepped("30", -1)?, None);
    assert_eq!(stepped("9999", 1)?, None);
    assert_eq!(FrameRate::new(144).map(FrameRate::per_second), Some(144));
    Ok(())
}

fn pictures(limit: FrameLimit, callback: Duration, lead: Duration, seconds: u32) -> u32 {
    let mut cadence = Cadence::default();
    let mut drawn = 0;
    let mut now = Duration::ZERO;
    while now < Duration::from_secs(1) * seconds {
        if cadence.wait(limit, now, lead).is_none() {
            cadence.drawn(now);
            drawn += 1;
        }
        now += callback;
    }
    drawn
}

#[test]
fn a_free_loop_reaches_its_limit_within_one_picture_in_a_thousand() {
    for limit in FrameLimit::LISTED {
        let Some(period) = limit.period() else {
            continue;
        };
        let drawn = pictures(limit, Duration::from_micros(7), Duration::ZERO, 4);
        let wanted = 4.0 / period.as_secs_f64();
        let error = (f64::from(drawn) - wanted).abs() / wanted;
        assert!(error < 0.01, "{limit:?} {drawn} for {wanted}");
    }
}

#[test]
fn a_limit_on_a_screen_keeps_its_mean_and_never_halves_a_rate_the_screen_reaches()
-> Result<(), String> {
    for (id, hertz, expected) in [
        ("60", 60.001, 60.0),
        ("60", 59.95, 59.95),
        ("60", 100.0, 60.0),
        ("75", 60.0, 60.0),
        ("ds", 60.0, 29.913),
        ("ds", 100.0, 29.913),
        ("240", 144.0, 144.0),
        ("1000", 60.0, 60.0),
    ] {
        let refresh = Duration::from_secs_f64(1.0 / hertz);
        let drawn = pictures(limit(id)?, refresh, refresh / 2, 100);
        let rate = f64::from(drawn) / 100.0;
        assert!((rate - expected).abs() < 0.05, "{id} on {hertz}: {rate}");
    }
    Ok(())
}

#[test]
fn a_late_picture_is_not_followed_by_a_burst() -> Result<(), String> {
    let limit = limit("100")?;
    let ms = Duration::from_millis;
    let mut cadence = Cadence::default();
    assert_eq!(cadence.wait(limit, ms(0), ms(0)), None);
    cadence.drawn(ms(0));
    assert_eq!(cadence.wait(limit, ms(3), ms(0)), Some(ms(10)));
    cadence.drawn(ms(45));
    assert_eq!(cadence.wait(limit, ms(46), ms(0)), Some(ms(55)));
    assert_eq!(cadence.wait(FrameLimit::Unlimited, ms(46), ms(0)), None);
    Ok(())
}

#[test]
fn pictures_the_system_asks_for_never_push_the_next_one_past_a_period() -> Result<(), String> {
    let limit = limit("50")?;
    let ms = Duration::from_millis;
    for lead in [ms(0), ms(8)] {
        let mut cadence = Cadence::default();
        assert_eq!(cadence.wait(limit, ms(0), lead), None);
        for now in (0..2_000).step_by(7) {
            cadence.drawn(ms(now));
            let next = cadence.wait(limit, ms(now), lead);
            assert!(next.is_some_and(|next| next <= ms(now + 20)), "{next:?}");
        }
    }
    Ok(())
}

#[test]
fn a_page_draws_the_refreshes_its_limit_asks_for_and_counts_the_time_of_the_others()
-> Result<(), String> {
    const REFRESH_MS: f32 = 10.0;
    for (id, drawn, longest_ms) in [("unlimited", 100, 10.0), ("50", 50, 20.0), ("60", 60, 20.0)] {
        let limit = limit(id)?;
        let mut redraws = Redraws::default();
        let steps = (0..100).filter_map(|_| redraws.due_after(REFRESH_MS, limit, None));
        let steps: Vec<f32> = steps.collect();
        assert!(steps.len().abs_diff(drawn) <= 1, "{id} {}", steps.len());
        let elapsed: f32 = steps.iter().sum();
        assert!((elapsed - 1_000.0).abs() <= longest_ms, "{id} {elapsed}");
        assert!(steps.iter().all(|ms| *ms <= longest_ms), "{id} {steps:?}");
        let hz = redraws.screen_hz();
        assert!(hz.is_ok_and(|hz| (hz - 100.0).abs() < 0.1), "{hz:?}");
        redraws.forget_screen();
        assert_eq!(redraws.screen_hz(), Err(cause::PENDING));
    }
    let mut redraws = Redraws::default();
    let unlimited = FrameLimit::Unlimited;
    assert_eq!(redraws.due_after(-5.0, unlimited, None), Some(-5.0));
    assert!(
        redraws
            .due_after(f32::NAN, unlimited, None)
            .is_some_and(f32::is_nan)
    );
    assert_eq!(
        redraws.due_after(REFRESH_MS, unlimited, None),
        Some(REFRESH_MS)
    );
    Ok(())
}

#[test]
fn the_ds_limit_shows_the_state_of_the_console_and_the_others_interpolate() -> Result<(), String> {
    let mut session = Session::new(0);
    session.advance(0.0, 0.0);
    session.advance(4.0, 0.0);
    assert!((0.2..0.3).contains(&session.alpha()), "{}", session.alpha());
    session.apply(SettingChange::Limit(limit("ds")?));
    assert_eq!(session.alpha().to_bits(), 1.0f32.to_bits());
    Ok(())
}
