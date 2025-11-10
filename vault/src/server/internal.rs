use crate::{
    app::App,
    server::uploader::{Upload, Uploader},
};
use anyhow::{Context, Error, Result, anyhow};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::Engine;
use futures::StreamExt;
use hyper::StatusCode;
use owo_colors::OwoColorize;
use std::{io::Cursor, net::SocketAddr, time::Duration};
use synapse_common::{access_log, response};
use synapse_vault_client::{
    CompleteUploadRequest, CompleteUploadResponse, DownloadChunkRequest, DownloadRequest,
    StartUploadRequest, StartUploadResponse, UploadChunkResponse, UploadRequest,
};
use tokio::{
    io::{self, AsyncReadExt, AsyncWriteExt},
    time::timeout,
};
use tokio_util::{
    io::{ReaderStream, StreamReader},
    sync::CancellationToken,
};
use uuid::Uuid;

pub async fn run_server(
    cancel: CancellationToken,
    args: crate::args::ServerArgs,
    app_state: App,
) -> Result<()> {
    let health_router = Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(health));
    let router = Router::new()
        .route("/download", get(download))
        .route("/download/chunk_info", get(download_chunk_info))
        .route("/download/chunk", get(download_chunk))
        .route("/upload", post(upload))
        .route("/upload/{upload_id}/start", post(start_upload))
        .route("/upload/{upload_id}/chunk/{chunk_no}", post(upload_chunk))
        .route("/upload/{upload_id}/complete", post(complete_upload))
        .route("/upload/{upload_id}/cancel", post(cancel_upload))
        .with_state(app_state)
        .layer(middleware::from_fn(access_log::internal));
    let port = args.internal_port;
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting vault internal server • port=".green(),
        format!("{}", port).green().dimmed()
    );
    let start = std::time::Instant::now();
    axum::serve(listener, router.merge(health_router))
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

pub async fn download_chunk_info(
    State(app): State<App>,
    Query(req): Query<DownloadRequest>,
) -> impl IntoResponse {
    let storage = match app
        .scribe
        .get_workspace_sources_storage(&req.workspace_id)
        .await
        .context("Failed to get workspace storage")
    {
        Ok(s) => s,
        Err(e) => {
            return response::error(e.context("Failed to get workspace sources storage"));
        }
    };
    let s3_key = match req.file_hash {
        Some(h) => h,
        None => {
            let path = match req.file_path {
                Some(p) => p,
                None => {
                    return response::bad_request(anyhow!(
                        "Either file_hash or file_path must be provided"
                    ));
                }
            };
            let head = match app.fs.head(&req.workspace_id, path).await {
                Ok(Some(h)) => h,
                Ok(None) => return response::not_found(anyhow!("File not found")),
                Err(e) => return response::error(e.context("Failed to head file")),
            };
            match head.payload {
                synapse_fs::client::Payload::File(f) => f.hash,
                _ => {
                    return response::bad_request(anyhow!("Entity at path is not a file"));
                }
            }
        }
    };
    match app
        .download_chunk_meta(s3_key, storage.bucket, storage.region, storage.endpoint)
        .await
    {
        Ok(Some(meta)) => (StatusCode::OK, Json(meta)).into_response(),
        Ok(None) => response::not_found(anyhow!("File chunk meta not found")),
        Err(e) => response::error(e.context("Failed to get chunk meta")),
    }
}

