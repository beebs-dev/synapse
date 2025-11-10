use crate::client::{DEFAULT_SEARCH_LIMIT, SearchOptions};
use crate::common::AppState;
use crate::db::Database;
use axum::Json;
use axum::extract::Query;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;

pub async fn search_messages(
    State(state): State<AppState>,
    Query(opts): Query<SearchOptions>,
) -> impl IntoResponse {
    match state
        .db
        .search_messages(
            &opts.query,
            opts.page.unwrap_or(1),
            opts.limit.unwrap_or(DEFAULT_SEARCH_LIMIT).min(1000),
            opts.positional_awareness.unwrap_or(false),
        )
        .await
    {
        Ok(result) => (StatusCode::OK, Json(result)).into_response(),
        Err(e) => response::error(e.context("Failed to search messages")),
    }
}
