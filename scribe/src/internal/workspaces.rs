use crate::{
    client::{
        CreateWorkspaceRequest, DeleteWorkspaceRequest, IsUserInWorkspaceResponse,
        PaginationParams, WorkspaceMember,
    },
    common::AppState,
    db::Database,
};
use anyhow::anyhow;
use axum::{
    Json,
    extract::{Path, Query, State},
    response::IntoResponse,
};
use reqwest::StatusCode;
use synapse_common::response;
use synapse_scribe::client::{IsUserInWorkspacesRequest, ListUserWorkspaceIDs};
use uuid::Uuid;

pub async fn list_workspace_members(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(pagination): Query<PaginationParams>,
) -> impl IntoResponse {
    match state
        .db
        .list_workspace_members(
            &workspace_id,
            pagination.page.unwrap_or(1),
            pagination.limit.unwrap_or(1000).min(1000),
        )
        .await
    {
        Ok(members) => (StatusCode::OK, Json(members)).into_response(),
        Err(e) => response::error(e.context("Failed to list workspace members")),
    }
}

pub async fn lookup_workspace(
    State(state): State<AppState>,
    Path(workspace_name): Path<String>,
) -> impl IntoResponse {
    match state.db.lookup_workspace(&workspace_name).await {
        Ok(Some(workspace_id)) => {
            (StatusCode::OK, workspace_id.as_bytes().to_vec()).into_response()
        }
        Ok(None) => response::not_found(anyhow!("Workspace not found")),
        Err(e) => response::error(e.context("Failed to lookup workspace")),
    }
}

pub async fn create_workspace(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<CreateWorkspaceRequest>,
) -> impl IntoResponse {
    if workspace_id != req.workspace.id {
        return response::bad_request(anyhow!("Workspace ID in path does not match ID in body"));
    }
    match state
        .db
        .create_workspace(&req.workspace, &req.source_storage, &req.thumbnail_storage)
        .await
    {
        Ok(workspace) => (StatusCode::OK, Json(workspace)).into_response(),
        Err(e) => response::error(e.context("Failed to create workspace")),
    }
}

pub async fn delete_workspace(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<Option<DeleteWorkspaceRequest>>,
) -> impl IntoResponse {
    match state
        .db
        .delete_workspace(
            &workspace_id,
            &req.as_ref()
                .map(|r| r.deleter_id)
                .flatten()
                .unwrap_or_default(),
        )
        .await
    {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to delete workspace")),
    }
}

pub async fn is_user_in_workspace(
    State(state): State<AppState>,
    Path((workspace_id, member_id)): Path<(Uuid, Uuid)>,
) -> impl IntoResponse {
    match state
        .db
        .is_user_in_workspace(&workspace_id, &member_id)
        .await
    {
        Ok(is_member) => (
            StatusCode::OK,
            Json(IsUserInWorkspaceResponse { is_member }),
        )
            .into_response(),
        Err(e) => response::error(e.context("Failed to check user membership in workspace")),
    }
}

pub async fn add_workspace_member(
    State(state): State<AppState>,
    Path((workspace_id, member_id)): Path<(Uuid, Uuid)>,
    Json(member): Json<WorkspaceMember>,
) -> impl IntoResponse {
    if member_id != member.member_id {
        return response::bad_request(anyhow!("Member ID in path does not match ID in body"));
    }
    match state.db.add_workspace_member(&workspace_id, &member).await {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to add workspace member")),
    }
}

pub async fn remove_workspace_member(
    State(state): State<AppState>,
    Path((workspace_id, member_id)): Path<(Uuid, Uuid)>,
) -> impl IntoResponse {
    match state
        .db
        .remove_workspace_member(&workspace_id, &member_id)
        .await
    {
        Ok(()) => (StatusCode::NO_CONTENT, ()).into_response(),
        Err(e) => response::error(e.context("Failed to remove workspace member")),
    }
}

pub async fn list_workspaces(
    State(state): State<AppState>,
    Query(pagination): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = pagination.page.unwrap_or(1);
    let limit = pagination.limit.unwrap_or(1000).min(1000);
    match state.db.list_workspaces(page, limit).await {
        Ok(workspaces) => (StatusCode::OK, Json(workspaces)).into_response(),
        Err(e) => response::error(e.context("Failed to list workspaces")),
    }
}

pub async fn get_workspace(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.get_workspace(&workspace_id).await {
        Ok(Some(workspace)) => (StatusCode::OK, Json(workspace)).into_response(),
        Ok(None) => response::not_found(anyhow!("Workspace not found")),
        Err(e) => response::error(e.context("Failed to get workspace")),
    }
}

pub async fn get_workspace_by_name(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match state.db.get_workspace_by_name(&name).await {
        Ok(Some(workspace)) => (StatusCode::OK, Json(workspace)).into_response(),
        Ok(None) => response::not_found(anyhow!("Workspace not found")),
        Err(e) => response::error(e.context("Failed to get workspace by name")),
    }
}

pub async fn get_workspace_thumbnail_storage(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
) -> impl IntoResponse {
    match state
        .db
        .get_workspace_thumbnail_storage(&workspace_id)
        .await
    {
        Ok(Some(storage)) => (StatusCode::OK, Json(storage)).into_response(),
        Ok(None) => response::not_found(anyhow!("Workspace thumbnail storage not found")),
        Err(e) => response::error(e.context("Failed to get workspace thumbnail storage")),
    }
}

pub async fn get_workspace_sources_storage(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.get_workspace_sources_storage(&workspace_id).await {
        Ok(Some(storage)) => (StatusCode::OK, Json(storage)).into_response(),
        Ok(None) => response::not_found(anyhow!("Workspace sources storage not found")),
        Err(e) => response::error(e.context("Failed to get workspace sources storage")),
    }
}

pub async fn get_workspace_storage(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.get_workspace_storage(&workspace_id).await {
        Ok(Some(storage)) => (StatusCode::OK, Json(storage)).into_response(),
        Ok(None) => response::not_found(anyhow!("Workspace storage not found")),
        Err(e) => response::error(e.context("Failed to get workspace storage")),
    }
}

pub async fn lookup_workspaces(
    State(state): State<AppState>,
    Json(workspace_ids): Json<Vec<Uuid>>,
) -> impl IntoResponse {
    match state.db.lookup_workspaces(&workspace_ids).await {
        Ok(workspaces) => (StatusCode::OK, Json(workspaces)).into_response(),
        Err(e) => response::error(e.context("Failed to lookup workspaces")),
    }
}

pub async fn list_user_workspace_ids(
    State(state): State<AppState>,
    Query(params): Query<ListUserWorkspaceIDs>,
) -> impl IntoResponse {
    match state.db.list_user_workspace_ids(&params.user_id).await {
        Ok(ids) => (StatusCode::OK, Json(ids)).into_response(),
        Err(e) => response::error(e.context("Failed to lookup workspaces")),
    }
}

pub async fn is_user_in_workspaces(
    State(state): State<AppState>,
    Json(req): Json<IsUserInWorkspacesRequest>,
) -> impl IntoResponse {
    match state.db.list_user_workspace_ids(&req.user_id).await {
        Ok(ids) => {
            for workspace_id in &req.workspace_ids {
                if !ids.contains(workspace_id) {
                    return (
                        StatusCode::OK,
                        Json(IsUserInWorkspaceResponse { is_member: false }),
                    )
                        .into_response();
                }
            }
            (
                StatusCode::OK,
                Json(IsUserInWorkspaceResponse { is_member: true }),
            )
                .into_response()
        }
        Err(e) => response::error(e.context("Failed to lookup workspaces")),
    }
}