pub async fn download_chunk(
    State(app): State<App>,
    Query(req): Query<DownloadChunkRequest>,
) -> impl IntoResponse {
    let storage = match app
        .scribe
        .get_workspace_sources_storage(&req.workspace_id)
        .await
        .context("Failed to get workspace storage")
    {
        Ok(s) => s,
        Err(e) => {
            return response::error(e.context("Failed to get workspace sources storage"));
        }
    };
    let s3_key = req.file_hash;
    let (writer, reader) = tokio::io::duplex(64 * 1024);
    let v = match app
        .download_chunk(
            s3_key,
            storage.bucket,
            storage.region,
            storage.endpoint,
            req.chunk_no,
        )
        .await
    {
        Ok(Some(v)) => v,
        Ok(None) => return response::not_found(anyhow!("Chunk not found")),
        Err(e) => return response::error(e.context("Failed to download chunk")),
    };
    let len = v.len();
    let cancel = app.cancel.child_token();
    if app.tracker.is_closed() {
        return response::error(anyhow!("Server is shutting down"));
    }
    app.tracker.spawn(async move {
        let mut reader = Cursor::new(v);
        let mut writer = writer;
        async move {
            // Wait either for copy to finish or for cancellation
            tokio::select! {
                res = async {
                    let n = io::copy(&mut reader, &mut writer).await?;
                    writer.flush().await?;
                    Ok::<u64, anyhow::Error>(n)
                } => {
                    if let Err(e) = res {
                        response::print_warning(e.context("Client failed to download/flush chunk"));
                    }
                }
                _ = cancel.cancelled() => {
                    // Give it up to 5 seconds more to finish
                    match timeout(Duration::from_secs(5), async {
                        let _ = io::copy(&mut reader, &mut writer).await?;
                        writer.flush().await
                    }).await {
                        Ok(Ok(_)) => {} // finished during grace
                        Ok(Err(e)) => response::print_warning(Error::from(e).context("Client failed to finish during grace period")),
                        Err(e) => response::print_warning(Error::from(e).context("Timeout waiting for client to finish during grace period")),
                    }
                }
            }
        }
    });
    match Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "application/octet-stream")
        .header("Content-Length", len.to_string())
        .body(Body::from_stream(ReaderStream::new(reader)))
    {
        Ok(resp) => resp,
        Err(e) => {
            return response::error(
                Error::from(e).context("Failed to build download chunk response"),
            );
        }
    }
}

pub async fn download(
    State(app): State<App>,
    Query(req): Query<DownloadRequest>,
) -> impl IntoResponse {
    let storage = match app
        .scribe
        .get_workspace_sources_storage(&req.workspace_id)
        .await
        .context("Failed to get workspace storage")
    {
        Ok(s) => s,
        Err(e) => {
            return response::error(e.context("Failed to get workspace sources storage"));
        }
    };
    let s3_key = match req.file_hash {
        Some(h) => h,
        None => {
            let path = match req.file_path {
                Some(p) => p,
                None => {
                    return response::bad_request(anyhow!(
                        "Either file_hash or file_path must be provided"
                    ));
                }
            };
            let head = match app.fs.head(&req.workspace_id, path).await {
                Ok(Some(h)) => h,
                Ok(None) => return response::not_found(anyhow!("File not found")),
                Err(e) => return response::error(e.context("Failed to head file")),
            };
            match head.payload {
                synapse_fs::client::Payload::File(f) => f.hash,
                _ => {
                    return response::bad_request(anyhow!("Entity at path is not a file"));
                }
            }
        }
    };
    let region = storage.region.as_deref().unwrap_or("us-east-1");
    let endpoint = storage.endpoint.as_deref();
    let meta = match app.head(&s3_key, &storage.bucket, region, endpoint).await {
        Ok(Some(m)) => m,
        Ok(None) => {
            return response::not_found(anyhow!(
                "Object '{}' not found in bucket {} (region={}, endpoint={:?})",
                s3_key,
                storage.bucket,
                region,
                endpoint,
            ));
        }
        Err(e) => {
            return response::error(e.context("Failed to head file object"));
        }
    };
    let (mut writer, reader) = tokio::io::duplex(64 * 1024);
    let cancel = app.cancel.child_token();
    let cancel_clone = cancel.clone();
    let app_clone = app.clone();
    if app.tracker.is_closed() {
        return response::error(anyhow!("Server is shutting down"));
    }
    let s3_key_clone = s3_key.clone();
    app.tracker.spawn(async move {
        if let Err(e) = app_clone
            .download(
                cancel_clone,
                s3_key_clone,
                storage.bucket,
                storage.region,
                storage.endpoint,
                &mut writer,
            )
            .await
        {
            response::print_warning(e.context("Client failed to download file"));
        }
    });
    println!(
        "{}{}{}{}{}{}",
        "📥 Starting download • file_hash=".cyan(),
        s3_key.cyan().dimmed(),
        " • size=".cyan(),
        format!("{:.2}", (meta.size as f32) / 1024.0 / 1024.0)
            .cyan()
            .dimmed(),
        " MiB • workspace_id=".cyan(),
        req.workspace_id.to_string().cyan().dimmed(),
    );
    match Response::builder()
        .status(StatusCode::OK)
        .header(
            "Content-Type",
            meta.mime_type
                .as_deref()
                .unwrap_or("application/octet-stream"),
        )
        .header("Content-Length", meta.size.to_string())
        .header(
            "Content-Disposition",
            format!(
                "attachment; filename=\"{}\"",
                req.file_name.as_deref().unwrap_or("download")
            ),
        )
        .body(Body::from_stream(ReaderStream::new(reader)))
    {
        Ok(resp) => resp,
        Err(e) => {
            cancel.cancel();
            return response::error(Error::from(e).context("Failed to build download response"));
        }
    }
}

