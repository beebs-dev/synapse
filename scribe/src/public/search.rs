use crate::client::{DEFAULT_SEARCH_LIMIT, SearchOptions};
use crate::common::AppState;
use crate::db::Database;
use axum::Json;
use axum::extract::Query;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::rbac::UserId;
use synapse_common::response;

pub async fn search_messages(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Query(opts): Query<SearchOptions>,
) -> impl IntoResponse {
    let result = match state
        .db
        .search_messages_visible_to(
            &user_id,
            &opts.query,
            opts.page.unwrap_or(1),
            opts.limit.unwrap_or(DEFAULT_SEARCH_LIMIT),
            opts.positional_awareness.unwrap_or(false),
        )
        .await
    {
        Ok(result) => result,
        Err(e) => return response::error(e.context("Failed to search messages")),
    };
    (StatusCode::OK, Json(result)).into_response()
}
