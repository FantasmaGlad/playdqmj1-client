use playdqmj1_engine::{AutoResolution, FrameLoad, FrameRate, Scale, StableRate};

const FLOOR_MS: f32 = 1_000.0 / 60.0;

struct Machine {
    stable: StableRate,
    overhead_ms: f32,
    is_gpu_timed: bool,
    is_lost: fn(u32) -> bool,
    clock_ms: f32,
    changes: Vec<(f32, f32)>,
}

impl Machine {
    fn new() -> Self {
        Self {
            stable: StableRate::default(),
            overhead_ms: 0.0,
            is_gpu_timed: true,
            is_lost: |_| false,
            clock_ms: 0.0,
            changes: Vec::new(),
        }
    }

    fn frame(&mut self, cpu_ms: f32, gpu_ms: f32) {
        self.timed_frame(cpu_ms, gpu_ms, self.is_gpu_timed);
    }

    fn timed_frame(&mut self, cpu_ms: f32, gpu_ms: f32, is_read: bool) {
        let before = self.stable.period_ms(FLOOR_MS);
        let work_ms = cpu_ms.max(gpu_ms) + self.overhead_ms;
        let load = FrameLoad {
            period_ms: work_ms.max(before),
            cpu_ms: Some(cpu_ms),
            gpu_ms: is_read.then_some(gpu_ms),
            is_gpu_due: self.is_gpu_timed,
            ..FrameLoad::default()
        };
        self.stable.observe(FLOOR_MS, load);
        self.clock_ms += load.period_ms;
        let after = self.stable.period_ms(FLOOR_MS);
        if after.to_bits() != before.to_bits() {
            self.changes
                .push((self.clock_ms / 1_000.0, 1_000.0 / after));
        }
    }

    fn run(&mut self, seconds: f32, cost: impl Fn(u32) -> (f32, f32)) {
        let end = self.clock_ms + seconds * 1_000.0;
        let mut index = 0;
        while self.clock_ms < end {
            let (cpu_ms, gpu_ms) = cost(index);
            let is_read = self.is_gpu_timed && !(self.is_lost)(index);
            self.timed_frame(cpu_ms, gpu_ms, is_read);
            index += 1;
        }
    }

    fn rate(&self) -> f32 {
        1_000.0 / self.stable.period_ms(FLOOR_MS)
    }

    fn after(&self, seconds: f32) -> usize {
        self.changes.iter().filter(|(at, _)| *at > seconds).count()
    }
}

fn near(found: f32, wanted: f32) -> bool {
    (found / wanted - 1.0).abs() < 0.06
}

#[test]
fn a_steady_cost_is_held_with_its_margin_after_one_change() {
    for (cpu_ms, gpu_ms, rate) in [
        (0.1, 0.4, 2_000.0),
        (1.0, 0.4, 800.0),
        (2.0, 5.0, 160.0),
        (0.001, 0.001, 9_999.0),
    ] {
        let mut machine = Machine::new();
        machine.run(600.0, |_| (cpu_ms, gpu_ms));
        assert!(near(machine.rate(), rate), "{} for {rate}", machine.rate());
        assert_eq!(machine.changes.len(), 1, "{:?}", machine.changes);
        assert_eq!(machine.after(5.0), 0, "{:?}", machine.changes);
    }
}

#[test]
fn a_noisy_cost_never_swings() {
    for tenths in 2..60u8 {
        let mean = f32::from(tenths) / 10.0;
        let mut machine = Machine::new();
        machine.run(60.0, |i| {
            (0.05, mean * (1.0 + 0.15 * (i as f32 * 0.7).sin()))
        });
        assert!(machine.changes.len() <= 2, "{mean}: {:?}", machine.changes);
        assert_eq!(machine.after(6.0), 0, "{mean}: {:?}", machine.changes);
    }
}

