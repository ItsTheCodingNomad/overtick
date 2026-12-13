#![forbid(unsafe_code)]

pub mod diff;
pub mod http;
pub mod hub;
pub mod persistence;
pub mod runtime;

use std::{net::SocketAddr, time::Duration};

use tokio::net::TcpListener;

pub use crate::{
    diff::{RoomDiffTracker, compute_object_diff, serialize_room_objects},
    http::build_router,
    persistence::{StorageError, WorldStore},
    runtime::{SeatedBot, ServerConfig, ServerState},
};

/// Runs the HTTP/SockJS server and background simulation tick loop until Ctrl-C,
/// flushing a final atomic snapshot on shutdown.
pub async fn serve(
    state: ServerState,
    bind_addr: SocketAddr,
    tick_interval: Duration,
) -> Result<(), String> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("failed to bind {bind_addr}: {e}"))?;
    let app = build_router(state.clone());

    let tick_state = state.clone();
    let ticker = tokio::spawn(async move {
        let mut interval = tokio::time::interval(tick_interval);
        loop {
            interval.tick().await;
            tick_state.step_once();
        }
    });

    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .map_err(|e| format!("server error: {e}"))?;

    ticker.abort();
    state.flush_snapshot().map_err(|e| e.to_string())
}

/// Runs the HTTP/SockJS server without an internal tick loop (driven externally via
/// `ServerState::sync_world_snapshot`).
pub async fn serve_passive(state: ServerState, bind_addr: SocketAddr) -> Result<(), String> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|e| format!("failed to bind {bind_addr}: {e}"))?;
    let app = build_router(state);
    axum::serve(listener, app).await.map_err(|e| format!("server error: {e}"))
}
