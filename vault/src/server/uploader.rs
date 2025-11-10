use std::{collections::HashMap, sync::Arc};

use anyhow::{Context, Error, Result};
use aws_config::BehaviorVersion;
use aws_sdk_s3::{
    Client as S3Client,
    config::{Builder as S3Builder, Credentials as S3Credentials, Region},
    error::SdkError,
    primitives::ByteStream,
    types::{CompletedMultipartUpload, CompletedPart},
};
use base64::Engine;
use bytes::Bytes;
use owo_colors::OwoColorize;
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use sha2::Digest;
use synapse_scribe::client::WorkspaceStorage;
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::{app::meta_json_key, persistence::Persistence};
use synapse_vault_client::{FileMeta, UploadState};

const UPLOAD_EXPIRE_SECONDS: i64 = 60 * 60 * 72; // 72 hours

fn meta_key(upload_id: Uuid) -> String {
    format!("upload:{}:meta", upload_id)
}

fn chunk_key<T>(upload_id: Uuid, chunk_no: T) -> String
where
    T: std::fmt::Display,
{
    format!("upload:{{{}}}:chunk:{}", upload_id, chunk_no)
}

fn chunk_hash_key<T>(upload_id: Uuid, chunk_no: T) -> String
where
    T: std::fmt::Display,
{
    format!("upload:{{{}}}:chunk:{}:hash", upload_id, chunk_no)
}

pub struct Uploader {
    id: Uuid,
    pool: deadpool_redis::Pool,
    persistence: Option<Persistence>,
}

#[derive(Serialize, Deserialize)]
pub struct Upload {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub path: String,
    pub mime_type: Option<String>,
    pub origin_file_name: String,
    pub file_size: usize,
    pub file_hash: String,
    pub num_chunks: usize,
    pub chunk_size: usize,
    pub destination: WorkspaceStorage,
    pub annotations: Option<serde_json::Value>,
    pub creator_id: Uuid,
    pub force: bool,
}

impl Uploader {
    pub fn new(id: Uuid, pool: deadpool_redis::Pool, persistence: Option<Persistence>) -> Self {
        Uploader {
            id,
            pool,
            persistence,
        }
    }