#[test]
fn one_long_image_does_not_lower_the_rate() {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.2, 0.8));
    machine.changes.clear();
    for long_ms in [2.0, 9.0, 60.0, 900.0] {
        machine.frame(0.2, long_ms);
        machine.run(3.0, |_| (0.2, 0.8));
        machine.frame(long_ms, 0.8);
        machine.run(3.0, |_| (0.2, 0.8));
    }
    assert_eq!(machine.changes, []);
}

#[test]
fn a_heavier_cost_lowers_the_rate_within_a_second_and_a_lighter_one_raises_it_later() {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.2, 1.0));
    machine.changes.clear();
    let start = machine.clock_ms / 1_000.0;
    machine.run(20.0, |_| (0.2, 4.0));
    assert!(near(machine.rate(), 200.0), "{}", machine.rate());
    assert_eq!(machine.changes.len(), 1, "{:?}", machine.changes);
    assert!(machine.changes[0].0 - start < 1.0, "{:?}", machine.changes);
    machine.changes.clear();
    let start = machine.clock_ms / 1_000.0;
    machine.run(20.0, |_| (0.2, 1.0));
    assert!(near(machine.rate(), 800.0), "{}", machine.rate());
    let (at, _) = machine.changes[0];
    assert!((3.5..6.0).contains(&(at - start)), "{:?}", machine.changes);
}

#[test]
fn a_cost_of_two_levels_is_held_at_the_higher_one() {
    for (one_in, rate) in [(2, 200.0), (10, 200.0), (40, 200.0), (1_000, 1_600.0)] {
        let mut machine = Machine::new();
        machine.run(300.0, |i| (0.1, if i % one_in == 0 { 4.0 } else { 0.5 }));
        assert!(near(machine.rate(), rate), "{one_in}: {}", machine.rate());
        assert_eq!(machine.after(20.0), 0, "{one_in}: {:?}", machine.changes);
    }
}

#[test]
fn a_rate_the_measured_cost_does_not_explain_is_tried_less_and_less() {
    let mut machine = Machine::new();
    machine.overhead_ms = 0.4;
    machine.run(3_600.0, |_| (0.1, 0.2));
    let tries = machine.changes.len();
    assert!((3..=28).contains(&tries), "{tries}");
    assert!(machine.after(1_800.0) <= 8, "{:?}", machine.changes);
    assert!(machine.rate() < 1_666.0, "{}", machine.rate());
    assert!(machine.rate() > 1_000.0, "{}", machine.rate());
}

#[test]
fn a_cost_over_the_floor_stays_at_the_floor() {
    let mut machine = Machine::new();
    machine.run(60.0, |_| (0.2, 25.0));
    assert!(near(machine.rate(), 60.0));
    assert_eq!(machine.changes, []);
    machine.run(20.0, |_| (0.2, 2.0));
    machine.run(20.0, |_| (0.2, 25.0));
    assert!(near(machine.rate(), 60.0), "{}", machine.rate());
}

#[test]
fn lost_gpu_times_never_pass_for_a_free_gpu() {
    let losses: [fn(u32) -> bool; 4] = [
        |i| i % 90 == 45,
        |i| i % 20 == 5,
        |i| i % 3 > 0,
        |i| (i / 400) % 2 == 1,
    ];
    for is_lost in losses {
        for (gpu_ms, rate) in [(3.0, 266.0), (9.0, 89.0)] {
            let mut machine = Machine::new();
            machine.is_lost = is_lost;
            machine.run(120.0, |_| (1.0, gpu_ms));
            assert!(near(machine.rate(), rate), "{} {rate}", machine.rate());
            assert_eq!(machine.changes.len(), 1, "{:?}", machine.changes);
            assert!(machine.stable.is_gpu_timed());
        }
    }
}

#[test]
fn a_gpu_that_has_not_answered_yet_keeps_the_rate_at_the_floor() {
    let mut machine = Machine::new();
    machine.is_lost = |_| true;
    machine.run(60.0, |_| (1.0, 9.0));
    assert_eq!(machine.changes, []);
    assert!(!machine.stable.is_gpu_timed());
    machine.is_lost = |_| false;
    machine.run(10.0, |_| (1.0, 9.0));
    assert!(near(machine.rate(), 89.0), "{}", machine.rate());
}

