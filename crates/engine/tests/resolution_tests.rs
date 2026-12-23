use playdqmj1_engine::diagnostics::{Reading, cause};
use playdqmj1_engine::{
    AutoResolution, FrameLimit, FrameLoad, OutputLimits, Refusals, Scale, ScreenRate,
    SettingChange, Settings, ViewportRect, VsyncMode, target_ms,
};

const SCREEN_MS: f32 = 1_000.0 / 60.0;
const WHOLE: &str = "100%";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Timed {
    Never,
    WhenAsked,
    Always,
}

struct Machine {
    auto: AutoResolution,
    target_ms: f32,
    paced: bool,
    timed: Timed,
    filled: f32,
    changes: Vec<(f32, &'static str)>,
    clock_ms: f32,
}

impl Machine {
    fn new(target_ms: f32, paced: bool) -> Self {
        Self {
            auto: AutoResolution::default(),
            target_ms,
            paced,
            timed: Timed::WhenAsked,
            filled: 1.0,
            changes: Vec::new(),
            clock_ms: 0.0,
        }
    }

    fn frame(&mut self, cpu_ms: f32, whole_gpu_ms: f32) {
        let before = self.auto.scale();
        let gpu_ms = whole_gpu_ms * (1.0 - self.filled * (1.0 - before.pixels()));
        let least = if self.paced { self.target_ms } else { 0.0 };
        let period_ms = cpu_ms.max(gpu_ms).max(least);
        let is_timed = match self.timed {
            Timed::Never => false,
            Timed::WhenAsked => self.auto.needs_gpu(),
            Timed::Always => true,
        };
        let load = FrameLoad {
            period_ms,
            cpu_ms: Some(cpu_ms),
            gpu_ms: is_timed.then_some(gpu_ms),
            ..FrameLoad::default()
        };
        self.auto.observe(self.target_ms, load);
        self.clock_ms += period_ms;
        if self.auto.scale() != before {
            self.changes
                .push((self.clock_ms, self.auto.scale().label()));
        }
    }

    fn run(&mut self, seconds: f32, cost: impl Fn(f32) -> (f32, f32)) {
        let end = self.clock_ms + seconds * 1_000.0;
        while self.clock_ms < end {
            let (cpu_ms, gpu_ms) = cost(self.clock_ms / 1_000.0);
            self.frame(cpu_ms, gpu_ms);
        }
    }