fn div_ceil(a: usize, b: usize) -> usize {
    ((a as f32) / (b as f32)).ceil() as usize
}

pub async fn start_upload(
    State(app): State<App>,
    Path(upload_id): Path<Uuid>,
    Json(req): Json<StartUploadRequest>,
) -> impl IntoResponse {
    if req.file_size == 0 {
        return response::bad_request(anyhow!("Invalid upload request: file_size is zero"));
    }
    let path = req.path.trim_start_matches('/');
    if path.starts_with('.') {
        return response::bad_request(anyhow!("Path cannot be relative: {}", path));
    }
    let num_chunks = div_ceil(req.file_size, app.chunk_size);
    if num_chunks == 0 {
        return response::bad_request(anyhow!("Invalid upload request: num_chunks is zero"));
    }
    let destination = match app
        .scribe
        .get_workspace_sources_storage(&req.workspace_id)
        .await
        .context("Failed to get workspace storage")
    {
        Ok(g) => g,
        Err(e) => {
            return response::error(e.context("Failed to get workspace storage"));
        }
    };
    match Uploader::new(upload_id, app.redis.clone(), app.persistence.clone())
        .start(Upload {
            id: upload_id,
            workspace_id: req.workspace_id,
            path: path.to_string(),
            mime_type: req.mime_type,
            origin_file_name: req.origin_file_name,
            file_size: req.file_size,
            file_hash: req.file_hash,
            num_chunks,
            chunk_size: app.chunk_size,
            destination,
            creator_id: req.uploader_id,
            annotations: req.annotations,
            force: req.force,
        })
        .await
    {
        Ok(progress) => (
            StatusCode::OK,
            Json(StartUploadResponse {
                chunk_size: app.chunk_size,
                num_chunks,
                state: progress,
            }),
        )
            .into_response(),
        Err(e) => response::error(e.context("Failed to start upload")),
    }
}

pub async fn upload_chunk(
    State(app): State<App>,
    Path((upload_id, chunk_no)): Path<(Uuid, usize)>,
    body: Body,
) -> impl IntoResponse {
    use base64::engine::general_purpose::STANDARD;
    use sha2::{Digest, Sha256};
    let stream = body
        .into_data_stream()
        .map(|res| res.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)));
    let mut reader = StreamReader::new(stream);
    let mut hasher = Sha256::new();
    let mut chunk_data = Vec::with_capacity(app.chunk_size);
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                hasher.update(&buf[..n]);
                chunk_data.extend_from_slice(&buf[..n]);
            }
            Err(e) => {
                return response::error(Error::from(e).context("Failed to read chunk data"));
            }
        }
    }
    let chunk_hash = STANDARD.encode(hasher.finalize());
    if let Err(e) = Uploader::new(upload_id, app.redis.clone(), app.persistence.clone())
        .on_chunk(chunk_no, chunk_data.into(), &chunk_hash)
        .await
    {
        return response::error(e.context("Failed to upload chunk"));
    }
    (StatusCode::OK, Json(UploadChunkResponse { chunk_hash })).into_response()
}

pub async fn cancel_upload(
    State(app): State<App>,
    Path(upload_id): Path<Uuid>,
) -> impl IntoResponse {
    if let Err(e) = Uploader::new(upload_id, app.redis.clone(), app.persistence.clone())
        .cancel()
        .await
    {
        return response::error(e.context("Failed to cancel upload"));
    }
    StatusCode::NO_CONTENT.into_response()
}

