#![forbid(unsafe_code)]

pub mod auth;
mod badge;
pub mod diff;
pub mod gzip;
mod history;
mod history_archive;
pub mod http;
mod http_extra;
mod http_game;
pub mod hub;
mod map_tiles;
pub mod persistence;
pub mod runtime;
mod steam;

use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use compio::net::TcpListener;
pub use overtick_runtime_v8::JsModule;

pub use crate::{
    diff::{RoomDiffTracker, compute_object_diff, serialize_room_objects},
    history_archive::HistoryConfig,
    http::build_router,
    persistence::{StorageError, WorldStore},
    runtime::{
        MemoryEdit, PlayerSummary, SeatedBot, ServerConfig, ServerError, ServerState, WasmDigest,
    },
    steam::SteamConfig,
};

/// Runs the HTTP/SockJS server and background simulation tick thread until Ctrl-C or SIGTERM,
/// keeping the single-threaded `compio` I/O loop unblocked during bot runs and snapshots.
pub async fn serve(
    state: ServerState,
    bind_addr: SocketAddr,
    tick_interval: Duration,
) -> Result<(), ServerError> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|source| ServerError::Bind { addr: bind_addr, source })?;
    let app = build_router(state.clone());

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let tick_state = state.clone();
    state.set_tick_interval(tick_interval);
    let tick_thread = std::thread::spawn(move || run_ticks(&tick_state, &stop_flag));

    cyper_axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;

    stop.store(true, Ordering::Relaxed);
    let _ = tick_thread.join();
    state.settle_memory_edits();
    let saved = state.flush_snapshot();
    state.finish_room_history();
    saved?;
    Ok(())
}

fn run_ticks(state: &ServerState, stop: &AtomicBool) {
    // Sleeping no longer than this lets a new interval, a pause or a stop take effect soon.
    const MAX_SLEEP: Duration = Duration::from_millis(250);
    let mut last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if let Some(wait) = state.frozen_for() {
            std::thread::sleep(wait);
            state.refresh_frozen();
            last = Instant::now();
            continue;
        }
        let interval = state.tick_interval();
        let left = interval.saturating_sub(last.elapsed());
        if !left.is_zero() {
            std::thread::sleep(left.min(MAX_SLEEP));
            continue;
        }
        state.step_once();
        // After a late or slow tick the next one starts at once, but missed ones are not made up.
        last += interval;
        last = Instant::now().checked_sub(interval).map_or(last, |i| i.max(last));
    }
}

/// Runs the HTTP/SockJS server without an internal tick loop (driven externally via
/// `ServerState::sync_world_snapshot`), flushing a final snapshot on Ctrl-C or SIGTERM.
pub async fn serve_passive(state: ServerState, bind_addr: SocketAddr) -> Result<(), ServerError> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|source| ServerError::Bind { addr: bind_addr, source })?;
    let app = build_router(state.clone());
    cyper_axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;
    state.flush_snapshot()?;
    Ok(())
}

/// Ctrl-C, or SIGTERM as `systemctl stop`, `docker stop` and `kill` send it.
async fn shutdown() {
    #[cfg(unix)]
    {
        let ctrl_c = std::pin::pin!(compio::signal::ctrl_c());
        let term = std::pin::pin!(compio::signal::unix::signal(libc::SIGTERM));
        let _ = futures_util::future::select(ctrl_c, term).await;
    }
    #[cfg(not(unix))]
    let _ = compio::signal::ctrl_c().await;
}
