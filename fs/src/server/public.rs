use anyhow::{Context, Result, anyhow};
use axum::{
    Json, Router,
    extract::{Path, Request, State},
    middleware::{self, Next},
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
use std::{collections::HashMap, net::SocketAddr};
use synapse_common::{access_log, cors, rbac::UserId, response};
use synapse_iam_client::UserRole;
use tokio_util::sync::CancellationToken;
use tower::ServiceBuilder;
use uuid::Uuid;

use crate::{
    app::AppState,
    client::{MkdirRequest, MvRequest, RmRequest, TouchRequest},
    server::internal,
};

pub async fn run_server(
    port: u16,
    _node_id: String,
    app_state: AppState,
    cancel: CancellationToken,
    kc: synapse_common::args::KeycloakArgs,
) -> Result<()> {
    let keycloak_auth_instance = KeycloakAuthInstance::new(
        KeycloakConfig::builder()
            .server(Url::parse(&kc.endpoint).unwrap())
            .realm(kc.realm)
            .build(),
    );
    let protected_stack = ServiceBuilder::new()
        .layer(
            KeycloakAuthLayer::<String>::builder()
                .instance(keycloak_auth_instance)
                .passthrough_mode(PassthroughMode::Block)
                .persist_raw_claims(true)
                .expected_audiences(vec![kc.client_id.clone()])
                .build(),
        )
        // 2) Then your membership check reads Extension<KeycloakToken<...>>
        .layer(middleware::from_fn_with_state(
            app_state.clone(),
            workspace_members_only_mw,
        ));
    let router = Router::new()
        .route("/fs/head/{workspace_id}", get(internal::head))
        .route(
            "/fs/lookup/{workspace_id}",
            post(internal::lookup_by_workspace),
        )
        .route(
            "/fs/lookup_multi/{workspace_id}",
            post(internal::lookup_multi_by_workspace),
        )
        .route("/fs/count/{workspace_id}", get(internal::count))
        .route("/fs/ls/{workspace_id}", get(internal::ls))
        .route("/fs/thumb/{workspace_id}", get(internal::thumb))
        .route("/fs/preview/{workspace_id}", get(internal::preview))
        .route("/fs/mkdir/{workspace_id}", post(mkdir))
        .route("/fs/mv/{workspace_id}", post(mv))
        .route("/fs/rm/{workspace_id}", post(rm))
        .route("/fs/touch/{workspace_id}", post(touch))
        .layer(protected_stack)
        .with_state(app_state)
        .layer(middleware::from_fn(access_log::public))
        .layer(cors::dev());
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting public fs service • port=".green(),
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
        "🛑 Public server on port".red(),
        format!("{}", port).red().dimmed(),
        "shut down gracefully".red(),
        "• uptime was".red(),
        humantime::format_duration(start.elapsed()).red().dimmed()
    );
    Ok(())
}

pub async fn mv(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
    Json(mut req): Json<MvRequest>,
) -> impl IntoResponse {
    req.updater_id = Some(user_id);
    internal::mv(State(state), Path(workspace_id), Json(req)).await
}

pub async fn rm(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
    Json(mut req): Json<RmRequest>,
) -> impl IntoResponse {
    req.deleter_id = Some(user_id);
    internal::rm(State(state), Path(workspace_id), Json(req)).await
}

pub async fn touch(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
    Json(mut req): Json<TouchRequest>,
) -> impl IntoResponse {
    req.creator_id = user_id;
    internal::touch(State(state), Path(workspace_id), Json(req)).await
}

pub async fn mkdir(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
    Json(mut req): Json<MkdirRequest>,
) -> impl IntoResponse {
    req.creator_id = Some(user_id);
    internal::mkdir(State(state), Path(workspace_id), Json(req)).await
}

async fn workspace_members_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<HashMap<String, String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(ws_str) = params.get("workspace_id") else {
        return response::bad_request(anyhow!("Missing workspace ID"));
    };
    let Ok(workspace_id) = Uuid::parse_str(ws_str) else {
        return response::bad_request(anyhow!("Invalid workspace ID"));
    };
    match state
        .scribe
        .is_user_in_workspace(&workspace_id, &user_id)
        .await
    {
        Ok(true) => next.run(req).await,
        Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => next.run(req).await,
            Ok(false) => response::forbidden(anyhow!("User is not a member of the workspace")),
            Err(e) => response::error(e.context("Failed to check user role")),
        },
        Err(e) => response::error(e.context("Failed to check workspace membership")),
    }
}
