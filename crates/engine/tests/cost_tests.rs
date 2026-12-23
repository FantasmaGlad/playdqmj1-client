use playdqmj1_engine::diagnostics::{
    FramePeriods, PeriodConditions, Reading, SETTLE_FRAMES, SETTLE_MS,
};
use playdqmj1_engine::{
    Comparison, QualityPreset, SAMPLES_PER_VALUE, SettingChange, Settings, VsyncMode,
};

const SLOWEST_MHZ: f32 = 800.0;
const FASTEST_MHZ: f32 = 2_700.0;
const IDLE_KILOCYCLES: f32 = 120.0;

struct SimulatedGpu {
    mhz: f32,
}

impl SimulatedGpu {
    fn run(&mut self, kilocycles: f32) -> f32 {
        let ms = kilocycles / self.mhz;
        let wanted = SLOWEST_MHZ * (kilocycles / IDLE_KILOCYCLES).powi(2);
        self.mhz += (wanted.clamp(SLOWEST_MHZ, FASTEST_MHZ) - self.mhz) / 8.0;
        ms
    }
}

const fn kilocycles(quality: QualityPreset) -> f32 {
    match quality {
        QualityPreset::Classic => 120.0,
        QualityPreset::High => 160.0,
        QualityPreset::Ultra => 380.0,
    }
}

#[test]
fn the_costs_keep_the_order_of_the_work_on_a_gpu_that_slows_down_when_idle() {
    for shown in QualityPreset::ALL {
        let mut gpu = SimulatedGpu { mhz: SLOWEST_MHZ };
        for _ in 0..200 {
            gpu.run(kilocycles(shown));
        }
        let mut comparison = Comparison::new(QualityPreset::ALL.len());
        while let Some(index) = comparison.next() {
            gpu.run(kilocycles(shown));
            comparison.drawn(index, Ok(1.0));
            let gpu_ms = gpu.run(kilocycles(QualityPreset::ALL[index]));
            comparison.timed(index, Ok(gpu_ms));
        }
        assert!(comparison.is_done());
        let times = comparison.finish();
        let gpu_ms: Vec<Option<f32>> = times.iter().map(|(_, ms)| ms.ok()).collect();
        assert!(gpu_ms.iter().all(Option::is_some), "{gpu_ms:?}");
        assert!(gpu_ms.is_sorted(), "{shown:?} shown: {gpu_ms:?}");
    }
}

#[test]
fn a_period_that_changes_at_each_frame_is_shown_by_its_mean() {
    let settings = Settings::default();
    let conditions = PeriodConditions::default();
    let mut periods = FramePeriods::default();
    for frame in 0..600u64 {
        let ms = if frame.is_multiple_of(2) { 10.0 } else { 20.0 };
        periods.record(settings, conditions, frame, Ok(ms));
    }
    let shown = periods.get(settings.vsync);
    assert!(shown.is_some_and(|ms| (ms - 15.0).abs() < 0.1), "{shown:?}");
}

#[test]
fn values_take_turns_and_stop_after_the_same_number_of_samples() {
    let mut comparison = Comparison::new(3);
    let mut order = Vec::new();
    while let Some(index) = comparison.next() {
        order.push(index);
        comparison.drawn(index, Ok(1.0));
        assert!(!comparison.is_done());
    }
    assert_eq!(order.len(), 3 * SAMPLES_PER_VALUE);
    let turns = order.chunks(3).all(|turn| turn == [0, 1, 2]);
    assert!(turns, "{order:?}");
    for index in &order {
        assert!(!comparison.is_done());
        comparison.timed(*index, Ok(2.0));
    }
    assert!(comparison.is_done());
    assert_eq!(comparison.finish(), [(Ok(1.0), Ok(2.0)); 3]);
}

fn median_of(readings: impl Iterator<Item = Reading>) -> Reading {
    let mut comparison = Comparison::new(1);
    for reading in readings.take(SAMPLES_PER_VALUE) {
        comparison.drawn(0, Ok(1.0));
        comparison.timed(0, reading);
    }
    let times = comparison.finish();
    times.first().map_or(Err("no value"), |(_, gpu_ms)| *gpu_ms)
}

#[test]
fn a_cost_is_a_median_or_the_reason_it_is_missing() {
    let spiked = (0..).map(|n| Ok(if n % 3 == 0 { 9.0 } else { 0.5 }));
    assert_eq!(median_of(spiked), Ok(0.5));
    let mostly =
        |cause: &'static str| (0..).map(move |n| if n % 3 == 0 { Ok(0.5) } else { Err(cause) });
    assert_eq!(median_of(mostly("failed")), Err("failed"));
    assert_eq!(
        median_of((0..).map(|_| Err("unsupported"))),
        Err("unsupported")
    );
    let unseen = "below_clock_resolution";
    assert_eq!(median_of(mostly(unseen)), Err(unseen));
}

fn frames(
    periods: &mut FramePeriods,
    (vsync, conditions): (VsyncMode, PeriodConditions),
    first: u64,
    samples: impl IntoIterator<Item = f32>,
) -> u64 {
    let settings = Settings::default().with(SettingChange::Vsync(vsync));
    let mut frame_index = first;
    for ms in samples {
        periods.record(settings, conditions, frame_index, Ok(ms));
        frame_index += 1;
    }
    frame_index
}

const SETTLE: usize = SETTLE_FRAMES as usize;
const SAME: PeriodConditions = PeriodConditions {
    rom: 1,
    model: Some(1),
    surface: (640, 480),
    display: playdqmj1_engine::DisplayMode::Adaptive,
    format: playdqmj1_engine::PictureFormat::Auto,
    quality: QualityPreset::High,
    resolution: playdqmj1_engine::Resolution::Auto,
    limit: playdqmj1_engine::FrameLimit::Unlimited,
    debug_text: false,
    debug_graphs: false,
};

#[test]
fn a_period_belongs_to_one_mode_after_it_settled() {
    let mut periods = FramePeriods::default();
    let (auto, unlocked) = ((VsyncMode::Auto, SAME), (VsyncMode::Unlocked, SAME));
    let next = frames(&mut periods, auto, 0, [20.0; SETTLE + 10]);
    let next = frames(&mut periods, unlocked, next, [90.0; SETTLE]);
    assert_eq!(periods.get(VsyncMode::Unlocked), None);
    let next = frames(&mut periods, unlocked, next, [4.0; 10]);
    let both = |periods: &FramePeriods| VsyncMode::ALL.map(|vsync| periods.get(vsync));
    assert_eq!(both(&periods), [Some(20.0), Some(4.0)]);
    frames(&mut periods, unlocked, next + 9, [50.0; SETTLE]);
    assert_eq!(both(&periods), [Some(20.0), Some(4.0)]);
    let other_model = PeriodConditions {
        model: Some(4),
        ..SAME
    };
    frames(&mut periods, (VsyncMode::Auto, other_model), 0, [20.0]);
    assert_eq!(both(&periods), [None, None]);
}

#[test]
fn settling_lasts_half_a_second_even_at_high_frame_rates() {
    let mut periods = FramePeriods::default();
    let mut settled = 0.0;
    for frame_index in 0..1_000 {
        frames(&mut periods, (VsyncMode::Auto, SAME), frame_index, [1.0]);
        if periods.get(VsyncMode::Auto).is_some() {
            break;
        }
        settled += 1.0;
    }
    assert!((SETTLE_MS..SETTLE_MS + 3.0).contains(&settled), "{settled}");
}
