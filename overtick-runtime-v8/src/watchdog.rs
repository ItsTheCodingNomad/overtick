use std::{
    cell::Cell,
    ffi::c_void,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use overtick_engine::CpuDeadline;

use crate::heap::terminate_running;

const CHECK_EVERY: Duration = Duration::from_millis(5);

thread_local! {
    static DEADLINE: Cell<Option<CpuDeadline>> = const { Cell::new(None) };
}

/// Terminates the isolate running on this thread once it used `cpu_ms`, or after `wall_ms`.
pub(crate) struct Watchdog {
    stop: mpsc::Sender<()>,
    thread: thread::JoinHandle<()>,
}

impl Watchdog {
    pub(crate) fn start(isolate: v8::IsolateHandle, cpu_ms: u64, wall_ms: u64) -> Self {
        DEADLINE.set(Some(CpuDeadline::start(cpu_ms, wall_ms)));
        let (stop, stopped) = mpsc::channel();
        let thread = thread::spawn(move || {
            // One thread cannot use CPU faster than the wall clock runs.
            let mut wait = Duration::from_millis(cpu_ms.min(wall_ms));
            while stopped.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
                isolate.request_interrupt(check_deadline, std::ptr::null_mut());
                wait = CHECK_EVERY;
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

/// Runs on the isolate's own thread, the only one that can read its CPU time.
extern "C" fn check_deadline(_isolate: v8::UnsafeRawIsolatePtr, _data: *mut c_void) {
    if DEADLINE.get().is_some_and(|deadline| deadline.passed()) {
        terminate_running();
    }
}
