use crate::common::AppState;
use crate::db::Database;
use axum::extract::Path;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;
use uuid::Uuid;

pub async fn get_thread(
    State(state): State<AppState>,
    Path(thread_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.get_thread(&thread_id).await {
        Ok(Some(thread)) => (StatusCode::OK, axum::Json(thread)).into_response(),
        Ok(None) => response::not_found(anyhow::anyhow!("Thread not found")),
        Err(e) => return response::error(e.context("Failed to retrieve thread")),
    }
}
