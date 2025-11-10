use crate::{app::App, server::internal};
use anyhow::{Context, Result, anyhow};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_keycloak_auth::{
    PassthroughMode,
    instance::{KeycloakAuthInstance, KeycloakConfig},
    layer::KeycloakAuthLayer,
};
use owo_colors::OwoColorize;
use reqwest::Url;
use std::net::SocketAddr;
use synapse_common::{access_log, cors, rbac::UserId, response};
use synapse_iam_client::UserRole;
use synapse_vault_client::{
    DownloadChunkRequest, DownloadRequest, StartUploadRequest, UploadRequest,
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub async fn run_server(
    cancel: CancellationToken,
    args: crate::args::ServerArgs,
    app_state: App,
) -> Result<()> {
    let keycloak_auth_instance = KeycloakAuthInstance::new(
        KeycloakConfig::builder()
            .server(Url::parse(&args.kc.endpoint).unwrap())
            .realm(args.kc.realm)
            .build(),
    );
    let router = Router::new()
        .route("/download", get(download))
        .route("/download/chunk_info", get(download_chunk_info))
        .route("/download/chunk", get(download_chunk))
        .route("/upload", post(upload))
        .route("/upload/{upload_id}/start", post(start_upload))
        .route(
            "/upload/{upload_id}/chunk/{chunk_no}",
            post(internal::upload_chunk),
        )
        .route(
            "/upload/{upload_id}/complete",
            post(internal::complete_upload),
        )
        .route("/upload/{upload_id}/cancel", post(internal::cancel_upload))
        .layer(
            KeycloakAuthLayer::<String>::builder()
                .instance(keycloak_auth_instance)
                .passthrough_mode(PassthroughMode::Block)
                .persist_raw_claims(true)
                .expected_audiences(vec![args.kc.client_id])
                .build(),
        )
        .with_state(app_state)
        .layer(middleware::from_fn(access_log::public))
        .layer(cors::dev());
    let port = args.public_port;
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting vault public server • port=".green(),
        format!("{}", port).green().dimmed()
    );
    let start = std::time::Instant::now();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            cancel.cancelled().await;
        })
        .await
        .context("Failed to serve public router")?;
    println!(
        "{} {} {} {} {}",
        "🛑 Public server on port".red(),
        format!("{}", port).red().dimmed(),
        "shut down gracefully".red(),
        "• uptime was".red(),
        humantime::format_duration(start.elapsed()).red().dimmed()
    );
    Ok(())
}

pub async fn upload(
    State(app): State<App>,
    UserId(user_id): UserId,
    Query(mut req): Query<UploadRequest>,
    body: Body,
) -> impl IntoResponse {
    if let Some(e) = workspace_members_only(&app, &req.workspace_id, &user_id).await {
        return e;
    }
    req.creator_id = Some(user_id);
    internal::upload(State(app), Query(req), body)
        .await
        .into_response()
}

pub async fn download_chunk_info(
    State(app): State<App>,
    UserId(user_id): UserId,
    Query(req): Query<DownloadRequest>,
) -> impl IntoResponse {
    if let Some(e) = workspace_members_only(&app, &req.workspace_id, &user_id).await {
        return e;
    }
    internal::download_chunk_info(State(app), Query(req))
        .await
        .into_response()
}

pub async fn download_chunk(
    State(app): State<App>,
    UserId(user_id): UserId,
    Query(req): Query<DownloadChunkRequest>,
) -> impl IntoResponse {
    if let Some(e) = workspace_members_only(&app, &req.workspace_id, &user_id).await {
        return e;
    }
    internal::download_chunk(State(app), Query(req))
        .await
        .into_response()
}

pub async fn download(
    State(app): State<App>,
    UserId(user_id): UserId,
    Query(req): Query<DownloadRequest>,
) -> impl IntoResponse {
    if let Some(e) = workspace_members_only(&app, &req.workspace_id, &user_id).await {
        return e;
    }
    internal::download(State(app), Query(req))
        .await
        .into_response()
}

pub async fn start_upload(
    State(app): State<App>,
    UserId(user_id): UserId,
    Path(upload_id): Path<Uuid>,
    Json(mut req): Json<StartUploadRequest>,
) -> impl IntoResponse {
    if let Some(e) = workspace_members_only(&app, &req.workspace_id, &user_id).await {
        return e;
    }
    if req.uploader_id.is_nil() {
        req.uploader_id = user_id;
    } else if req.uploader_id != user_id {
        return response::forbidden(anyhow!("Uploader ID does not match authenticated user"));
    }
    internal::start_upload(State(app), Path(upload_id), Json(req))
        .await
        .into_response()
}

async fn workspace_members_only(
    app: &App,
    workspace_id: &Uuid,
    user_id: &Uuid,
) -> Option<Response> {
    match workspace_members_only_inner(app, workspace_id, user_id).await {
        Ok(true) => None,
        Ok(false) => Some(response::forbidden(anyhow!("Insufficient permissions"))),
        Err(e) => Some(response::error(e.context("Failed to verify permissions"))),
    }
}

async fn workspace_members_only_inner(
    app: &App,
    workspace_id: &Uuid,
    user_id: &Uuid,
) -> Result<bool> {
    if app
        .scribe
        .is_user_in_workspace(workspace_id, user_id)
        .await
        .context("Failed to check workspace membership")?
    {
        return Ok(true);
    }
    app.iam
        .user_has_role(user_id, UserRole::Admin)
        .await
        .context("Failed to check user roles")
}
