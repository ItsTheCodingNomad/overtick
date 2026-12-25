use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

/// Lets the allocation in flight finish: V8 aborts the process if it still does not fit.
const UNWIND_HEADROOM_BYTES: usize = 4 << 30;

// V8 calls back on the isolate's own thread; its `data` pointer would need `unsafe` to read.
thread_local! {
    static RUNNING: RefCell<Option<v8::IsolateHandle>> = const { RefCell::new(None) };
    static EXHAUSTED: Cell<bool> = const { Cell::new(false) };
}

/// While alive, an isolate reaching its heap limit is terminated instead of aborting the process.
pub(crate) struct HeapGuard;

impl HeapGuard {
    pub(crate) fn enter(isolate: &v8::Isolate) -> Self {
        EXHAUSTED.set(false);
        RUNNING.set(Some(isolate.thread_safe_handle()));
        Self
    }

    pub(crate) fn exhausted(&self) -> bool {
        EXHAUSTED.get()
    }
}

impl Drop for HeapGuard {
    fn drop(&mut self) {
        RUNNING.set(None);
    }
}

pub(crate) fn terminate_running() {
    RUNNING.with_borrow(|running| {
        if let Some(isolate) = running {
            isolate.terminate_execution();
        }
    });
}

pub(crate) extern "C" fn near_heap_limit(
    _data: *mut c_void,
    current_limit: usize,
    _initial_limit: usize,
) -> usize {
    EXHAUSTED.set(true);
    terminate_running();
    current_limit.saturating_add(UNWIND_HEADROOM_BYTES)
}
