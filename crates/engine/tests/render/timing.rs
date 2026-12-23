use std::rc::Rc;

use playdqmj1_engine::{
    Display, DisplayMode, QualityPreset, Session, SettingChange, Window, timing_id,
};
use playdqmj1_gfx::{TimingState, timestamps_total_ms, wgpu};

use crate::support::{Screen, display, draw, source};

fn ticks(values: &[u64]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

#[test]
fn the_time_of_a_frame_adds_every_window_and_rejects_reversed_ticks() {
    let both = ticks(&[1_000_000, 3_000_000, 5_000_000, 5_500_000]);
    assert_eq!(timestamps_total_ms(&both, 1.0), Some(2.5));
    assert_eq!(timestamps_total_ms(&both[..16], 1.0), Some(2.0));
    let reversed = ticks(&[1_000_000, 3_000_000, 5_500_000, 5_000_000]);
    assert_eq!(timestamps_total_ms(&reversed, 1.0), None);
    assert_eq!(timestamps_total_ms(&both[..8], 1.0), None);
    assert_eq!(timestamps_total_ms(&[], 1.0), None);
}

#[test]
fn a_measure_that_failed_is_neither_pending_nor_unsupported() {
    let ids = [
        TimingState::Measured,
        TimingState::Idle,
        TimingState::Pending,
        TimingState::Failed,
        TimingState::Unsupported,
    ]
    .map(timing_id);
    let expected = [
        "timestamp_query",
        "pending",
        "pending",
        "failed",
        "unsupported",
    ];
    assert_eq!(ids, expected);
}

fn frames(display: &mut Display, session: &Session, count: u32) -> Result<(), String> {
    for _ in 0..count {
        display.acquire(16.0);
        draw(display, session);
        let ctx = display.context().ok_or("no gpu device")?;
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a software GPU adapter such as Mesa lavapipe"]
fn gpu_time_is_sampled_only_while_it_is_shown() -> Result<(), String> {
    let mut display = display(&Rc::new(Screen::default()), (64, 48))?;
    display
        .attach(
            Window::Secondary,
            source(&Rc::new(Screen::default())),
            (32, 24),
        )
        .map_err(|err| err.to_string())?;
    let mut session = Session::new(0);
    session.apply(SettingChange::Display(DisplayMode::DualWindow));
    session.apply(SettingChange::Quality(QualityPreset::High));
    frames(&mut display, &session, 20)?;
    assert_eq!(display.gpu_samples(), 0);
    assert_eq!(display.gpu_timing(), Some(TimingState::Idle));
    display.measure_gpu(true);
    frames(&mut display, &session, 40)?;
    let samples = display.gpu_samples();
    assert_eq!(samples, 39);
    assert!(display.gpu_ms().is_ok_and(|ms| ms > 0.0));
    display.measure_gpu(false);
    frames(&mut display, &session, 20)?;
    assert_eq!(display.gpu_samples(), samples);
    assert_eq!(display.gpu_ms(), Err("pending"));
    Ok(())
}
