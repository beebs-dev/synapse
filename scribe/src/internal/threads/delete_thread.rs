use crate::client::DeleteThreadRequest;
use crate::common::AppState;
use crate::db::Database;
use anyhow::anyhow;
use axum::Json;
use axum::extract::Path;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;
use uuid::Uuid;

pub async fn delete_thread(
    State(state): State<AppState>,
    Path(thread_id): Path<Uuid>,
    Json(req): Json<Option<DeleteThreadRequest>>,
) -> impl IntoResponse {
    let thread = match state.db.get_thread(&thread_id).await {
        Ok(Some(thread)) => thread,
        Ok(None) => return response::not_found(anyhow!("Thread not found")),
        Err(e) => return response::error(e.context("Failed to retrieve thread")),
    };
    if thread.deleted_at.is_some() {
        return response::not_found(anyhow!("Thread already deleted"));
    }
    if let Err(e) = state
        .db
        .delete_thread(
            &thread_id,
            &req.map(|req| req.deleter_id).flatten().unwrap_or_default(),
        )
        .await
    {
        return response::error(e.context("Failed to delete thread"));
    }
    eprintln!("Thread {} deleted successfully", thread_id);
    StatusCode::NO_CONTENT.into_response()
}