pub async fn complete_upload(
    State(app): State<App>,
    Path(upload_id): Path<Uuid>,
    Json(req): Json<CompleteUploadRequest>,
) -> impl IntoResponse {
    let upload = match Uploader::new(upload_id, app.redis.clone(), app.persistence.clone())
        .flush(req.chunk_hashes)
        .await
    {
        Ok(hash) => hash,
        Err(e) => {
            return response::error(e.context("Failed to complete upload"));
        }
    };
    //cache_meta_s3(app.s3_creds.clone(), "".to_string(), "".to_string(), upload.region, upload.endpoint, )
    if let Err(e) = app
        .fs
        .touch(
            &upload.workspace_id,
            upload.path,
            upload.file_hash.clone(),
            upload.file_size as i64,
            upload.annotations,
            upload.creator_id,
            req.force_dispatch,
        )
        .await
    {
        return response::error(e.context("Failed to touch filesystem"));
    }
    let file_size_mb = format!("{:.2}", upload.file_size as f32 / (1024.0 * 1024.0));
    println!(
        "{}{} {}{} {}{}",
        "🎉 Completed upload • file=".cyan(),
        upload.origin_file_name.cyan().dimmed(),
        "• size=".cyan(),
        file_size_mb.cyan().dimmed(),
        "MiB • id=".cyan(),
        upload_id.to_string().cyan().dimmed(),
    );
    (
        StatusCode::OK,
        Json(CompleteUploadResponse {
            file_hash: upload.file_hash,
        }),
    )
        .into_response()
}

pub async fn upload(
    State(app): State<App>,
    Query(req): Query<UploadRequest>,
    body: Body,
) -> impl IntoResponse {
    let destination = match app
        .scribe
        .get_workspace_sources_storage(&req.workspace_id)
        .await
    {
        Ok(g) => g,
        Err(e) => {
            return response::error(e.context("Failed to get workspace sources storage"));
        }
    };
    println!(
        "{}{}{}{}{}{}",
        "📤 Starting fragile upload • file_size=".cyan(),
        format!("{:.2}", (req.size as f32) / 1024.0 / 1024.0)
            .cyan()
            .dimmed(),
        " MiB • file_hash=".cyan(),
        req.hash.cyan().dimmed(),
        " • workspace_id=".cyan(),
        req.workspace_id.to_string().cyan().dimmed(),
    );
    let start = std::time::Instant::now();
    let stream = body
        .into_data_stream()
        .map(|res| res.map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)));
    let mut reader = StreamReader::new(stream);
    let key = req.hash.clone();
    let bucket = destination.bucket;
    let region = destination.region;
    let endpoint = destination.endpoint;
    if let Err(e) = app
        .upload(
            key.clone(),
            bucket.clone(),
            region,
            endpoint,
            &req.hash,
            req.mime_type,
            req.origin_file_name,
            &mut reader,
        )
        .await
    {
        return response::error(e.context("Failed to upload file"));
    }
    let annotations = if let Some(annotations) = req.annotations {
        match base64::engine::general_purpose::URL_SAFE.decode(annotations) {
            Ok(a) => match serde_json::from_slice(&a) {
                Ok(json) => Some(json),
                Err(e) => {
                    return response::bad_request(
                        Error::from(e).context("Failed to decode annotations json"),
                    );
                }
            },
            Err(e) => {
                return response::bad_request(
                    Error::from(e).context("Failed to decode annotations base64"),
                );
            }
        }
    } else {
        None
    };
    let ent = match app
        .fs
        .touch(
            &req.workspace_id,
            req.path,
            req.hash.clone(),
            req.size,
            annotations,
            req.creator_id.unwrap_or_else(|| Uuid::nil()),
            req.force_dispatch,
        )
        .await
    {
        Ok(ent) => ent,
        Err(e) => return response::error(e.context("Failed to record file in FS")),
    };
    println!(
        "{}{}{}{}{}{}{}{}",
        "✔️ Fragile upload complete • elapsed=".cyan(),
        humantime::format_duration(Duration::from_millis(start.elapsed().as_millis() as u64))
            .cyan()
            .dimmed(),
        " • file_size=".cyan(),
        format!("{:.2}", (req.size as f32) / 1024.0 / 1024.0)
            .cyan()
            .dimmed(),
        " MiB • file_hash=".cyan(),
        req.hash.cyan().dimmed(),
        " • workspace_id=".cyan(),
        req.workspace_id.to_string().cyan().dimmed(),
    );
    (StatusCode::OK, Json(ent)).into_response()
}

async fn health() -> impl IntoResponse {
    StatusCode::OK
}
