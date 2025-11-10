use anyhow::{Context, Result};
use base64::Engine;
use owo_colors::OwoColorize;
use sha2::Digest;
use std::{collections::HashMap, os::unix::fs::MetadataExt, path::Path, sync::Arc};
use synapse_common::cli::default_workspace_id;
use tokio::{io::AsyncReadExt, sync::Semaphore};
use uuid::Uuid;

use crate::args;
use synapse_vault_client::{Client, StartUploadRequest, UploadState};

async fn new_client(args: args::ClientArgs) -> Result<Client> {
    let endpoint = args.endpoint.unwrap_or_else(|| {
        std::env::var("VAULT_ENDPOINT").unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
    });
    Ok(Client::new_with_jwt(
        &endpoint,
        synapse_iam::cli::from_auth(&args.auth).await?,
    ))
}

async fn hash_file(path: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    use tokio::io::AsyncReadExt;
    let mut file = tokio::fs::File::open(path)
        .await
        .with_context(|| format!("Failed to open file for hashing: {}", path))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 8192];
    loop {
        let n = file
            .read(&mut buffer)
            .await
            .with_context(|| format!("Failed to read file for hashing: {}", path))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(hasher.finalize()))
}

pub async fn upload(args: args::UploadArgs) -> Result<()> {
    let workspace_id = if let Some(gid) = args.workspace_id {
        gid
    } else {
        default_workspace_id().await?
    };
    let meta = tokio::fs::metadata(&args.input_path)
        .await
        .with_context(|| format!("Input file does not exist: {}", &args.input_path))?;
    if meta.is_file() {
        upload_file(
            workspace_id,
            &args.input_path,
            &args.output_path,
            args.force_upload,
            args.force_dispatch,
            args.clear_cache,
            &args.client,
        )
        .await
    } else {
        upload_directory(
            workspace_id,
            &args.input_path,
            &args.output_path,
            args.force_upload,
            args.force_dispatch,
            args.clear_cache,
            &args.client,
        )
        .await
    }
}

async fn upload_directory(
    workspace_id: Uuid,
    input_path: &str,
    output_path: &str,
    force_upload: bool,
    force_dispatch: bool,
    clear_cache: bool,
    client: &args::ClientArgs,
) -> Result<()> {
    let mut entities = tokio::fs::read_dir(input_path)
        .await
        .with_context(|| format!("Failed to read input directory: {}", input_path))?;
    while let Some(entry) = entities
        .next_entry()
        .await
        .context("Failed to read directory entry")?
    {
        let supported_filetypes = ["pdf"];
        let path = entry.path();
        let relative_path = path
            .strip_prefix(input_path)
            .with_context(|| {
                format!(
                    "Failed to compute relative path for {} with base {}",
                    path.display(),
                    input_path
                )
            })?
            .to_str()
            .with_context(|| {
                format!(
                    "Failed to convert relative path to string: {}",
                    path.display()
                )
            })?;
        let dest_path = Path::new(output_path).join(relative_path);
        let dest_path_str = dest_path
            .to_str()
            .with_context(|| {
                format!(
                    "Failed to convert destination path to string: {}",
                    dest_path.display()
                )
            })?
            .trim_start_matches('.')
            .trim_start_matches('/');
        let meta = entry
            .metadata()
            .await
            .with_context(|| format!("Failed to get metadata for {}", path.display()))?;
        if meta.is_file() {
            if meta.size() == 0 {
                println!(
                    "{} {}",
                    "⚠️  Skipping zero-byte file:".yellow(),
                    path.display()
                );
                continue;
            }
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                if !supported_filetypes.contains(&ext) {
                    println!(
                        "{} {}",
                        "⚠️  Skipping unsupported file type:".yellow(),
                        path.display()
                    );
                    continue;
                }
            } else {
                continue;
            }
            let file_name = path.file_name().map(|s| s.to_str()).flatten().unwrap();
            if file_name.starts_with('.') {
                continue; // Skip hidden files
            }
            eprintln!(
                "{}",
                format!("Uploading file to {}", dest_path_str).on_magenta(),
            );
            upload_file(
                workspace_id,
                path.to_str().with_context(|| {
                    format!(
                        "Failed to convert input file path to string: {}",
                        path.display()
                    )
                })?,
                &dest_path_str,
                force_upload,
                force_dispatch,
                clear_cache,
                client,
            )
            .await
            .with_context(|| format!("Failed to upload file: {}", path.display()))?;
        } else if meta.is_dir() {
            if dest_path.to_str() == Some(".") {
                continue;
            }
            // Recurse into directory
            Box::pin(upload_directory(
                workspace_id,
                path.to_str().with_context(|| {
                    format!(
                        "Failed to convert input directory path to string: {}",
                        path.display()
                    )
                })?,
                &dest_path_str,
                force_upload,
                force_dispatch,
                clear_cache,
                client,
            ))
            .await
            .with_context(|| format!("Failed to upload directory: {}", path.display()))?;
        } else {
            println!(
                "{} {}",
                "⚠️  Skipping non-file, non-directory entry:".yellow(),
                path.display()
            );
        }
    }
    Ok(())
}

