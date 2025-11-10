use crate::{client::PaginationParams, common::AppState, db::Database};
use axum::{Json, extract::Query, extract::State, http::StatusCode, response::IntoResponse};
use owo_colors::OwoColorize;
use synapse_common::{rbac::UserId, response};

pub async fn list_threads(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Query(params): Query<PaginationParams>,
) -> impl IntoResponse {
    let page = params.page.unwrap_or(1);
    let limit = params.limit.unwrap_or(10).min(1000);
    let start = std::time::Instant::now();
    let threads = match state
        .db
        .list_threads_visible_to(&user_id, page, limit)
        .await
    {
        Ok(threads) => threads,
        Err(e) => {
            return response::error(e.context("Failed to list threads"));
        }
    };
    println!(
        "{}{}{}{}{}{}{}{}{}{}{}",
        "🧵 Listed threads • user_id=".cyan(),
        user_id.to_string().cyan().dimmed(),
        " • page=".cyan(),
        page.to_string().cyan().dimmed(),
        " • limit=".cyan(),
        limit.to_string().cyan().dimmed(),
        " • count=".cyan(),
        threads.len().to_string().cyan().dimmed(),
        " • elapsed=".cyan(),
        format!("{:.2}", start.elapsed().as_millis())
            .cyan()
            .dimmed(),
        "ms".cyan()
    );
    (StatusCode::OK, Json(threads)).into_response()
}
