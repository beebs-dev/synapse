use crate::internal::threads::invalidate_thread_members::invalidate_thread_members;
use crate::{common::AppState, db::Database};
use anyhow::{Context, anyhow};
use axum::{Json, extract::Path};
use axum::{extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;
use synapse_common::types::MemberReference;
use uuid::Uuid;

pub async fn add_thread_member(
    State(state): State<AppState>,
    Path((thread_id, member_id)): Path<(Uuid, Uuid)>,
    Json(member_ref): Json<MemberReference>,
) -> impl IntoResponse {
    let ref_id = match &member_ref {
        MemberReference::User(user_id) => *user_id,
        MemberReference::Group(group_id) => *group_id,
    };
    if ref_id != member_id {
        return response::bad_request(anyhow!("Member ID in path does not match ID in body"));
    }
    if let Err(e) = state.db.create_thread_member(&thread_id, member_ref).await {
        return response::error(e.context("Failed to add thread member"));
    }
    invalidate_thread_members(state, thread_id);
    (StatusCode::OK, axum::Json(())).into_response()
}