async fn upload_file(
    workspace_id: Uuid,
    input_path: &str,
    output_path: &str,
    force_upload: bool,
    force_dispatch: bool,
    clear_cache: bool,
    client_args: &args::ClientArgs,
) -> Result<()> {
    let hash = hash_file(input_path)
        .await
        .context("Failed to hash input file")?;
    let upload_id = {
        let input = sha2::Sha256::digest(
            format!("{}:{:?}:{}", workspace_id, client_args.auth, hash).as_bytes(),
        );
        let mut id = [0u8; 16];
        id.copy_from_slice(&input[..16]);
        Uuid::new_v8(id)
    };
    let start = std::time::Instant::now();
    let client = new_client(client_args.clone()).await?;
    let mime_type = mime_guess::from_path(input_path)
        .first()
        .map(|m| m.to_string());
    if mime_type.is_none() {
        eprintln!(
            "{}",
            format!(
                "⚠️ Warning: Could not determine MIME type for file {}, defaulting to application/octet-stream",
                input_path
            ).yellow(),
        );
    }
    let file = tokio::fs::File::open(input_path)
        .await
        .context("Failed to open input file")?;
    let file_size = file
        .metadata()
        .await
        .context("Failed to get input file metadata")?
        .len() as usize;
    let mut reader = tokio::io::BufReader::new(file);
    if clear_cache {
        client
            .cancel_upload(&upload_id)
            .await
            .context("Failed to clear previous upload")?;
    }
    let origin_file_name = Path::new(input_path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .unwrap();
    let file_size_mb = (file_size as f32) / (1024.0 * 1024.0);
    let file_size_mb_str = format!("{}", format!("{:.2}", file_size_mb).cyan().dimmed());
    let resp = client
        .start_upload(
            &upload_id,
            &StartUploadRequest {
                file_size,
                file_hash: hash.clone(),
                workspace_id,
                mime_type: mime_type.clone(),
                origin_file_name: origin_file_name.clone(),
                path: output_path.trim_start_matches("./").to_string(),
                uploader_id: Uuid::nil(), // will be set by backend upon rbac
                annotations: None,
                force: force_upload,
            },
        )
        .await
        .context("Failed to start upload")?;
    let mut chunk_hashes = match resp.state {
        UploadState::InProgress(hashes) if !force_upload => hashes,
        UploadState::Completed(completed_size) => {
            if completed_size != file_size {
                println!(
                    "{}{} {}{}",
                    "⚠️  Upload already completed but size mismatch • expected=".yellow(),
                    file_size.to_string().yellow().dimmed(),
                    "got=".yellow(),
                    completed_size.to_string().yellow().dimmed()
                );
            } else if !force_upload {
                println!(
                    "{}{}{}{}{}{} {}{} {}{}",
                    "✅ Upload complete • '".cyan(),
                    input_path.cyan().dimmed(),
                    "' ➜ '".cyan(),
                    output_path.cyan().dimmed(),
                    "' • size=".cyan(),
                    file_size_mb_str,
                    "MiB • id=".cyan(),
                    upload_id.to_string().cyan().dimmed(),
                    "• hash=".cyan(),
                    hash.cyan().dimmed()
                );
                // Touch the file for good measure
                let auth = client_args.auth.clone();
                synapse_fs::cli::new_client(synapse_fs::args::ClientArgs {
                    endpoint: client_args.endpoint.clone(),
                    auth,
                })
                .await?
                .touch(
                    &workspace_id,
                    output_path.to_string(),
                    hash.clone(),
                    file_size as i64,
                    None,
                    Uuid::nil(),
                    force_dispatch,
                )
                .await
                .context("Failed to touch file after confirming upload")?;
                return Ok(());
            }
            HashMap::new()
        }
        _ => HashMap::new(),
    };
    if chunk_hashes.is_empty() {
        println!(
            "{}{}{}{} {}{} {}{} {}{}",
            "⬆️  Starting upload • '".cyan(),
            input_path.cyan().dimmed(),
            "' ➜ '".cyan(),
            output_path.cyan().dimmed(),
            "' • size=".cyan(),
            file_size_mb_str,
            "MiB • id=".cyan(),
            upload_id.to_string().cyan().dimmed(),
            "• hash=".cyan(),
            hash.cyan().dimmed()
        );
    } else {
        let mut line_hashes = chunk_hashes
            .iter()
            .map(|(i, hash)| {
                format!(
                    "{} {} {}",
                    i.to_string().cyan().dimmed(),
                    "➜".cyan(),
                    hash.cyan().dimmed()
                )
            })
            .collect::<Vec<_>>();
        line_hashes.sort();
        println!(
            "{}{}{}{}{}{}{}{} {}{} {}{}{}{}{}",
            "📤 Resuming upload • '".cyan(),
            input_path.cyan().dimmed(),
            "' ➜ '".cyan(),
            output_path.cyan().dimmed(),
            "' • progress=".cyan(),
            line_hashes.len().to_string().cyan().dimmed(),
            "/".cyan(),
            resp.num_chunks.to_string().cyan().dimmed(),
            "• size=".cyan(),
            file_size_mb_str.cyan().dimmed(),
            "MiB • id=".cyan(),
            upload_id.to_string().cyan().dimmed(),
            "\n ⤷ Chunk Hashes:".cyan(),
            "\n     ",
            line_hashes.join("\n     "),
        );
    }
    let mut buf = vec![0u8; 8192];
    let mut chunk = Vec::with_capacity(resp.chunk_size);
    let semaphore = Arc::new(Semaphore::new(2));
    let mut handles = Vec::new();
    let mut chunk_no = 0;
    loop {
        match reader.read(&mut buf).await {
            Ok(0) => {
                if !chunk.is_empty() {
                    let complete_chunk = std::mem::take(&mut chunk);
                    let permit = semaphore.clone().acquire_owned().await.unwrap();
                    let client_cl = client.clone();
                    let computed_hash = base64::engine::general_purpose::STANDARD
                        .encode(sha2::Sha256::digest(&complete_chunk));
                    if let Some(existing_hash) = chunk_hashes.get(&chunk_no) {
                        if &computed_hash == existing_hash {
                            // Skip uploading this chunk
                            println!(
                                "{} {} {}{}",
                                "ℹ️  Skipping upload of chunk".yellow(),
                                chunk_no.to_string().yellow().dimmed(),
                                "as it is already uploaded • hash=".yellow(),
                                computed_hash.yellow().dimmed()
                            );
                            break;
                        }
                    }
                    chunk_hashes.insert(chunk_no, computed_hash);
                    handles.push(tokio::spawn(async move {
                        let _permit = permit;
                        upload_chunk(upload_id, chunk_no, complete_chunk, client_cl).await
                    }));
                }
                break;
            }
            Ok(n) => {
                let to_read = n.min(resp.chunk_size - chunk.len());
                chunk.extend_from_slice(&buf[..to_read]);
                if chunk.len() == resp.chunk_size {
                    let mut complete_chunk = Vec::with_capacity(resp.chunk_size);
                    std::mem::swap(&mut chunk, &mut complete_chunk);
                    let permit = semaphore.clone().acquire_owned().await.unwrap();
                    let client_cl = client.clone();
                    let computed_hash = base64::engine::general_purpose::STANDARD
                        .encode(sha2::Sha256::digest(&complete_chunk));
                    if let Some(existing_hash) = chunk_hashes.get(&chunk_no) {
                        if &computed_hash == existing_hash {
                            // Skip uploading this chunk
                            println!(
                                "{} {} {}{}",
                                "ℹ️  Skipping upload of chunk".yellow(),
                                chunk_no.to_string().yellow().dimmed(),
                                "as it is already uploaded • hash=".yellow(),
                                computed_hash.yellow().dimmed()
                            );
                            chunk_no += 1;
                            continue;
                        }
                    }
                    chunk_hashes.insert(chunk_no, computed_hash);
                    handles.push(tokio::spawn(async move {
                        let _permit = permit;
                        upload_chunk(upload_id, chunk_no, complete_chunk, client_cl).await
                    }));
                    chunk_no += 1;
                }
            }
            Err(e) => {
                return Err(anyhow::anyhow!("Failed to read from input file: {:?}", e));
            }
        }
    }
    for handle in handles {
        handle
            .await
            .context("Failed to join upload chunk task")?
            .context("Upload chunk task failed")?;
    }
    let mut chunk_hashes: Vec<(usize, String)> = chunk_hashes.into_iter().collect();
    chunk_hashes.sort_by_key(|(i, _)| *i);
    let chunk_hashes: Vec<String> = chunk_hashes.into_iter().map(|(_, h)| h).collect();
    let resp = client
        .complete_upload(&upload_id, chunk_hashes, force_dispatch)
        .await
        .context("Failed to complete upload")?;
    if resp.file_hash != hash {
        return Err(anyhow::anyhow!(
            "Upload failed: expected file hash {}, got {}",
            hash,
            resp.file_hash
        ));
    }
    // Garbage collect the upload session since we confirmed upload success.
    client
        .free_upload(&upload_id)
        .await
        .context("Failed to cancel upload")?;
    let elapsed = start.elapsed().as_secs_f32();
    let rate = (file_size as f32) / elapsed;
    println!(
        "{}{}{}{}{}{} {}{} {}{} {}{}",
        "✅ Upload complete • '".cyan(),
        input_path.cyan().dimmed(),
        "' ➜ '".cyan(),
        output_path.cyan().dimmed(),
        "' • size=".cyan(),
        file_size_mb_str,
        "MiB • rate=".cyan(),
        format!("{:.2}", rate / (1024.0 * 1024.0)).cyan().dimmed(),
        "MiB/s • id=".cyan(),
        upload_id.to_string().cyan().dimmed(),
        "• hash=".cyan(),
        resp.file_hash.cyan().dimmed()
    );
    Ok(())
}

async fn upload_chunk(
    upload_id: Uuid,
    chunk_no: usize,
    chunk: Vec<u8>,
    client: synapse_vault_client::Client,
) -> Result<()> {
    let hash = base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(&chunk));
    println!(
        "{}{} {}{} {}{}",
        "⬆️  Uploading chunk • chunk_no=".cyan(),
        chunk_no.to_string().cyan().dimmed(),
        "• size=".cyan(),
        format!("{:.2}", (chunk.len() as f64) / (1024.0 * 1024.0))
            .cyan()
            .dimmed(),
        "MiB • hash=".cyan(),
        hash.cyan().dimmed()
    );
    let resp = client
        .upload_chunk(upload_id, chunk_no, chunk)
        .await
        .context(format!(
            "Failed to upload chunk {} for upload {}",
            chunk_no, upload_id
        ))?;
    if resp.chunk_hash != hash {
        return Err(anyhow::anyhow!(
            "Upload chunk {} failed: expected hash {}, got {}",
            chunk_no,
            hash,
            resp.chunk_hash
        ));
    }
    Ok(())
}

pub async fn download(args: args::DownloadArgs) -> Result<()> {
    let client = new_client(args.client).await?;
    let workspace_id = if let Some(gid) = args.workspace_id {
        gid
    } else {
        default_workspace_id().await?
    };
    Ok(())
}