#[test]
fn a_change_forgets_the_gpu_time_and_a_rate_given_back_waits_again() {
    let mut machine = held();
    machine.stable.rearm();
    assert!(!machine.stable.is_gpu_timed());
    let mut machine = Machine::new();
    machine.run(1.7, |_| (0.1, 0.8));
    machine.stable.wait_at_the_floor();
    machine.run(2.5, |_| (0.1, 0.8));
    assert_eq!(machine.changes, []);
    machine.run(1.2, |_| (0.1, 0.8));
    assert_eq!(machine.changes.len(), 1);
}

#[test]
fn without_a_gpu_time_the_processor_alone_sets_the_rate() {
    let mut machine = Machine::new();
    machine.is_gpu_timed = false;
    machine.run(30.0, |_| (1.0, 0.1));
    assert!(near(machine.rate(), 800.0), "{}", machine.rate());
    assert!(!machine.stable.is_gpu_timed());
    machine.is_gpu_timed = true;
    machine.run(10.0, |_| (1.0, 2.0));
    assert!(machine.stable.is_gpu_timed());
    assert!(near(machine.rate(), 400.0), "{}", machine.rate());
}

#[test]
fn the_resolution_acts_under_the_floor_and_the_rate_above_it() {
    let mut machine = Machine::new();
    let mut auto = AutoResolution::default();
    let mut both = 0;
    for step in 0..400_000u32 {
        let is_heavy = (20_000..30_000).contains(&step);
        let whole_gpu_ms = if is_heavy { 24.0 } else { 2.0 };
        let (rate, scale) = (machine.stable.period_ms(FLOOR_MS), auto.scale());
        let gpu_ms = whole_gpu_ms * scale.pixels();
        let load = FrameLoad {
            period_ms: gpu_ms.max(rate),
            cpu_ms: Some(0.2),
            gpu_ms: Some(gpu_ms),
            ..FrameLoad::default()
        };
        auto.observe(FLOOR_MS, load);
        if auto.scale() < Scale::Whole {
            machine.stable.wait_at_the_floor();
        } else {
            machine.stable.observe(FLOOR_MS, load);
        }
        let moved = machine.stable.period_ms(FLOOR_MS).to_bits() != rate.to_bits();
        both += u32::from(moved && auto.scale() != scale);
        if auto.scale() < Scale::Whole {
            assert_eq!(machine.stable.period_ms(FLOOR_MS), FLOOR_MS, "{step}");
        }
        if step == 29_999 {
            assert_eq!(auto.scale(), Scale::ThreeQuarters);
        }
    }
    assert_eq!(both, 0);
    assert_eq!(auto.scale(), Scale::Whole);
    assert!(near(machine.rate(), 400.0), "{}", machine.rate());
}

#[test]
fn images_often_late_lower_the_rate_at_once_to_what_they_reach() {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.1, 0.4));
    machine.changes.clear();
    for index in 0..4_000 {
        let before = machine.stable.period_ms(FLOOR_MS);
        let load = FrameLoad {
            period_ms: if index % 20 == 0 { 3.0 } else { before },
            cpu_ms: Some(0.1),
            gpu_ms: Some(0.4),
            ..FrameLoad::default()
        };
        machine.stable.observe(FLOOR_MS, load);
        machine.clock_ms += load.period_ms;
        if machine.clock_ms > 11_200.0 {
            break;
        }
    }
    assert!(near(machine.rate(), 500.0), "{}", machine.rate());
}

#[test]
fn a_cost_that_fills_the_image_gives_its_margin_back_before_any_image_is_late() {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.1, 1.0));
    machine.changes.clear();
    machine.run(2.0, |_| (0.1, 1.24));
    assert!(near(machine.rate(), 645.0), "{}", machine.rate());
    assert_eq!(machine.changes.len(), 1, "{:?}", machine.changes);
}