    pub async fn start(&self, upload: Upload) -> Result<UploadState> {
        if !upload.force {
            // Check if it's already in S3
            let s3_creds = S3Credentials::new(
                upload.destination.access_key_id.clone(),
                upload.destination.secret_access_key.clone(),
                None,
                None,
                "cli",
            );
            let region = upload.destination.region.as_deref().unwrap_or("us-east-1");
            let mut builder = S3Builder::new()
                .credentials_provider(s3_creds)
                .region(Region::new(region.to_string()));
            let endpoint = upload.destination.endpoint.as_deref();
            let behavior_version = BehaviorVersion::latest();
            if let Some(endpoint) = endpoint.as_deref() {
                builder = builder.endpoint_url(endpoint.to_string());
            }
            let config = builder
                .force_path_style(true) //.behavior_version_latest()
                .behavior_version(behavior_version)
                .build();
            let client = S3Client::from_conf(config);
            let bucket = &upload.destination.bucket;
            let key = &upload.file_hash;
            match client.head_object().bucket(bucket).key(key).send().await {
                Err(SdkError::ServiceError(err)) if err.err().is_not_found() => { /* proceed */ }
                Err(e) => return Err(Error::new(e)).context("Failed to head chunk in S3"),
                Ok(head) => {
                    return Ok(UploadState::Completed(
                        head.content_length().unwrap_or_default() as usize,
                    ));
                }
            }
        }
        let met_key = meta_key(self.id);
        let existing: Option<String> = self
            .pool
            .get()
            .await
            .context("Failed to get Redis connection")?
            .get(&met_key)
            .await
            .context("Failed to check existing upload")?;
        let file_size_mb = format!("{:.2}", upload.file_size as f32 / (1024.0 * 1024.0));
        if let Some(existing) = existing {
            let upload = serde_json::from_str::<Upload>(&existing)
                .context("Failed to parse existing upload json")?;
            let mut chunk_hash_keys = Vec::with_capacity(upload.num_chunks);
            for i in 0..upload.num_chunks {
                chunk_hash_keys.push(chunk_hash_key(self.id, i));
            }
            let hashes: Vec<Option<String>> = self
                .pool
                .get()
                .await
                .context("Failed to get Redis connection")?
                .mget(chunk_hash_keys)
                .await
                .context("Failed to get existing chunk hashes")?;
            let mut completed = HashMap::with_capacity(upload.num_chunks);
            let mut line_hashes = vec![];
            for (i, hash_opt) in hashes.into_iter().enumerate() {
                if let Some(hash) = hash_opt {
                    line_hashes.push((i, hash.clone()));
                    completed.insert(i, hash);
                } else if let Some(pers) = &self.persistence {
                    if let Some(hash) = pers
                        .get_chunk_hash(&self.id, i)
                        .await
                        .context("Failed to get chunk hash from persistence")?
                    {
                        eprintln!(
                            "{}{}{}{}{}{}",
                            "⚠️ Retrieved chunk hash from persistence • chunk_no=".yellow(),
                            i.to_string().yellow().dimmed(),
                            " • upload_id=".yellow(),
                            self.id.to_string().yellow().dimmed(),
                            " • hash=".yellow(),
                            hash.yellow().dimmed(),
                        );
                        line_hashes.push((i, hash.clone()));
                        completed.insert(i, hash);
                    }
                }
            }
            let line_hashes = line_hashes
                .into_iter()
                .map(|(i, hash)| {
                    format!(
                        "{} {} {}",
                        i.to_string().cyan().dimmed(),
                        "➜".cyan(),
                        hash.cyan().dimmed()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n    ");
            println!(
                "{}{} {}{}{}{} {}{} {}{}{}{}{}{}",
                "📤 Resuming upload • path=".cyan(),
                upload.path.cyan().dimmed(),
                "• progress=".cyan(),
                completed.len().to_string().cyan().dimmed(),
                "/".cyan(),
                upload.num_chunks.to_string().cyan().dimmed(),
                "• size=".cyan(),
                file_size_mb.cyan().dimmed(),
                "MiB • id=".cyan(),
                self.id.to_string().cyan().dimmed(),
                "\n",
                " ⤷ Chunk Hashes:".cyan(),
                "\n    ",
                line_hashes
            );
            return Ok(UploadState::InProgress(completed));
        }
        println!(
            "{}{} {}{} {}{}",
            "📤 Starting new upload • path=".cyan(),
            upload.path.cyan().dimmed(),
            "• size=".cyan(),
            file_size_mb.cyan().dimmed(),
            "MiB • id=".cyan(),
            self.id.to_string().cyan().dimmed(),
        );
        let json = serde_json::to_string(&upload)?;
        self.pool
            .get()
            .await
            .context("Failed to get Redis connection")?
            .set_ex::<_, _, ()>(&met_key, json, UPLOAD_EXPIRE_SECONDS as u64)
            .await
            .context("Failed to set Redis key")?;
        Ok(UploadState::Started)
    }

    pub async fn on_chunk(&self, chunk_no: usize, data: Bytes, hash: &str) -> Result<()> {
        let persist_join = if let Some(pers) = &self.persistence {
            let pers = pers.clone();
            let data = data.clone();
            let upload_id = self.id;
            let hash = hash.to_string();
            Some(tokio::spawn(async move {
                pers.upload_chunk(&upload_id, chunk_no, data, &hash).await
            }))
        } else {
            None
        };
        let mut p = redis::pipe();
        p.expire(meta_key(self.id), UPLOAD_EXPIRE_SECONDS).ignore();
        for i in 0..chunk_no {
            p.expire(chunk_key(self.id, i), UPLOAD_EXPIRE_SECONDS)
                .ignore();
        }
        let size = data.len();
        p.set(chunk_key(self.id, chunk_no), &data[..]).ignore();
        p.set(chunk_hash_key(self.id, chunk_no), &hash).ignore();
        let mut conn = self
            .pool
            .get()
            .await
            .context("Failed to get Redis connection")?;
        let _: () = p
            .query_async(&mut conn)
            .await
            .context("Failed to set Redis chunk key")?;
        if let Some(persist_join) = persist_join {
            persist_join
                .await
                .context("Failed to join persistence task")?
                .context("Failed to persist chunk")?;
        }
        println!(
            "{}{} {}{} {}{} {}{}",
            "✔️ Received chunk • chunk_no=".cyan(),
            chunk_no.to_string().cyan().dimmed(),
            "• upload_id=".cyan(),
            self.id.to_string().cyan().dimmed(),
            "• size=".cyan(),
            format!("{:.2}", size as f32 / (1024.0 * 1024.0))
                .cyan()
                .dimmed(),
            "MiB • hash=".cyan(),
            hash.cyan().dimmed(),
        );
        Ok(())
    }

    pub async fn flush(&self, chunk_hashes: Vec<String>) -> Result<Upload> {
        let json: String = self
            .pool
            .get()
            .await
            .context("Failed to get Redis connection")?
            .get(meta_key(self.id))
            .await
            .context("Failed to get upload json")?;
        let mut upload: Upload =
            serde_json::from_str(&json).context("Failed to parse upload json")?;
        // Since the user is confirming that this is the correct number of chunks, set it here.
        upload.num_chunks = chunk_hashes.len();
        let computed_hash = self.flush_inner(&upload, &chunk_hashes).await?;
        if computed_hash != upload.file_hash {
            return Err(anyhow::anyhow!(
                "Upload hash mismatch: expected {}, got {}",
                upload.file_hash,
                computed_hash
            ));
        }
        Ok(upload)
    }

    pub async fn flush_inner(
        &self,
        upload: &Upload,
        expected_chunk_hashes: &[String],
    ) -> Result<String> {
        let num_chunks: usize = upload.num_chunks;
        let mut chunk_keys = Vec::with_capacity(num_chunks);
        for i in 0..num_chunks {
            chunk_keys.push(chunk_key(self.id, i));
        }
        let s3_creds = S3Credentials::new(
            upload.destination.access_key_id.clone(),
            upload.destination.secret_access_key.clone(),
            None,
            None,
            "cli",
        );
        let region = upload.destination.region.as_deref().unwrap_or("us-east-1");
        let mut builder = S3Builder::new()
            .credentials_provider(s3_creds)
            .region(Region::new(region.to_string()));
        let endpoint = upload.destination.endpoint.as_deref();
        let behavior_version = BehaviorVersion::latest();
        if let Some(endpoint) = endpoint.as_deref() {
            builder = builder.endpoint_url(endpoint.to_string());
        }
        let config = builder
            .force_path_style(true) //.behavior_version_latest()
            .behavior_version(behavior_version)
            .build();
        let client = S3Client::from_conf(config);
        let bucket = &upload.destination.bucket;
        let key = &upload.file_hash;
        let mpu = client
            .create_multipart_upload()
            .bucket(bucket) // hardcoded bucket name for upload
            .key(key)
            .send()
            .await
            .with_context(|| {
                format!(
                    "Failed to start multipart upload for object {}/{} to S3 (endpoint={:?}, region={:?})",
                    bucket, key, endpoint, region
                )
            })?;
        let mpu_id = mpu
            .upload_id()
            .context("missing upload_id from create_multipart_upload")?
            .to_string();
        let (hash, chunk_hashes) = match self
            .upload_s3(
                chunk_keys,
                &client,
                bucket,
                key,
                &mpu_id,
                expected_chunk_hashes,
            )
            .await
        {
            Ok(hash) => hash,
            Err(e) => {
                // Best effort cleanup if upload fails
                let _ = client
                    .abort_multipart_upload()
                    .bucket(bucket)
                    .key(key)
                    .upload_id(&mpu_id)
                    .send()
                    .await;
                return Err(e.context("Failed to upload to S3"));
            }
        };
        let file_meta = FileMeta {
            origin_file_name: upload.origin_file_name.clone(),
            mime_type: upload.mime_type.clone(),
            size: upload.file_size,
            total_chunks: upload.num_chunks,
            hash: hash.clone(),
            chunk_hashes,
        };
        let file_meta = serde_json::to_vec(&file_meta).context("Failed to serialize file meta")?;
        client
            .put_object()
            .bucket(bucket)
            .key(meta_json_key(&upload.file_hash))
            .body(file_meta.into())
            .send()
            .await
            .context("Failed to upload file meta json to S3")?;
        println!(
            "{}{}{}{}{}{}{}{}{}",
            "💾 Flushed upload to persistent storage • path=".cyan(),
            upload.path.cyan().dimmed(),
            " id=".cyan(),
            self.id.to_string().cyan().dimmed(),
            " • hash=".cyan(),
            hash.cyan().dimmed(),
            " • size=".cyan(),
            format!("{:.2}", upload.file_size as f32 / (1024.0 * 1024.0))
                .cyan()
                .dimmed(),
            " MiB".cyan(),
        );
        Ok(hash)
    }

    async fn upload_s3(
        &self,
        chunk_keys: Vec<String>,
        client: &S3Client,
        bucket: &str,
        key: &str,
        mpu_id: &str,
        expected_chunk_hashes: &[String],
    ) -> Result<(String, Vec<String>)> {
        if expected_chunk_hashes.len() != chunk_keys.len() {
            return Err(anyhow::anyhow!(
                "Number of expected chunk hashes {} does not match number of chunk keys {}",
                expected_chunk_hashes.len(),
                chunk_keys.len()
            ));
        }
        let semaphore = Arc::new(Semaphore::new(2));
        let mut tasks = Vec::with_capacity(chunk_keys.len());
        let mut total_hash = sha2::Sha256::new();
        let mut chunk_hashes = Vec::with_capacity(chunk_keys.len());
        for (chunk_no, redis_key) in chunk_keys.into_iter().enumerate() {
            let chunk: Option<Vec<u8>> = self
                .pool
                .get()
                .await
                .context("Failed to get Redis connection")?
                .get(&redis_key)
                .await
                .context("Failed to get chunk data from Redis")?;
            let chunk = match chunk {
                Some(c) => c,
                None => match &self.persistence {
                    Some(pers) => {
                        let start = std::time::Instant::now();
                        if let Some(chunk) = pers
                            .get_chunk(&self.id, chunk_no)
                            .await
                            .context("Failed to get chunk data from persistence for upload")?
                        {
                            let chunk_size_mb = chunk.len() as f32 / (1024.0 * 1024.0);
                            eprintln!(
                                "{}{}{}{}{}{}{}{}{}{}",
                                "⚠️ Retrieved chunk from persistence • chunk_no=".yellow(),
                                chunk_no.to_string().yellow().dimmed(),
                                " • upload_id=".yellow(),
                                self.id.to_string().yellow().dimmed(),
                                " • size=".yellow(),
                                format!("{:.2}", chunk_size_mb).yellow().dimmed(),
                                " MiB • ".yellow(),
                                format!("{:.2}", chunk_size_mb / start.elapsed().as_secs_f32())
                                    .yellow()
                                    .dimmed(),
                                " MiB/s • hash=".yellow(),
                                base64::engine::general_purpose::STANDARD
                                    .encode(sha2::Sha256::digest(&chunk))
                                    .yellow()
                                    .dimmed(),
                            );
                            chunk.to_vec()
                        } else {
                            return Err(anyhow::anyhow!(
                                "Missing chunk {} data in persistence for upload {}",
                                chunk_no,
                                self.id
                            ));
                        }
                    }
                    None => {
                        return Err(anyhow::anyhow!(
                            "Missing chunk {} data in Redis for upload {}",
                            chunk_no,
                            self.id
                        ));
                    }
                },
            };
            let computed_hash =
                base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(&chunk));
            if computed_hash != expected_chunk_hashes[chunk_no] {
                return Err(anyhow::anyhow!(
                    "Chunk hash mismatch for chunk {}: expected {}, got {}",
                    chunk_no,
                    expected_chunk_hashes[chunk_no],
                    computed_hash
                ));
            }
            chunk_hashes.push(computed_hash);
            total_hash.update(&chunk);
            let permit = semaphore.clone().acquire_owned().await.unwrap();
            let client_cl = client.clone();
            let bucket = bucket.to_string();
            let key = key.to_string();
            let upload_id_cl = mpu_id.to_string();
            let part_no = (chunk_no + 1) as i32;
            let task = tokio::spawn(async move {
                let _permit = permit; // drop when task ends
                let out = client_cl
                    .upload_part()
                    .bucket(bucket)
                    .key(key)
                    .upload_id(upload_id_cl)
                    .part_number(part_no)
                    .content_length(chunk.len() as i64)
                    .body(ByteStream::from(chunk))
                    .send()
                    .await
                    .with_context(|| format!("upload_part {}", part_no))?;
                let mut etag = out
                    .e_tag()
                    .map(str::to_string)
                    .context("missing ETag in upload_part")?;
                if etag.len() >= 2
                    && etag.as_bytes()[0] == b'"'
                    && etag.as_bytes()[etag.len() - 1] == b'"'
                {
                    etag = etag[1..etag.len() - 1].to_string();
                }
                let completed = CompletedPart::builder()
                    .e_tag(etag)
                    .part_number(part_no)
                    .build();
                Ok::<CompletedPart, anyhow::Error>(completed)
            });
            tasks.push(task);
        }
        let mut join_results = Vec::with_capacity(tasks.len());
        for t in tasks {
            join_results.push(
                t.await
                    .context("Failed to upload part")?
                    .context("Upload part failed")?,
            );
        }
        let listed = client
            .list_parts()
            .bucket(bucket)
            .key(key)
            .upload_id(mpu_id)
            .send()
            .await
            .context("list_parts before complete")?;
        if listed.parts().len() != join_results.len() {
            return Err(anyhow::anyhow!(
                "list_parts returned {} parts, but uploaded {} parts",
                listed.parts().len(),
                join_results.len()
            ));
        }
        let mut parts = Vec::with_capacity(listed.parts().len());
        for p in listed.parts() {
            let pn = p.part_number().context("list_parts: missing PartNumber")?;
            let mut et = p.e_tag().context("list_parts: missing ETag")?.to_string();
            if et.len() >= 2 && et.as_bytes()[0] == b'"' && et.as_bytes()[et.len() - 1] == b'"' {
                et = et[1..et.len() - 1].to_string();
            }
            // Use ETag EXACTLY as the server returns it
            let cp = CompletedPart::builder().part_number(pn).e_tag(et).build();
            parts.push(cp);
        }
        // Validate contiguity 1..=N
        parts.sort_by_key(|p| p.part_number().unwrap_or_default());
        for (i, p) in parts.iter().enumerate() {
            let expected = (i + 1) as i32;
            let got = p.part_number().unwrap_or_default();
            anyhow::ensure!(
                got == expected,
                "non-contiguous part_number: expected {expected}, got {got}"
            );
        }
        anyhow::ensure!(!parts.is_empty(), "no parts uploaded");

        //parts.sort_by_key(|p| p.part_number().unwrap_or_default());
        let cmu = CompletedMultipartUpload::builder()
            .set_parts(Some(parts))
            .build();
        let checksum_b64 = base64::engine::general_purpose::STANDARD.encode(total_hash.finalize());
        if let Err(e) = client
            .complete_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(mpu_id)
            .multipart_upload(cmu)
            .send()
            .await
        {
            return Err(e).context("complete_multipart_upload");
        }
        Ok((checksum_b64, chunk_hashes))
    }

    pub async fn cancel(&self) -> Result<()> {
        let pers_join = if let Some(pers) = &self.persistence {
            let pers = pers.clone();
            let upload_id = self.id;
            Some(tokio::spawn(
                async move { pers.cancel_upload(&upload_id).await },
            ))
        } else {
            None
        };
        let metkey = meta_key(self.id);
        let (chunk_keys, chunk_hash_keys): (Vec<String>, Vec<String>) = redis::pipe()
            .keys(chunk_key(self.id, '*'))
            .keys(chunk_hash_key(self.id, '*'))
            .query_async(
                &mut self
                    .pool
                    .get()
                    .await
                    .context("Failed to get Redis connection")?,
            )
            .await
            .context("Failed to get upload keys from Redis")?;
        let mut p = redis::pipe();
        p.del(metkey).ignore();
        chunk_keys
            .iter()
            .chain(chunk_hash_keys.iter())
            .for_each(|key| {
                p.del(key).ignore();
            });
        let _: () = p
            .query_async(
                &mut self
                    .pool
                    .get()
                    .await
                    .context("Failed to get Redis connection")?,
            )
            .await
            .context("Failed to delete upload keys from Redis")?;
        if let Some(pers_join) = pers_join {
            pers_join
                .await
                .context("Failed to join persistence cancellation task")?
                .context("Failed to cancel upload in persistence")?;
        }
        println!(
            "{}{}",
            "🗑️ Pruned/cancelled upload • id=".yellow(),
            self.id.to_string().yellow().dimmed()
        );
        Ok(())
    }
}
