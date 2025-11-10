use anyhow::{Context, Error, Result, anyhow};
use aws_sdk_s3::{
    Client as S3Client,
    config::{Builder as S3Builder, Region},
    error::SdkError,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{Response, StatusCode},
    middleware,
    response::IntoResponse,
    routing::{get, post},
};
use base64::Engine;
use chrono::DateTime;
use deadpool_redis::redis::AsyncCommands;
use owo_colors::OwoColorize;
use rand::Rng;
use std::{
    cmp::min,
    net::SocketAddr,
    time::{Duration, Instant},
};
use synapse_common::{access_log, response};
use synapse_scribe::client::{GetWorkspaceStorageResponse, WorkspaceStorage};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    app::AppState,
    client::{
        CountRequest, GetPreviewRequest, GetThumbnailRequest, HeadRequest, LookupRequest,
        LsRequest, MkdirRequest, MultiLookupRequest, MvRequest, Payload, RmRequest, TouchRequest,
    },
};

pub async fn run_server(
    port: u16,
    node_id: String,
    app_state: AppState,
    cancel: CancellationToken,
) -> Result<()> {
    let router = Router::new()
        .route("/fs/head/{workspace_id}", get(head))
        .route("/fs/lookup/{workspace_id}", post(lookup_by_workspace))
        .route("/fs/lookup", post(lookup))
        .route(
            "/fs/lookup_multi/{workspace_id}",
            post(lookup_multi_by_workspace),
        )
        .route("/fs/lookup_multi", post(lookup_multi))
        .route("/fs/ls/{workspace_id}", get(ls))
        .route("/fs/count/{workspace_id}", get(count))
        .route("/fs/mkdir/{workspace_id}", post(mkdir))
        .route("/fs/mv/{workspace_id}", post(mv))
        .route("/fs/rm/{workspace_id}", post(rm))
        .route("/fs/touch/{workspace_id}", post(touch))
        .route("/fs/preview/{workspace_id}", get(preview))
        .route("/fs/thumb/{workspace_id}", get(thumb))
        .with_state(app_state)
        .layer(middleware::from_fn(access_log::internal));
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting internal fs service • port=".green(),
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
        "🛑 Internal server on port".red(),
        format!("{}", port).red().dimmed(),
        "shut down gracefully".red(),
        "• uptime was".red(),
        humantime::format_duration(start.elapsed()).red().dimmed()
    );
    Ok(())
}

pub async fn head(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(req): Query<HeadRequest>,
) -> impl IntoResponse {
    match state.db.head(&workspace_id, &req.path).await {
        Ok(Some(entity)) => (StatusCode::OK, Json(entity)).into_response(),
        Ok(None) => response::not_found(anyhow!("File not found")),
        Err(e) => response::error(e.context("Failed to get file head")),
    }
}

pub async fn lookup_by_workspace(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<LookupRequest>,
) -> impl IntoResponse {
    match state
        .db
        .lookup_by_workspace(&workspace_id, &req.file_hash)
        .await
    {
        Ok(entities) => (StatusCode::OK, Json(entities)).into_response(),
        Err(e) => response::error(e.context("Failed to look up file by workspace")),
    }
}

pub async fn lookup(
    State(state): State<AppState>,
    Json(req): Json<LookupRequest>,
) -> impl IntoResponse {
    match state.db.lookup(&req.file_hash).await {
        Ok(entities) => (StatusCode::OK, Json(entities)).into_response(),
        Err(e) => response::error(e.context("Failed to look up file")),
    }
}

pub async fn lookup_multi(
    State(state): State<AppState>,
    Json(req): Json<MultiLookupRequest>,
) -> impl IntoResponse {
    match state.db.lookup_multi(&req.file_hashes[..]).await {
        Ok(entities) => (StatusCode::OK, Json(entities)).into_response(),
        Err(e) => response::error(e.context("Failed to look up multiple files")),
    }
}

