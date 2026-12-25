#![forbid(unsafe_code)]

pub mod auth;
mod badge;
pub mod diff;
pub mod gzip;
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
    time::Duration,
};

use compio::net::TcpListener;
pub use overtick_runtime_v8::JsModule;

pub use crate::{
    diff::{RoomDiffTracker, compute_object_diff, serialize_room_objects},
    http::build_router,
    persistence::{StorageError, WorldStore},
    runtime::{MemoryEdit, SeatedBot, ServerConfig, ServerError, ServerState, WasmDigest},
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
    let tick_thread = std::thread::spawn(move || {
        hold_until_start(&tick_state, &stop_flag);
        let mut next_deadline = std::time::Instant::now() + tick_interval;
        while !stop_flag.load(Ordering::Relaxed) {
            let now = std::time::Instant::now();
            if next_deadline > now {
                std::thread::sleep(next_deadline - now);
            }
            if stop_flag.load(Ordering::Relaxed) {
                break;
            }
            tick_state.step_once();
            let after = std::time::Instant::now();
            next_deadline = (next_deadline + tick_interval).max(after);
        }
    });

    cyper_axum::serve(listener, app).with_graceful_shutdown(shutdown()).await?;

    stop.store(true, Ordering::Relaxed);
    let _ = tick_thread.join();
    state.flush_snapshot()?;
    Ok(())
}

fn hold_until_start(state: &ServerState, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed)
        && let Some(left) = state.time_to_start()
    {
        // The system clock may be set meanwhile, so it is read again every second.
        std::thread::sleep(left.min(Duration::from_secs(1)));
        state.refresh_frozen();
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
