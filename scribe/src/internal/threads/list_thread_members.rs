use crate::{
    client::{ListThreadMembersParams, ListThreadMembersResponse, PaginationParams},
    common::AppState,
    db::Database,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use synapse_common::response;
use uuid::Uuid;

pub async fn list_thread_members(
    State(state): State<AppState>,
    Path(thread_id): Path<Uuid>,
    Query(params): Query<ListThreadMembersParams>,
) -> impl IntoResponse {
    let page = params.pagination.page.unwrap_or(1);
    let limit = params.pagination.limit.unwrap_or(1000).min(1000);
    match state
        .db
        .list_thread_members(&thread_id, page, limit, params.member_type)
        .await
    {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(e) => response::error(e.context("Failed to list thread members")),
    }
}