pub async fn lookup_multi_by_workspace(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<MultiLookupRequest>,
) -> impl IntoResponse {
    match state
        .db
        .lookup_multi_by_workspace(&workspace_id, &req.file_hashes[..])
        .await
    {
        Ok(entities) => (StatusCode::OK, Json(entities)).into_response(),
        Err(e) => response::error(e.context("Failed to look up multiple files by workspace")),
    }
}

pub async fn count(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(req): Query<CountRequest>,
) -> impl IntoResponse {
    match state
        .db
        .count(&workspace_id, req.path.as_deref().unwrap_or(""))
        .await
    {
        Ok(full_count) => (StatusCode::OK, Json(full_count)).into_response(),
        Err(e) => response::error(e.context("Failed to count files")),
    }
}

pub async fn ls(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(req): Query<LsRequest>,
) -> impl IntoResponse {
    match state
        .db
        .ls(
            &workspace_id,
            &req.parent_directory,
            req.pagination.page.unwrap_or(1),
            req.pagination.limit.unwrap_or(1000),
        )
        .await
    {
        Ok(entities) => (StatusCode::OK, Json(entities)).into_response(),
        Err(e) => response::error(e.context("Failed to list files")),
    }
}

pub async fn mkdir(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<MkdirRequest>,
) -> impl IntoResponse {
    if let Err(e) = state
        .db
        .mkdir(
            &workspace_id,
            &req.path,
            &req.creator_id.unwrap_or_default(),
            req.annotations.as_ref(),
        )
        .await
    {
        return response::error(e.context("Failed to create directory"));
    }
    println!(
        "{}{}{}{}",
        "✅ Created directory • '".green(),
        req.path.green().dimmed(),
        "' • workspace_id=".green(),
        workspace_id.green().dimmed(),
    );
    StatusCode::NO_CONTENT.into_response()
}

pub async fn mv(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<MvRequest>,
) -> impl IntoResponse {
    if let Err(e) = state
        .db
        .mv(
            &workspace_id,
            &req.src,
            &req.dest,
            &req.updater_id.unwrap_or_default(),
        )
        .await
    {
        return response::error(e.context("Failed to move file"));
    }
    println!(
        "{}{}{}{}{}{}",
        "✅ Moved file • '".green(),
        req.src.green().dimmed(),
        "' ➜ '".green(),
        req.dest.green().dimmed(),
        "' • workspace_id=".green(),
        workspace_id.green().dimmed(),
    );
    StatusCode::NO_CONTENT.into_response()
}

pub async fn rm(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<RmRequest>,
) -> impl IntoResponse {
    if let Err(e) = state
        .db
        .rm(
            &workspace_id,
            &req.path,
            req.recursive,
            &req.deleter_id.unwrap_or_default(),
        )
        .await
    {
        return response::error(e.context("Failed to remove file"));
    }
    println!(
        "{}{}{}{}",
        "✅ Removed file • '".green(),
        req.path.green().dimmed(),
        "' • workspace_id=".green(),
        workspace_id.green().dimmed(),
    );
    StatusCode::NO_CONTENT.into_response()
}

fn lock_key(workspace_id: &Uuid, path: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(workspace_id.as_bytes());
    hash.update(path.as_bytes());
    let hash = base64::engine::general_purpose::STANDARD.encode(hash.finalize());
    format!("fs:l:{}", hash)
}

