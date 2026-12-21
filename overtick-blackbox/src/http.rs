use std::{net::SocketAddr, str::FromStr};

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use compio::net::TcpListener;
use overtick_types::RoomName;
use serde::Deserialize;

use crate::{BlackboxError, schema::QueryFilter, store::Store};

#[derive(Debug, Deserialize)]
struct SliceParams {
    from: u32,
    to: u32,
}

pub async fn serve(
    store: Store,
    bind: SocketAddr,
    shutdown: impl std::future::Future<Output = ()> + 'static,
) -> Result<(), BlackboxError> {
    let listener = TcpListener::bind(bind).await?;
    let app = Router::new()
        .route("/health", get(health))
        .route("/index", get(index))
        .route("/slice", get(slice))
        .route("/terrain/{room}", get(terrain))
        .with_state(store);
    cyper_axum::serve(listener, app).with_graceful_shutdown(shutdown).await?;
    Ok(())
}

async fn health(State(store): State<Store>) -> impl IntoResponse {
    let st = store.stats();
    let body = serde_json::json!({
        "ok": true,
        "totalTicks": st.total_ticks,
        "bufferedTicks": st.buffered_ticks,
        "lastTick": st.last_tick,
        "lastKeyframe": st.last_keyframe,
        "flushedFiles": st.flushed_files,
    });
    ([(header::CONTENT_TYPE, "application/json")], body.to_string())
}

async fn index(
    State(store): State<Store>,
    Query(mut filter): Query<QueryFilter>,
) -> impl IntoResponse {
    filter.limit = filter.limit.or(Some(500));
    match store.query_index(filter).await {
        Ok(rows) => {
            let body = serde_json::to_string(&rows).unwrap_or_else(|_| "[]".into());
            (StatusCode::OK, [(header::CONTENT_TYPE, "application/json")], body).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn slice(State(store): State<Store>, Query(q): Query<SliceParams>) -> impl IntoResponse {
    if q.from > q.to {
        return (StatusCode::BAD_REQUEST, "from must be <= to").into_response();
    }
    match store.slice_parquet(q.from, q.to).await {
        Ok(bytes) => {
            (StatusCode::OK, [(header::CONTENT_TYPE, "application/vnd.apache.parquet")], bytes)
                .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn terrain(State(store): State<Store>, Path(room): Path<String>) -> impl IntoResponse {
    if RoomName::from_str(&room).is_err() {
        return (StatusCode::BAD_REQUEST, "invalid room name").into_response();
    }
    match store.load_terrain(room).await {
        Ok(Some(text)) => (StatusCode::OK, text).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, "terrain not cached").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}