    fn after(&self, seconds: f32) -> usize {
        let late = |(at, _): &&(f32, _)| *at > seconds * 1_000.0;
        self.changes.iter().filter(late).count()
    }
}

#[test]
fn a_steady_load_settles_once_and_a_held_rate_changes_nothing() {
    let clocks = [Timed::WhenAsked, Timed::Always];
    for (paced, timed) in clocks.into_iter().flat_map(|t| [(true, t), (false, t)]) {
        for (whole_gpu_ms, settled) in [
            (0.3, WHOLE),
            (8.0, WHOLE),
            (16.6, WHOLE),
            (18.0, "75%"),
            (28.0, "75%"),
            (33.0, "67%"),
            (60.0, "50%"),
            (200.0, "50%"),
        ] {
            let mut machine = Machine::new(SCREEN_MS, paced);
            machine.timed = timed;
            machine.run(600.0, |_| (0.2, whole_gpu_ms));
            assert_eq!(machine.auto.scale().label(), settled, "{whole_gpu_ms} ms");
            assert_eq!(machine.after(20.0), 0, "{:?}", machine.changes);
            assert!(machine.changes.len() <= 3, "{:?}", machine.changes);
            if settled == WHOLE {
                assert_eq!(machine.changes, []);
            }
        }
    }
}

#[test]
fn a_step_that_speeds_nothing_up_is_taken_back_and_tried_less_and_less() {
    let mut machine = Machine::new(SCREEN_MS, false);
    machine.filled = 0.05;
    machine.run(3_600.0, |_| (0.2, 25.0));
    assert_eq!(machine.auto.scale(), Scale::Whole);
    assert_eq!(machine.changes[0].1, "75%");
    let spent = machine.changes[1].0 - machine.changes[0].0;
    assert!(spent < 1_000.0, "{:?}", machine.changes);
    assert!(machine.changes.len() <= 32, "{:?}", machine.changes);
    assert!(machine.after(1_800.0) <= 8, "{:?}", machine.changes);
}

#[test]
fn a_step_after_a_useful_one_is_taken_back_alone() {
    let mut auto = AutoResolution::default();
    let mut lowest = Scale::Whole;
    for _ in 0..30_000 {
        let gpu_ms = match auto.scale() {
            Scale::Whole => 30.0,
            Scale::ThreeQuarters => 20.0,
            _ => 19.8,
        };
        let load = FrameLoad {
            period_ms: gpu_ms,
            cpu_ms: Some(0.2),
            gpu_ms: Some(gpu_ms),
            ..FrameLoad::default()
        };
        auto.observe(SCREEN_MS, load);
        lowest = lowest.min(auto.scale());
    }
    assert_eq!(lowest, Scale::TwoThirds);
    assert_eq!(auto.scale(), Scale::ThreeQuarters);
}

#[test]
fn a_useful_step_forgets_the_vain_ones() {
    let mut machine = Machine::new(SCREEN_MS, false);
    machine.filled = 0.0;
    machine.run(1_200.0, |_| (0.2, 25.0));
    assert_eq!(machine.auto.scale(), Scale::Whole);
    machine.filled = 1.0;
    machine.run(600.0, |_| (0.2, 25.0));
    assert_eq!(machine.auto.scale(), Scale::ThreeQuarters);
    machine.changes.clear();
    machine.filled = 0.0;
    machine.run(60.0, |_| (0.2, 20.0));
    let tries = machine.changes.len() / 2;
    assert!((4..=6).contains(&tries), "{:?}", machine.changes);
}

#[test]
fn a_noisy_load_around_every_threshold_never_swings() {
    for tenths in 40..400u16 {
        let mean = f32::from(tenths) / 10.0;
        let mut machine = Machine::new(SCREEN_MS, true);
        machine.run(300.0, |at| (2.0, mean * (1.0 + 0.1 * (at * 37.0).sin())));
        assert!(machine.after(20.0) <= 1, "{mean} ms: {:?}", machine.changes);
    }
}

#[test]
fn a_saw_tooth_load_stops_moving_the_resolution() {
    for period in [0.5, 1.0, 3.0, 5.0, 9.0, 20.0, 45.0] {
        let mut machine = Machine::new(SCREEN_MS, true);
        machine.run(7_200.0, |at| (2.0, 4.0 + 26.0 * (at % period) / period));
        let changes = &machine.changes;
        assert!(machine.after(3_600.0) <= 1, "{period} s: {changes:?}");
        assert!(changes.len() <= 48, "{period} s: {}", changes.len());
    }
}

#[test]
fn one_long_image_changes_nothing() {
    for whole_gpu_ms in [3.0, 15.8] {
        let mut machine = Machine::new(SCREEN_MS, true);
        machine.run(10.0, |_| (2.0, whole_gpu_ms));
        for spike in [40.0, 400.0, 5_000.0] {
            machine.frame(2.0, spike);
            machine.run(10.0, |_| (2.0, whole_gpu_ms));
            machine.frame(spike, whole_gpu_ms);
            machine.run(10.0, |_| (2.0, whole_gpu_ms));
        }
        assert_eq!(machine.changes, []);
    }
}

#[test]
fn a_window_hidden_again_and_again_changes_nothing() {
    let mut machine = Machine::new(SCREEN_MS, true);
    machine.timed = Timed::Always;
    for _ in 0..50 {
        machine.run(0.3, |_| (2.0, 15.8));
        machine.frame(3_000.0, 15.8);
    }
    assert_eq!(machine.changes, []);
}

#[test]
fn nothing_drops_when_the_processor_is_slow_or_the_gpu_is_not_timed() {
    let mut machine = Machine::new(SCREEN_MS, false);
    machine.run(60.0, |_| (30.0, 5.0));
    machine.run(60.0, |_| (30.0, 25.0));
    assert_eq!(machine.changes, []);
    let mut machine = Machine::new(SCREEN_MS, false);
    machine.timed = Timed::Never;
    machine.run(60.0, |_| (2.0, 40.0));
    assert_eq!(machine.changes, []);
    let mut auto = AutoResolution::default();
    for _ in 0..5_000 {
        auto.observe(
            SCREEN_MS,
            FrameLoad {
                period_ms: 40.0,
                cpu_ms: None,
                gpu_ms: Some(40.0),
                ..FrameLoad::default()
            },
        );
    }
    assert_eq!(auto.scale(), Scale::Whole);
}

#[test]
fn nothing_drops_when_the_gpu_fills_a_small_part_of_the_image() {
    let mut auto = AutoResolution::default();
    for _ in 0..100_000 {
        let load = FrameLoad {
            period_ms: 0.42,
            cpu_ms: Some(0.145),
            gpu_ms: Some(0.19),
            ..FrameLoad::default()
        };
        auto.observe(0.1, load);
    }
    assert_eq!(auto.scale(), Scale::Whole);
}

#[test]
fn nothing_drops_when_the_gpu_ends_before_the_target() {
    let mut auto = AutoResolution::default();
    for _ in 0..5_000 {
        let load = FrameLoad {
            period_ms: 20.0,
            cpu_ms: Some(3.0),
            gpu_ms: Some(12.0),
            ..FrameLoad::default()
        };
        auto.observe(SCREEN_MS, load);
    }
    assert_eq!(auto.scale(), Scale::Whole);
}

#[test]
fn a_burst_shorter_than_half_a_second_changes_nothing() {
    for start in 0..50u8 {
        let mut machine = Machine::new(SCREEN_MS, true);
        machine.timed = Timed::Always;
        machine.run(5.0 + f32::from(start) / 100.0, |_| (2.0, 12.0));
        machine.run(0.45, |_| (2.0, 24.0));
        machine.run(5.0, |_| (2.0, 12.0));
        assert_eq!(machine.changes, [], "{start}");
    }
}

#[test]
fn a_screen_that_waits_for_its_next_refresh_does_not_hide_the_gpu() {
    for (whole_gpu_ms, settled) in [(15.5, "75%"), (17.0, "75%"), (20.0, "75%"), (30.0, "67%")] {
        let mut auto = AutoResolution::default();
        for _ in 0..200 {
            let gpu_ms = whole_gpu_ms * auto.scale().pixels();
            let refreshes = (gpu_ms / SCREEN_MS + 0.1).ceil();
            let load = FrameLoad {
                period_ms: refreshes * SCREEN_MS,
                cpu_ms: Some(2.0),
                gpu_ms: Some(gpu_ms),
                ..FrameLoad::default()
            };
            auto.observe(SCREEN_MS, load);
        }
        assert_eq!(auto.scale().label(), settled, "{whole_gpu_ms}");
    }
}

#[test]
fn a_lighter_load_brings_the_resolution_back_step_by_step() {
    let mut machine = Machine::new(SCREEN_MS, true);
    machine.run(20.0, |_| (2.0, 60.0));
    machine.changes.clear();
    machine.run(60.0, |_| (2.0, 5.0));
    let steps: Vec<&str> = machine.changes.iter().map(|(_, step)| *step).collect();
    assert_eq!(steps, ["67%", "75%", WHOLE]);
    assert!(!machine.auto.needs_gpu());
}

#[test]
fn the_gpu_is_timed_only_once_the_rate_is_missed() {
    let mut machine = Machine::new(SCREEN_MS, true);
    machine.run(60.0, |_| (2.0, 12.0));
    assert!(!machine.auto.needs_gpu());
    machine.run(0.7, |_| (2.0, 20.0));
    assert!(machine.auto.needs_gpu());
    assert_eq!(machine.auto.scale(), Scale::Whole);
}

fn fed(auto: &mut AutoResolution, frames: u32, period_ms: f32, gpu_ms: f32) {
    for _ in 0..frames {
        let load = FrameLoad {
            period_ms,
            cpu_ms: Some(0.2),
            gpu_ms: Some(gpu_ms),
            ..FrameLoad::default()
        };
        auto.observe(SCREEN_MS, load);
    }
}

fn frames_until(auto: &mut AutoResolution, scale: Scale, ms: f32) -> u32 {
    let mut frames = 0;
    while auto.scale() != scale && frames < 10_000 {
        fed(auto, 1, ms.max(SCREEN_MS), ms);
        frames += 1;
    }
    frames
}

#[test]
fn the_first_images_after_a_change_are_not_measured() {
    let mut auto = AutoResolution::default();
    let first = frames_until(&mut auto, Scale::ThreeQuarters, 40.0);
    assert_eq!(first, 8 + 2 * 16);
    let mut auto = AutoResolution::default();
    fed(&mut auto, 8, 400.0, 400.0);
    fed(&mut auto, 60, SCREEN_MS, 5.0);
    assert!(!auto.needs_gpu());
}

#[test]
fn a_card_that_stops_answering_gives_the_whole_resolution_back() {
    let load = |gpu_ms| FrameLoad {
        period_ms: SCREEN_MS,
        cpu_ms: Some(0.2),
        gpu_ms,
        ..FrameLoad::default()
    };
    let mut auto = AutoResolution::default();
    frames_until(&mut auto, Scale::ThreeQuarters, 40.0);
    for index in 0..20_000 {
        auto.observe(SCREEN_MS, load((index % 90 == 0).then_some(15.0)));
    }
    assert_eq!(auto.scale(), Scale::ThreeQuarters);
    let mut frames = 0;
    while auto.scale() < Scale::Whole && frames < 1_000 {
        auto.observe(SCREEN_MS, load(None));
        frames += 1;
    }
    assert!((210..=300).contains(&frames), "{frames}");
    assert!(auto.is_blind() && auto.needs_gpu());
    auto.see();
    assert!(!auto.is_blind() && !auto.needs_gpu());
}

#[test]
fn a_change_of_setting_forgets_the_step_it_judged_and_the_vain_ones() {
    let mut judged = AutoResolution::default();
    frames_until(&mut judged, Scale::ThreeQuarters, 40.0);
    judged.rearm();
    fed(&mut judged, 8 + 16, 39.0, 39.0);
    assert_eq!(judged.scale(), Scale::ThreeQuarters);

    let vain = || {
        let mut auto = AutoResolution::default();
        frames_until(&mut auto, Scale::ThreeQuarters, 40.0);
        let returned = frames_until(&mut auto, Scale::Whole, 39.0);
        assert_eq!(returned, 8 + 16);
        auto
    };
    let kept = frames_until(&mut vain(), Scale::ThreeQuarters, 40.0);
    let mut rearmed = vain();
    rearmed.rearm();
    let forgotten = frames_until(&mut rearmed, Scale::ThreeQuarters, 40.0);
    assert_eq!(forgotten, 8 + 2 * 16);
    assert!(kept > forgotten + 16, "{kept} {forgotten}");
}

#[test]
fn the_resolution_returns_only_with_a_quarter_of_the_image_to_spare() {
    for (spare, returns) in [(0.74, true), (0.78, false), (0.86, false)] {
        let mut auto = AutoResolution::default();
        frames_until(&mut auto, Scale::ThreeQuarters, 40.0);
        let whole_gpu_ms = SCREEN_MS * spare;
        let gpu_ms = whole_gpu_ms * Scale::ThreeQuarters.pixels();
        fed(&mut auto, 1_000, SCREEN_MS, gpu_ms);
        assert_eq!(auto.scale() == Scale::Whole, returns, "{spare}");
    }
}

fn aimed(vsync: VsyncMode, limit: &str, follows_screen: bool, hz: Reading) -> Reading {
    let limit = FrameLimit::from_id(limit).unwrap_or_default();
    let settings = Settings::default()
        .with(SettingChange::Vsync(vsync))
        .with(SettingChange::Limit(limit));
    target_ms(settings, follows_screen, hz)
}

#[test]
fn the_target_is_the_limit_or_the_screen() {
    use VsyncMode::{Auto, Unlocked};
    let near = |reading: Reading, ms: f32| reading.is_ok_and(|found| (found - ms).abs() < 0.001);
    let screen = Ok(100.0);
    for (vsync, limit, follows_screen, ms) in [
        (Unlocked, "unlimited", false, 10.0),
        (Auto, "unlimited", false, 10.0),
        (Unlocked, "200", false, 5.0),
        (Unlocked, "200", true, 10.0),
        (Auto, "200", false, 10.0),
        (Auto, "50", false, 20.0),
        (Unlocked, "50", false, 20.0),
        (Unlocked, "ds", false, 33.430),
    ] {
        let found = aimed(vsync, limit, follows_screen, screen);
        assert!(near(found, ms), "{vsync:?} {limit} {found:?}");
    }
    let unknown = Err(cause::NOT_REPORTED);
    assert!(near(aimed(Unlocked, "200", false, unknown), 5.0));
    assert_eq!(aimed(Unlocked, "unlimited", false, unknown), unknown);
    assert_eq!(aimed(Auto, "200", false, unknown), unknown);
}

const LIMITS: OutputLimits = OutputLimits {
    multisampling: true,
    max_texture_size: 8_192,
};

#[test]
fn a_scale_keeps_both_screens_side_by_side_inside_the_picture() {
    for (width, height) in (1..70u32).flat_map(|w| (1..70u32).map(move |h| (w * 13, h * 7))) {
        for scale in Scale::ALL {
            let (whole, tall) = scale.size((width, height));
            let half = width / 2;
            let at = |x, width| {
                scale.rect(ViewportRect {
                    x,
                    y: 0,
                    width,
                    height,
                })
            };
            let (left, right) = (at(0, half), at(half, width - half));
            assert_eq!((left.x, left.x + left.width), (0, right.x));
            assert_eq!(right.x + right.width, whole);
            assert_eq!((left.height, right.height), (tall, tall));
        }
    }
    assert_eq!(Scale::TwoThirds.size((1_920, 1_080)), (1_280, 720));
    assert_eq!(Scale::Half.size((1, 1)), (1, 1));
}

#[test]
fn a_value_the_card_or_the_memory_refuses_gives_the_next_one_below() {
    let mut refusals = Refusals::default();
    let small = [Some((1_920, 1_080)), None];
    let wide = [Some((800, 600)), Some((5_120, 1_440))];
    let gap = |refusals: &Refusals, scale, sizes| refusals.gap(scale, LIMITS, sizes);
    let granted = |refusals: &Refusals, sizes| refusals.granted(Scale::Double, LIMITS, sizes);
    assert_eq!(gap(&refusals, Scale::Double, small), None);
    let too_large = Some(cause::TOO_LARGE);
    assert_eq!(gap(&refusals, Scale::Double, wide), too_large);
    assert_eq!(granted(&refusals, wide), Scale::OneAndHalf);
    refusals.refuse(Scale::OneAndHalf, cause::OUT_OF_MEMORY);
    assert_eq!(granted(&refusals, wide), Scale::Whole);
    assert_eq!(granted(&refusals, small), Scale::Double);
    let memory = Some(cause::OUT_OF_MEMORY);
    assert_eq!(gap(&refusals, Scale::OneAndHalf, small), memory);
}

#[test]
fn the_screen_rate_is_the_shortest_steady_interval() {
    let mut rate = ScreenRate::default();
    assert_eq!(rate.hertz(), Err(cause::PENDING));
    let follow = |rate: &mut ScreenRate, ms: f32, count: u32| {
        for index in 0..count {
            let jitter = if index % 2 == 0 { 0.2 } else { -0.2 };
            rate.follow(if index % 9 == 4 {
                ms * 2.0
            } else {
                ms + jitter
            });
        }
    };
    let near = |rate: &ScreenRate| rate.hertz().is_ok_and(|hz| (hz - 100.0).abs() < 3.0);
    follow(&mut rate, 10.0, 62);
    assert!(near(&rate), "{rate:?}");
    follow(&mut rate, 20.0, 310);
    for broken in [f32::NAN, 0.0, -1.0, f32::INFINITY, 0.2] {
        rate.follow(broken);
    }
    assert!(near(&rate), "{rate:?}");
    rate.forget();
    assert_eq!(rate.hertz(), Err(cause::PENDING));
}

#[test]
fn a_slower_screen_is_learned_after_a_long_steady_time() {
    let near = |rate: &ScreenRate, wanted: f32| {
        rate.hertz()
            .is_ok_and(|hz| (hz / wanted - 1.0).abs() < 0.01)
    };
    let mut rate = ScreenRate::default();
    let mut follow = |ms: f32, seconds: f32| {
        for _ in 0..(seconds * 1_000.0 / ms) as u32 {
            rate.follow(ms);
        }
        rate.clone()
    };
    assert!(near(&follow(1_000.0 / 120.0, 1.0), 120.0));
    assert!(near(&follow(1_000.0 / 60.0, 15.0), 120.0));
    assert!(near(&follow(1_000.0 / 40.0, 1.0), 120.0));
    assert!(near(&follow(1_000.0 / 60.0, 15.0), 120.0));
    assert!(near(&follow(1_000.0 / 60.0, 10.0), 60.0));
    assert!(near(&follow(1_000.0 / 120.0, 1.0), 120.0));
}
