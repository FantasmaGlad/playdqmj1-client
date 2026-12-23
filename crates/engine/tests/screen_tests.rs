use playdqmj1_engine::diagnostics::cause;
use playdqmj1_engine::{
    AutoResolution, FrameLoad, Scale, ScreenRate, Settings, longest_work_ms, target_ms,
};

const SCREEN_MS: f32 = 1_000.0 / 60.0;

#[test]
fn the_screen_rate_is_the_shortest_steady_interval() {
    let mut rate = ScreenRate::default();
    assert_eq!(rate.hertz(), Err(cause::PENDING));
    let follow = |rate: &mut ScreenRate, ms: f32, count: u32| {
        for index in 0..count {
            let jitter = if index % 2 == 0 { 0.2 } else { -0.2 };
            rate.follow(
                if index % 9 == 4 {
                    ms * 2.0
                } else {
                    ms + jitter
                },
                Some(1.0),
            );
        }
    };
    let near = |rate: &ScreenRate| rate.hertz().is_ok_and(|hz| (hz - 100.0).abs() < 3.0);
    follow(&mut rate, 10.0, 62);
    assert!(near(&rate), "{rate:?}");
    follow(&mut rate, 20.0, 310);
    for broken in [f32::NAN, 0.0, -1.0, f32::INFINITY, 0.2] {
        rate.follow(broken, Some(1.0));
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
            rate.follow(ms, Some(1.0));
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

struct Page {
    rate: ScreenRate,
    auto: AutoResolution,
    refresh_ms: f32,
    is_gpu_read: bool,
    clock_ms: f32,
    late_ms: f32,
}

impl Page {
    fn new(refresh_ms: f32) -> Self {
        Self {
            rate: ScreenRate::default(),
            auto: AutoResolution::default(),
            refresh_ms,
            is_gpu_read: true,
            clock_ms: 0.0,
            late_ms: 0.0,
        }
    }

    fn run(&mut self, seconds: f32, cpu_ms: f32, whole_gpu_ms: f32) {
        let end = self.clock_ms + seconds * 1_000.0;
        self.late_ms = 0.0;
        while self.clock_ms < end {
            let gpu_ms = whole_gpu_ms * self.auto.scale().pixels();
            let period_ms = (cpu_ms.max(gpu_ms) / self.refresh_ms).ceil() * self.refresh_ms;
            let gpu = if self.is_gpu_read {
                Ok(gpu_ms)
            } else {
                Err(cause::UNSUPPORTED)
            };
            self.rate
                .follow(period_ms, longest_work_ms(Ok(cpu_ms), gpu));
            let auto = target_ms(Settings::default(), true, self.rate.hertz());
            let load = FrameLoad {
                period_ms,
                cpu_ms: Some(cpu_ms),
                gpu_ms: gpu.ok(),
                ..FrameLoad::default()
            };
            if let Ok(target_ms) = auto {
                self.auto.observe(target_ms, load);
            }
            self.clock_ms += period_ms;
            if period_ms > self.refresh_ms * 1.5 {
                self.late_ms += period_ms;
            }
        }
    }

    fn hertz(&self) -> Result<f32, &'static str> {
        self.rate.hertz().map(f32::round)
    }
}

#[test]
fn a_long_slowness_is_never_taken_for_a_slow_screen() {
    for slow_seconds in [0.0, 20.0, 60.0, 600.0] {
        let mut page = Page::new(SCREEN_MS);
        page.run(5.0, 3.0, 1.0);
        page.run(55.0, 3.0, 18.0);
        page.run(slow_seconds, 22.0, 18.0);
        assert_eq!(page.hertz(), Ok(60.0), "{slow_seconds}");
        page.run(5.0, 3.0, 18.0);
        page.run(200.0, 3.0, 18.0);
        assert_eq!(page.auto.scale(), Scale::ThreeQuarters, "{slow_seconds}");
        assert_eq!(page.late_ms, 0.0, "{slow_seconds}");
    }
}

#[test]
fn a_page_opened_under_a_heavy_load_lowers_the_resolution_then_knows_its_screen() {
    let mut page = Page::new(SCREEN_MS);
    page.run(0.9, 3.0, 18.0);
    assert_eq!(page.hertz(), Err(cause::PENDING));
    page.run(5.0, 3.0, 18.0);
    assert_eq!(page.auto.scale(), Scale::ThreeQuarters);
    assert_eq!(page.hertz(), Ok(60.0));
}

#[test]
fn a_screen_of_30_hertz_is_learned_whatever_the_card_can_do() {
    for whole_gpu_ms in [2.0, 18.0, 24.0] {
        let mut page = Page::new(1_000.0 / 30.0);
        page.run(60.0, 3.0, whole_gpu_ms);
        assert_eq!(page.hertz(), Ok(30.0), "{whole_gpu_ms}");
        assert_eq!(page.auto.scale(), Scale::Whole, "{whole_gpu_ms}");
    }
    let mut moved = Page::new(SCREEN_MS / 2.0);
    moved.run(5.0, 3.0, 2.0);
    assert_eq!(moved.hertz(), Ok(120.0));
    moved.refresh_ms = 1_000.0 / 30.0;
    moved.run(60.0, 3.0, 2.0);
    assert_eq!(moved.hertz(), Ok(30.0));
}

#[test]
fn nothing_is_concluded_without_the_time_of_the_card() {
    let mut page = Page::new(1_000.0 / 30.0);
    page.is_gpu_read = false;
    page.run(120.0, 3.0, 2.0);
    assert_eq!(page.hertz(), Err(cause::PENDING));
    page.is_gpu_read = true;
    page.run(60.0, 3.0, 2.0);
    assert_eq!(page.hertz(), Ok(30.0));
    page.is_gpu_read = false;
    page.refresh_ms = 1_000.0 / 60.0;
    page.run(3.0, 3.0, 2.0);
    assert_eq!(page.hertz(), Ok(60.0));
    page.refresh_ms = 1_000.0 / 30.0;
    page.run(120.0, 3.0, 2.0);
    assert_eq!(page.hertz(), Ok(60.0));
}

#[test]
fn a_slow_opening_whose_cause_is_not_measured_teaches_no_slow_screen() {
    let mut rate = ScreenRate::default();
    let mut follow = |ms: f32, seconds: f32| {
        for _ in 0..(seconds * 1_000.0 / ms) as u32 {
            rate.follow(ms, Some(14.0));
        }
        rate.hertz().map(f32::round)
    };
    assert_eq!(follow(SCREEN_MS * 2.0, 20.0), Err(cause::PENDING));
    assert_eq!(follow(SCREEN_MS, 1.0), Ok(60.0));
    assert_eq!(follow(SCREEN_MS * 2.0, 60.0), Ok(30.0));
}

const READING: usize = 31;
const LONG_ENOUGH: usize = 40;

fn screen_of_60_hertz() -> ScreenRate {
    let mut rate = ScreenRate::default();
    for _ in 0..READING {
        rate.follow(SCREEN_MS, Some(1.0));
    }
    assert_eq!(rate.hertz().map(f32::round), Ok(60.0));
    rate
}

#[test]
fn a_heavy_work_starts_the_wait_for_a_slower_screen_again() {
    let mut rate = screen_of_60_hertz();
    let mut read = |work_ms: f32, readings: usize| {
        for _ in 0..readings * READING {
            rate.follow(SCREEN_MS * 2.0, Some(work_ms));
        }
        rate.hertz().map(f32::round)
    };
    assert_eq!(read(1.0, LONG_ENOUGH - 1), Ok(60.0));
    assert_eq!(read(30.0, 1), Ok(60.0));
    assert_eq!(read(1.0, LONG_ENOUGH - 1), Ok(60.0));
    assert_eq!(read(1.0, 1), Ok(30.0));
}

#[test]
fn the_work_measured_before_a_pause_says_nothing_of_the_images_after_it() {
    let mut rate = screen_of_60_hertz();
    for _ in 0..LONG_ENOUGH * 2 {
        for _ in 0..READING - 1 {
            rate.follow(SCREEN_MS * 2.0, Some(1.0));
        }
        rate.follow(1_000.0, Some(1.0));
        for _ in 0..READING {
            rate.follow(SCREEN_MS * 2.0, None);
        }
    }
    assert_eq!(rate.hertz().map(f32::round), Ok(60.0));
}
