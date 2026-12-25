use std::{cell::Cell, panic::PanicHookInfo};

use overtick_sdk::{ScreepsBot, TickOut, WorldView, host};

thread_local! {
    static DECODE_FROM: Cell<f64> = const { Cell::new(-1.0) };
}

/// Flushes one memory write, queues another, panics, and saves a third from the hook.
#[derive(Default)]
pub struct PanicBot;

impl ScreepsBot for PanicBot {
    fn tick(&mut self, world: &WorldView<'_>, out: &mut TickOut<'_>) {
        let from = DECODE_FROM.get();
        assert!((0.0..=world.cpu_used()).contains(&from), "before_decode ran first");
        let _ = out.write_segment(1, "flushed");
        out.flush();
        let _ = out.write_segment(2, "queued");
        panic!("boom at {}", world.time());
    }

    fn on_panic(info: &PanicHookInfo<'_>, out: &mut TickOut<'_>) {
        out.log(&info.to_string());
        let _ = out.write_segment(3, "saved");
    }

    fn before_decode() {
        DECODE_FROM.set(host::cpu_used());
    }
}

overtick_sdk::export_bot!(PanicBot);
