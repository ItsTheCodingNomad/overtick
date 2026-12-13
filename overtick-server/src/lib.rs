#![forbid(unsafe_code)]

pub mod diff;
pub mod gzip;
pub mod http;
pub mod hub;
pub mod persistence;
pub mod runtime;

use std::{net::SocketAddr, time::Duration};

use compio::net::TcpListener;

pub use crate::{
    diff::{RoomDiffTracker, compute_object_diff, serialize_room_objects},
    http::build_router,
    persistence::{StorageError, WorldStore},
    runtime::{SeatedBot, ServerConfig, ServerError, ServerState},
};

/// Runs the HTTP/SockJS server and background simulation tick loop until Ctrl-C,
/// flushing a final atomic snapshot on shutdown.
pub async fn serve(
    state: ServerState,
    bind_addr: SocketAddr,
    tick_interval: Duration,
) -> Result<(), ServerError> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|source| ServerError::Bind { addr: bind_addr, source })?;
    let app = build_router(state.clone());

    let tick_state = state.clone();
    let ticker = compio::runtime::spawn(async move {
        let mut interval = compio::time::interval(tick_interval);
        loop {
            interval.tick().await;
            tick_state.step_once();
        }
    });

    let shutdown = async {
        let _ = compio::signal::ctrl_c().await;
    };

    cyper_axum::serve(listener, app).with_graceful_shutdown(shutdown).await?;

    ticker.cancel().await;
    state.flush_snapshot()?;
    Ok(())
}

/// Runs the HTTP/SockJS server without an internal tick loop (driven externally via
/// `ServerState::sync_world_snapshot`).
pub async fn serve_passive(state: ServerState, bind_addr: SocketAddr) -> Result<(), ServerError> {
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|source| ServerError::Bind { addr: bind_addr, source })?;
    let app = build_router(state);
    cyper_axum::serve(listener, app).await?;
    Ok(())
}
