use crate::{client::PaginationParams, common::AppState, db::Database};
use axum::extract::Path;
use axum::{Json, extract::Query, extract::State, http::StatusCode, response::IntoResponse};
use synapse_common::response;
use uuid::Uuid;

pub async fn list_messages(
    State(state): State<AppState>,
    Path(thread_id): Path<Uuid>,
    Query(pagination): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = pagination.page.unwrap_or(1);
    let limit = pagination.limit.unwrap_or(1000).min(1000);
    let resp = match state.db.list_thread_messages(&thread_id, page, limit).await {
        Ok(messages) => messages,
        Err(e) => return response::error(e.context("Failed to list messages")),
    };
    println!("Listed {} messages", resp.items.len());
    (StatusCode::OK, Json(resp)).into_response()
}
