use anyhow::anyhow;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use synapse_common::response;
use uuid::Uuid;

use crate::{
    client::{DeleteGroupRequest, Group, GroupMember, IsUserInGroupResponse, PaginationParams},
    common::AppState,
    db::Database,
};

pub async fn list_group_members(
    State(state): State<AppState>,
    Path(group_id): Path<Uuid>,
    Query(pagination): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = pagination.page.unwrap_or(1);
    let limit = pagination.limit.unwrap_or(1000).min(1000);
    match state.db.list_group_members(&group_id, page, limit).await {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(e) => response::error(e.context("Failed to list group members")),
    }
}

pub async fn create_group(
    State(state): State<AppState>,
    Path(group_id): Path<Uuid>,
    Json(group): Json<Group>,
) -> impl IntoResponse {
    if group_id != group.id {
        return response::bad_request(anyhow!("Group ID in path does not match ID in body"));
    }
    match state.db.create_group(&group).await {
        Ok(group) => (StatusCode::OK, Json(group)).into_response(),
        Err(e) => response::error(e.context("Failed to create group")),
    }
}

pub async fn delete_group(
    State(state): State<AppState>,
    Path(group_id): Path<Uuid>,
    Json(req): Json<Option<DeleteGroupRequest>>,
) -> impl IntoResponse {
    match state
        .db
        .delete_group(
            &group_id,
            req.as_ref().map(|r| r.deleter_id).flatten().as_ref(),
        )
        .await
    {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to delete group")),
    }
}

pub async fn is_user_in_group(
    State(state): State<AppState>,
    Path((group_id, user_id)): Path<(Uuid, Uuid)>,
) -> impl IntoResponse {
    match state.db.is_user_in_group(&group_id, &user_id).await {
        Ok(is_member) => {
            (StatusCode::OK, Json(IsUserInGroupResponse { is_member })).into_response()
        }
        Err(e) => response::error(e.context("Failed to check if user is in group")),
    }
}

pub async fn add_group_member(
    State(state): State<AppState>,
    Path((group_id, user_id)): Path<(Uuid, Uuid)>,
    Json(member): Json<GroupMember>,
) -> impl IntoResponse {
    if user_id != member.user_id {
        return response::bad_request(anyhow!("User ID in path does not match user ID in body"));
    }
    match state
        .db
        .add_group_member(&group_id, &user_id, member.role)
        .await
    {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to add group member")),
    }
}

pub async fn remove_group_member(
    State(state): State<AppState>,
    Path((group_id, user_id)): Path<(Uuid, Uuid)>,
) -> impl IntoResponse {
    match state.db.remove_group_member(&group_id, &user_id).await {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to remove group member")),
    }
}

pub async fn lookup_group(
    State(state): State<AppState>,
    Path(group_name): Path<String>,
) -> impl IntoResponse {
    match state.db.lookup_group(&group_name).await {
        Ok(Some(group_id)) => (StatusCode::OK, group_id.as_bytes().to_vec()).into_response(),
        Ok(None) => response::not_found(anyhow!("Group not found")),
        Err(e) => response::error(e.context("Failed to lookup group")),
    }
}

pub async fn list_groups(
    State(state): State<AppState>,
    Query(pagination): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = pagination.page.unwrap_or(1);
    let limit = pagination.limit.unwrap_or(1000).min(1000);
    match state.db.list_groups(page, limit).await {
        Ok(groups) => (StatusCode::OK, Json(groups)).into_response(),
        Err(e) => response::error(e.context("Failed to list groups")),
    }
}

pub async fn get_group(
    State(state): State<AppState>,
    Path(group_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.get_group(&group_id).await {
        Ok(Some(group)) => (StatusCode::OK, Json(group)).into_response(),
        Ok(None) => response::not_found(anyhow!("Group not found")),
        Err(e) => response::error(e.context("Failed to get group")),
    }
}

pub async fn get_group_by_name(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match state.db.get_group_by_name(&name).await {
        Ok(Some(group)) => (StatusCode::OK, Json(group)).into_response(),
        Ok(None) => response::not_found(anyhow!("Group not found")),
        Err(e) => response::error(e.context("Failed to get group by name")),
    }
}
