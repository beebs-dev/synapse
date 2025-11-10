use crate::internal::threads::invalidate_thread_members::invalidate_thread_members;
use crate::{common::AppState, db::Database};
use axum::extract::Path;
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::rbac::UserId;
use synapse_common::response;
use uuid::Uuid;

pub async fn remove_thread_member(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path((thread_id, member_id)): Path<(Uuid, Uuid)>,
) -> impl IntoResponse {
    match state.db.is_thread_visible_to(&thread_id, &user_id).await {
        Ok(true) => { /* proceed */ }
        Ok(false) => return response::forbidden(anyhow::anyhow!("Thread not visible to user")),
        Err(e) => {
            return response::error(e.context("Failed to verify thread visibility"));
        }
    }
    if let Err(e) = state.db.remove_thread_member(&thread_id, &member_id).await {
        return response::error(e.context("Failed to remove thread member"));
    }
    invalidate_thread_members(state, thread_id);
    (StatusCode::OK, axum::Json(())).into_response()
}