#[test]
fn a_faster_screen_lifts_the_rate_at_once() {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.1, 8.0));
    assert!(near(machine.rate(), 100.0), "{}", machine.rate());
    assert_eq!(machine.stable.period_ms(5.0), 5.0);
}

#[test]
fn the_floor_is_never_slower_than_the_screen() {
    for (hz, rate) in [
        (47.95, 48),
        (50.0, 50),
        (59.94, 60),
        (60.0, 60),
        (60.001, 60),
        (74.97, 75),
        (119.88, 120),
        (143.86, 144),
        (164.96, 165),
        (170.0, 170),
        (239.76, 240),
        (24.0, 30),
    ] {
        let floor = StableRate::default().rate(1_000.0 / hz);
        assert_eq!(floor.map(FrameRate::per_second), Some(rate), "{hz}");
    }
}

fn held() -> Machine {
    let mut machine = Machine::new();
    machine.run(10.0, |_| (0.1, 0.8));
    assert!(near(machine.rate(), 1_000.0), "{}", machine.rate());
    machine
}

fn fed(machine: &mut Machine, frames: u32, load: impl Fn(u32, f32) -> FrameLoad) {
    for index in 0..frames {
        let target_ms = machine.stable.period_ms(FLOOR_MS);
        machine.stable.observe(FLOOR_MS, load(index, target_ms));
    }
}

#[test]
fn a_hidden_window_does_not_lower_the_rate() {
    for (idle_ms, blocked_ms) in [(991.0, 0.0), (0.0, 991.0)] {
        let mut machine = held();
        let rate = machine.rate();
        fed(&mut machine, 5_000, |_, _| FrameLoad {
            period_ms: 1_000.0,
            cpu_ms: Some(3.0),
            gpu_ms: Some(6.0),
            idle_ms,
            blocked_ms,
            is_gpu_due: true,
        });
        assert_eq!(machine.rate().to_bits(), rate.to_bits(), "{idle_ms}");
    }
}

#[test]
fn an_image_late_by_a_wait_does_not_lower_the_rate() {
    for (idle, blocked) in [(1.45, 0.0), (0.2, 6.0)] {
        let mut machine = held();
        let rate = machine.rate();
        fed(&mut machine, 20_000, |index, target_ms| {
            let waits = if index % 5 == 0 {
                (idle * target_ms, blocked * target_ms)
            } else {
                (0.2 * target_ms, 0.0)
            };
            FrameLoad {
                period_ms: 0.8 * target_ms + waits.0 + waits.1,
                cpu_ms: Some(0.1),
                gpu_ms: Some(0.8),
                idle_ms: waits.0,
                blocked_ms: waits.1,
                is_gpu_due: true,
            }
        });
        assert_eq!(machine.rate().to_bits(), rate.to_bits(), "{idle} {blocked}");
    }
}

#[test]
fn a_rate_most_images_do_not_reach_is_lowered_to_the_one_they_reach() {
    let mut machine = held();
    fed(&mut machine, 500, |_, _| FrameLoad {
        period_ms: 1.5,
        cpu_ms: Some(0.1),
        gpu_ms: Some(0.8),
        idle_ms: 0.1,
        blocked_ms: 0.6,
        is_gpu_due: true,
    });
    assert!(near(machine.rate(), 606.0), "{}", machine.rate());
}

#[test]
fn an_image_blocked_by_a_gpu_no_one_times_lowers_the_rate() {
    let mut machine = Machine::new();
    machine.is_gpu_timed = false;
    machine.run(10.0, |_| (0.8, 0.1));
    let rate = machine.rate();
    fed(&mut machine, 2_000, |_, _| FrameLoad {
        period_ms: 4.0,
        cpu_ms: Some(0.8),
        blocked_ms: 3.2,
        ..FrameLoad::default()
    });
    assert!(machine.rate() < rate / 2.0, "{} {rate}", machine.rate());
}
