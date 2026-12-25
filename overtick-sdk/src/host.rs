//! Host calls that need no [`crate::WorldView`], for code that outlives its borrow.

use overtick_types::RoomName;

use crate::wasm_abi::guest;

/// [`crate::WorldView::cpu_used`].
#[must_use]
pub fn cpu_used() -> f64 {
    guest::host_cpu_used()
}

/// [`crate::WorldView::has_terminal_connection`], but a blackbox recording does not see it.
#[must_use]
pub fn has_terminal_connection(from: RoomName, to: RoomName) -> bool {
    guest::host_has_terminal_connection(from, to)
}
