use anyhow::{Context, Result};
use axum::{
    Router,
    middleware::{self},
    response::IntoResponse,
    routing::{get, post},
};
use owo_colors::OwoColorize;
use reqwest::StatusCode;
use std::net::SocketAddr;
use synapse_common::access_log;
use tokio_util::sync::CancellationToken;

use super::{agents, groups, search, threads, workspaces};
use crate::common::AppState;

pub async fn run_server(port: u16, app_state: AppState, cancel: CancellationToken) -> Result<()> {
    let router = Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(health))
        .route("/search", post(search::search_messages))
        .route("/agents", get(agents::list_agents))
        .route(
            "/agents/{id}",
            get(agents::get_agent)
                .put(agents::create_agent)
                .delete(agents::delete_agent),
        )
        .route("/threads", get(threads::list_threads))
        .route("/threads/{id}", get(threads::get_thread))
        .route("/threads/{id}/members", get(threads::list_thread_members))
        .route("/threads/{id}/visible", get(threads::is_thread_visible_to))
        .route("/threads/{id}/messages", get(threads::list_messages))
        .route(
            "/threads/{id}/members/{member_id}",
            post(threads::add_thread_member).delete(threads::remove_thread_member),
        )
        .route(
            "/group_by_name/{group_name}",
            get(groups::get_group_by_name),
        )
        .route("/groups", get(groups::list_groups))
        .route("/lookup_group/{group_name}", get(groups::lookup_group))
        .route(
            "/groups/{group_id}",
            get(groups::get_group)
                .post(groups::create_group)
                .delete(groups::delete_group),
        )
        .route(
            "/groups/{group_id}/members",
            get(groups::list_group_members),
        )
        .route(
            "/groups/{group_id}/members/{user_id}",
            get(groups::is_user_in_group)
                .put(groups::add_group_member)
                .delete(groups::remove_group_member),
        )
        .route(
            "/lookup_workspace/{workspace_name}",
            get(workspaces::lookup_workspace),
        )
        .route(
            "/workspace_by_name/{workspace_name}",
            get(workspaces::get_workspace_by_name),
        )
        .route("/workspaces", get(workspaces::list_workspaces))
        .route(
            "/workspaces/{workspace_id}",
            get(workspaces::get_workspace)
                .post(workspaces::create_workspace)
                .delete(workspaces::delete_workspace),
        )
        .route(
            "/workspaces/{workspace_id}/storage",
            get(workspaces::get_workspace_storage),
        )
        .route(
            "/workspaces/{workspace_id}/storage/thumbnails",
            get(workspaces::get_workspace_thumbnail_storage),
        )
        .route(
            "/workspaces/{workspace_id}/storage/sources",
            get(workspaces::get_workspace_sources_storage),
        )
        .route(
            "/workspaces/{workspace_id}/members",
            get(workspaces::list_workspace_members),
        )
        .route(
            "/workspaces/{workspace_id}/members/{member_id}",
            get(workspaces::is_user_in_workspace)
                .put(workspaces::add_workspace_member)
                .delete(workspaces::remove_workspace_member),
        )
        .route("/lookup_workspaces", post(workspaces::lookup_workspaces))
        .route("/lookup_agent", get(agents::lookup_agent))
        .route(
            "/list_user_workspace_ids",
            get(workspaces::list_user_workspace_ids),
        )
        .route(
            "/is_user_in_workspaces",
            post(workspaces::is_user_in_workspaces),
        )
        .layer(middleware::from_fn(access_log::internal))
        .with_state(app_state);
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting internal server • port=".green(),
        format!("{}", port).green().dimmed()
    );
    let start = std::time::Instant::now();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            cancel.cancelled().await;
        })
        .await
        .context("Failed to serve internal router")?;
    println!(
        "{} {} {} {} {}",
        "🛑 Server on port".red(),
        format!("{}", port).red().dimmed(),
        "shut down gracefully".red(),
        "• uptime was".red(),
        humantime::format_duration(start.elapsed()).red().dimmed()
    );
    Ok(())
}

async fn health() -> impl IntoResponse {
    StatusCode::OK
}
