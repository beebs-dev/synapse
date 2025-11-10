use anyhow::anyhow;
use axum::{
    Json,
    extract::{Path, Query, State},
    response::IntoResponse,
};
use reqwest::StatusCode;
use synapse_common::response;
use synapse_scribe::client::PaginationParams;
use uuid::Uuid;

use crate::{client::Agent, common::AppState, db::Database};

pub async fn lookup_agent(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> impl IntoResponse {
    match state.db.lookup_agent(&name).await {
        Ok(agent) => (StatusCode::OK, Json(agent)).into_response(),
        Err(e) => response::error(e.context("Failed to lookup agent")),
    }
}

pub async fn get_agent(State(state): State<AppState>, Path(id): Path<Uuid>) -> impl IntoResponse {
    match state.db.get_agent(&id).await {
        Ok(Some(agent)) => (StatusCode::OK, Json(agent)).into_response(),
        Ok(None) => response::not_found(anyhow!("Agent not found")),
        Err(e) => response::error(e.context("Failed to get agent")),
    }
}

pub async fn list_agents(
    State(state): State<AppState>,
    Query(req): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = req.page.unwrap_or(1);
    let limit = req.limit.unwrap_or(1000).min(1000);
    match state.db.list_agents(page, limit).await {
        Ok(resp) => (StatusCode::OK, Json(resp)).into_response(),
        Err(e) => response::error(e.context("Failed to list agents")),
    }
}

pub async fn create_agent(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(agent): Json<Agent>,
) -> impl IntoResponse {
    if id != agent.id {
        return response::bad_request(anyhow!("Agent ID in path does not match ID in body"));
    }
    match state.db.create_agent(&agent).await {
        Ok(agent) => (StatusCode::OK, Json(agent)).into_response(),
        Err(e) => response::error(e.context("Failed to create agent")),
    }
}

pub async fn delete_agent(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    match state.db.delete_agent(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => response::error(e.context("Failed to delete agent")),
    }
}
