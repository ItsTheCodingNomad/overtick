use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use overtick_engine::CpuDeadline;

use crate::memory::check_limits;

const CHECK_EVERY: Duration = Duration::from_millis(5);

thread_local! {
    static PENDING: RefCell<Arc<AtomicBool>> = RefCell::default();
    static DEADLINE: Cell<Option<CpuDeadline>> = const { Cell::new(None) };
}

/// Terminates the isolate running on this thread once it used `cpu_ms`, or after `wall_ms`, or
/// when it holds too much memory.
pub(crate) struct Watchdog {
    stop: mpsc::Sender<()>,
    thread: thread::JoinHandle<()>,
}

impl Watchdog {
    pub(crate) fn start(isolate: v8::IsolateHandle, cpu_ms: u64, wall_ms: u64) -> Self {
        DEADLINE.set(Some(CpuDeadline::start(cpu_ms, wall_ms)));
        let pending = Arc::new(AtomicBool::new(false));
        PENDING.set(Arc::clone(&pending));
        let (stop, stopped) = mpsc::channel();
        let thread = thread::spawn(move || {
            while stopped.recv_timeout(CHECK_EVERY) == Err(RecvTimeoutError::Timeout) {
                // V8 runs interrupts until none is left, so a check slower than `CHECK_EVERY`
                // would never let the bot go on.
                if !pending.swap(true, Ordering::Relaxed) {
                    isolate.request_interrupt(check_limits, std::ptr::null_mut());
                }
            }
        });
        Self { stop, thread }
    }

    pub(crate) fn cancel(self) {
        DEADLINE.set(None);
        drop(self.stop);
        let _ = self.thread.join();
    }
}

pub(crate) fn deadline_passed() -> bool {
    DEADLINE.get().is_some_and(|deadline| deadline.passed())
}

pub(crate) fn check_done() {
    PENDING.with_borrow(|pending| pending.store(false, Ordering::Relaxed));
}