pub async fn touch(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<TouchRequest>,
) -> impl IntoResponse {
    let path = req.path.trim_start_matches('/');
    if path.starts_with('.') {
        return response::bad_request(anyhow!("Path cannot be relative: {}", path));
    }
    let key = lock_key(&workspace_id, path);
    let max_wait = Duration::from_secs(4);
    let ttl = Duration::from_secs(5);
    let deadline = Instant::now() + max_wait;
    let mut attempt: u32 = 0;
    let lock = loop {
        match state.lock_manager.lock(key.as_str(), ttl).await {
            Ok(lock) => break lock,
            Err(e) => {
                let now = Instant::now();
                if now >= deadline {
                    return response::error(Error::from(e).context("Failed to acquire file lock"));
                }
                let mut sleep_ms = 120u64; // default backoff floor
                if let Ok(mut conn) = state.redis.get().await {
                    if let Ok(ttl_ms) = conn.pttl::<_, i64>(&key).await {
                        if ttl_ms > 0 {
                            // sleep just before it should expire, but cap it
                            sleep_ms = ttl_ms.clamp(50, 2_000) as u64;
                        }
                    }
                }
                // Add jitter and exponential growth to avoid herd
                let jitter: u64 = rand::rng().random_range(0..80);
                let expo = (1u64 << (attempt.min(5))) * 20; // 20,40,80,160,320,640
                let sleep = Duration::from_millis(min(sleep_ms + jitter + expo, 2_500));
                tokio::time::sleep(min(sleep, deadline.saturating_duration_since(now))).await;
                attempt = attempt.saturating_add(1);
            }
        }
    };
    let touch = match state
        .db
        .touch(
            &workspace_id,
            path,
            &req.file_hash,
            req.file_size,
            req.annotations.as_ref(),
            &req.creator_id,
        )
        .await
    {
        Ok(touch) => touch,
        Err(e) => return response::error(e.context("Failed to touch file")),
    };
    let storage = match state.scribe.get_workspace_storage(&workspace_id).await {
        Ok(storage) => storage,
        Err(e) => {
            return response::error(e.context("Failed to get workspace storage"));
        }
    };
    println!(
        "{}{}{}{}{}{}{}{}{}{}",
        "✅ Touched file • path=".green(),
        req.path.green().dimmed(),
        " • hash=".green(),
        req.file_hash.green().dimmed(),
        " • workspace_id=".green(),
        workspace_id.green().dimmed(),
        " • dispatched_at=".green(),
        format!("{:?}", touch.dispatched_at).green().dimmed(),
        " • force_dispatch=".green(),
        format!("{}", req.force_dispatch).green().dimmed(),
    );
    (StatusCode::OK, Json(touch.entity)).into_response()
}

pub async fn preview(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(req): Query<GetPreviewRequest>,
) -> impl IntoResponse {
    let annotations = match base64::engine::general_purpose::URL_SAFE.decode(&req.annotations) {
        Ok(data) => data,
        Err(e) => {
            return response::bad_request(anyhow!("Failed to decode annotations: {}", e));
        }
    };
    let annotations = match serde_json::from_slice::<serde_json::Value>(&annotations) {
        Ok(json) => json,
        Err(e) => {
            return response::bad_request(anyhow!("Failed to parse annotations JSON: {}", e));
        }
    };
    let storage = match state
        .scribe
        .get_workspace_thumbnail_storage(&workspace_id)
        .await
    {
        Ok(storage) => storage,
        Err(e) => {
            return response::error(e.context("Failed to get workspace thumbnail storage"));
        }
    };
    let head = match state.db.head(&workspace_id, &req.path).await {
        Ok(Some(head)) => head,
        Ok(None) => {
            return response::not_found(anyhow!("File not found in storage"));
        }
        Err(e) => {
            return response::error(e.context("Failed to get file head"));
        }
    };
    let file_hash = match head.payload {
        Payload::File(f) => f.hash,
        _ => {
            return response::bad_request(anyhow!("path is not a file"));
        }
    };
    let s3_creds = aws_sdk_s3::config::Credentials::new(
        storage.access_key_id,
        storage.secret_access_key,
        None,
        None,
        "cli",
    );
    let config = S3Builder::new()
        .credentials_provider(s3_creds)
        .region(Region::new(
            storage
                .region
                .clone()
                .unwrap_or_else(|| "us-east-1".to_string()),
        ))
        .endpoint_url(storage.endpoint.clone().unwrap_or_default())
        .force_path_style(true)
        .behavior_version_latest()
        .build();
    let client = S3Client::from_conf(config);
    let mut key = file_hash;
    if let serde_json::Value::Object(map) = annotations {
        if let Some(serde_json::Value::Number(page)) = map.get("page") {
            // pdf page
            key = format!("{}/{}", key, page.as_u128().unwrap_or(0));
        }
        if let Some(serde_json::Value::String(time)) = map.get("time") {
            // video frame, snap to nearest thumbnail interval
            let dur = humantime::parse_duration(time)
                .unwrap_or_default()
                .as_secs();
            let dur = (dur - (dur % 30)).max(0); // round down to nearest 30 seconds
            key = format!("{}/{}", key, dur);
        }
    }
    key = format!(
        "{}/{}.{}",
        key,
        req.res.unwrap_or(800),
        req.format.as_deref().unwrap_or("jpg")
    );
    let resp = match client
        .get_object()
        .bucket(&storage.bucket)
        .key(key.clone())
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(SdkError::ServiceError(e)) if e.err().is_no_such_key() => {
            return response::not_found(anyhow!("Preview file not found in storage"));
        }
        Err(e) => {
            return response::error(Error::from(e).context("Failed to get preview from S3"));
        }
    };
    let data = match resp.body.collect().await {
        Ok(data) => data.into_bytes(),
        Err(e) => {
            return response::error(Error::from(e).context("Failed to read S3 object body"));
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "image/jpeg")
        .header("Content-Length", data.len().to_string())
        .header("Cache-Control", "public, max-age=31536000, immutable")
        .header("Content-Disposition", "inline")
        .body(axum::body::Body::from(data))
        .unwrap()
}

