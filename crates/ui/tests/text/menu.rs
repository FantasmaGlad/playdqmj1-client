use playdqmj1_engine::Settings;
use playdqmj1_engine::diagnostics::{CostConditions, CostTable, FrameCost, GpuReading, Reading};
use playdqmj1_ui::{EscMenu, FontAtlas, MenuLayout, MenuView, Painter};

use crate::reader::text;

fn costs(cpu_ms: Reading, gpu_ms: Reading) -> CostTable {
    let mut costs = CostTable::default();
    for frame_index in 0..100 {
        let frame = FrameCost {
            frame_index,
            dt_ms: 20.0,
            cpu_ms,
            gpu: GpuReading {
                ms: gpu_ms,
                sample: frame_index,
            },
        };
        costs.record(Settings::default(), CostConditions::default(), frame);
    }
    costs
}

fn menu(costs: &CostTable) -> String {
    let view = MenuView {
        settings: Settings::default(),
        costs,
        cpu_scope: "tick_frame",
        rom: None,
        model: None,
        music: None,
    };
    let mut painter = Painter::new(FontAtlas::embedded());
    let layout = MenuLayout::for_surface((1_280, 720));
    EscMenu::default().draw(&mut painter, view, &layout);
    text(painter.quads())
}

#[test]
fn a_cost_the_clock_did_not_see_is_never_shown_as_zero() {
    let unseen = Err("below_clock_resolution");
    let shown = menu(&costs(unseen, unseen));
    assert!(!shown.contains("0.00"), "{shown}");
    assert!(shown.contains("n/a\nn/a"), "{shown}");
    for note in ["CPU: below clock resolution", "GPU: below clock resolution"] {
        assert!(shown.contains(note), "{note} missing from {shown}");
    }
    let shown = menu(&costs(Ok(0.004), Err("unsupported")));
    assert!(shown.contains("<0.01\nn/a"), "{shown}");
    assert!(shown.contains("CPU: tick frame\nGPU: unsupported"));
}
