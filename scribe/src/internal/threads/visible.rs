use crate::client::IsThreadVisibleToRequest;
use crate::common::AppState;
use crate::db::Database;
use axum::extract::{Path, Query};
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;
use synapse_scribe::client::IsThreadVisibleToResponse;
use uuid::Uuid;

pub async fn is_thread_visible_to(
    State(state): State<AppState>,
    Path(thread_id): Path<Uuid>,
    Query(params): Query<IsThreadVisibleToRequest>,
) -> impl IntoResponse {
    match state
        .db
        .is_thread_visible_to(&thread_id, &params.user_id)
        .await
    {
        Ok(visible) => (
            StatusCode::OK,
            axum::Json(IsThreadVisibleToResponse { visible }),
        )
            .into_response(),
        Err(e) => response::error(e.context("Failed to check thread visibility")),
    }
}