pub async fn thumb(
    State(state): State<AppState>,
    Path(workspace_id): Path<Uuid>,
    Query(req): Query<GetThumbnailRequest>,
) -> impl IntoResponse {
    let storage = match state
        .scribe
        .get_workspace_thumbnail_storage(&workspace_id)
        .await
    {
        Ok(storage) => storage,
        Err(e) => {
            return response::error(e.context("Failed to get workspace thumbnail storage"));
        }
    };
    let head = match state.db.head(&workspace_id, &req.path).await {
        Ok(Some(head)) => head,
        Ok(None) => {
            return response::not_found(anyhow!("File not found in storage"));
        }
        Err(e) => {
            return response::error(e.context("Failed to get file head"));
        }
    };
    let file_hash = match head.payload {
        Payload::File(f) => f.hash,
        _ => {
            return response::bad_request(anyhow!("entity at path is not a file"));
        }
    };
    let s3_creds = aws_sdk_s3::config::Credentials::new(
        storage.access_key_id,
        storage.secret_access_key,
        None,
        None,
        "cli",
    );
    let config = S3Builder::new()
        .credentials_provider(s3_creds)
        .region(Region::new(
            storage
                .region
                .clone()
                .unwrap_or_else(|| "us-east-1".to_string()),
        ))
        .endpoint_url(storage.endpoint.clone().unwrap_or_default())
        .force_path_style(true)
        .behavior_version_latest()
        .build();
    let client = S3Client::from_conf(config);
    let key = format!(
        "{}/{}.{}",
        file_hash,
        req.res.unwrap_or(800),
        req.format.as_deref().unwrap_or("jpg")
    );
    let resp = match client
        .get_object()
        .bucket(&storage.bucket)
        .key(key.clone())
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(SdkError::ServiceError(e)) if e.err().is_no_such_key() => {
            eprintln!(
                "{}{}{}{}{}{}",
                "⚠️ Thumbnail not found in storage for file '".yellow(),
                req.path.yellow().dimmed(),
                "' • workspace_id=".yellow(),
                workspace_id.yellow().dimmed(),
                " • key=".yellow(),
                key.yellow().dimmed(),
            );
            return response::not_found(anyhow!("Thumbnail not found in storage"));
        }
        Err(e) => {
            return response::error(Error::from(e).context("Failed to get thumbnail from S3"));
        }
    };
    let data = match resp.body.collect().await {
        Ok(data) => data.into_bytes(),
        Err(e) => {
            return response::error(Error::from(e).context("Failed to read S3 object body"));
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "image/jpeg")
        .header("Content-Length", data.len().to_string())
        .header("Cache-Control", "public, max-age=31536000, immutable")
        .header("Content-Disposition", "inline")
        .body(axum::body::Body::from(data))
        .unwrap()
}
