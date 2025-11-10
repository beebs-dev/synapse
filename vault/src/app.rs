use crate::persistence::Persistence;
use anyhow::{Context, Error, Result};
use aws_sdk_s3::{
    Client as S3Client,
    config::{Builder as S3Builder, Credentials as S3Credentials, Region},
    primitives::ByteStream,
    types::{CompletedMultipartUpload, CompletedPart},
};
use aws_smithy_runtime_api::client::result::SdkError;
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use deadpool_redis::{Connection, Pool};
use owo_colors::OwoColorize;
use redis::AsyncCommands;
use sha2::Digest;
use std::{ops::Deref, sync::Arc, usize};
use synapse_vault_client::FileMeta;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{Semaphore, mpsc},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

pub const INVALID_CHUNK_RANGE: &'static str = "Invalid chunk range";

struct Downloader {
    key: String,
    bucket: String,
    chunk_size: usize,
    redis: deadpool_redis::Pool,
    client: S3Client,
    endpoint: Option<String>,
    region: Option<String>,
}

impl Downloader {
    pub fn new(
        key: String,
        s3_creds: S3Credentials,
        bucket: String,
        region: Option<String>,
        endpoint: Option<String>,
        chunk_size: usize,
        redis: deadpool_redis::Pool,
    ) -> Self {
        let mut builder = S3Builder::new()
            .credentials_provider(s3_creds.clone())
            .region(Region::new(
                region.as_deref().unwrap_or("us-east-1").to_string(),
            ));
        if let Some(endpoint) = endpoint.as_deref() {
            builder = builder.endpoint_url(endpoint);
        }
        let config = builder
            .force_path_style(true)
            .behavior_version_latest()
            .build();
        let client = S3Client::from_conf(config);
        Self {
            key,
            bucket,
            chunk_size,
            redis,
            client,
            endpoint,
            region,
        }
    }

    async fn get_meta_redis(&self) -> Result<Option<FileMeta>> {
        let key = redis_meta_key(
            self.region.as_deref(),
            self.endpoint.as_deref(),
            &self.bucket,
            &self.key,
        );
        redis::cmd("GET")
            .arg(&key)
            .query_async::<Option<String>>(
                self.redis
                    .get()
                    .await
                    .context("Failed to get Redis connection")?
                    .as_mut(),
            )
            .await
            .with_context(|| format!("Failed to get Redis key {}", key))?
            .map(|s| serde_json::from_str(&s))
            .transpose()
            .with_context(|| format!("Failed to parse Redis meta JSON for key {}", key))
    }

    async fn get_meta_s3(&self) -> Result<Option<FileMeta>> {
        let key = meta_json_key(&self.key);
        let resp = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(&key)
            .send()
            .await
        {
            Ok(r) => r,
            Err(e) => match e {
                SdkError::ServiceError(err) if err.err().is_no_such_key() => {
                    return Ok(None);
                }
                _ => {
                    return Err(Error::new(e)).context("Failed to get S3 object");
                }
            },
        };
        let data = resp
            .body
            .collect()
            .await
            .context("Failed to collect S3 object body")?
            .into_bytes();
        let meta: FileMeta = serde_json::from_slice(&data)
            .with_context(|| format!("Failed to parse S3 meta JSON for key {}", key))?;
        Ok(Some(meta))
    }

    async fn get_meta(&self) -> Result<Option<FileMeta>> {
        let head = match self
            .client
            .head_object()
            .bucket(&self.bucket)
            .key(&self.key)
            .send()
            .await
        {
            Err(SdkError::ServiceError(e)) if e.err().is_not_found() => {
                eprintln!(
                    "{}",
                    format!(
                        "⚠️ Warning: S3 object {}/{} not found (region={:?}, endpoint={:?})",
                        self.bucket, self.key, self.region, self.endpoint
                    )
                    .yellow(),
                );
                return Ok(None);
            }
            Err(e) => return Err(Error::new(e)).context("Failed to head object in S3"),
            Ok(head) => head,
        };
        let meta = match self
            .get_meta_redis()
            .await
            .context("Failed to get file metadata from Redis")?
        {
            Some(meta) => meta,
            None => match self.get_meta_s3().await {
                Ok(Some(meta)) => meta,
                Ok(None) => {
                    eprintln!(
                        "{}",
                        format!(
                            "⚠️ Warning: File metadata for {}/{} not found in S3 or Redis (region={:?}, endpoint={:?}). Re-upload to fix.",
                            self.bucket, self.key, self.region, self.endpoint
                        )
                        .yellow(),
                    );
                    return Ok(None);
                }
                Err(e) => {
                    return Err(e).context("Failed to get file metadata from S3");
                }
            },
        };
        if head.content_length().unwrap() as usize != meta.size {
            // Serious inconsistency; warn and refuse to serve
            eprintln!(
                "{}",
                format!(
                    "⚠️ Warning: File size mismatch for {}/{}: S3 says {} bytes, meta says {} bytes. Corrupted file will not be available. Re-upload to fix.",
                    self.bucket,
                    self.key,
                    head.content_length().unwrap(),
                    meta.size
                )
                .yellow()
            );
            return Ok(None);
        }
        Ok(Some(meta))
    }

    pub async fn download_chunk(&self, chunk_index: usize, file_size: usize) -> Result<Vec<u8>> {
        match self
            .download_redis_chunk(chunk_index)
            .await
            .context("Failed to download chunk from Redis")?
        {
            Some(c) => return Ok(c),
            None => {
                let (mut tx, mut rx) = mpsc::channel::<Bytes>(1);
                let acc_join = tokio::spawn(async move {
                    let mut acc = Vec::new();
                    loop {
                        match rx.recv().await {
                            Some(b) => acc.extend_from_slice(&b),
                            None => break,
                        }
                    }
                    acc
                });
                let s3_result = self
                    .download_s3_chunk(chunk_index, file_size, &mut tx)
                    .await;
                drop(tx);
                s3_result.context("Failed to download chunk from S3")?;
                let data = acc_join.await.context("Accumulator task panicked")?;
                Ok(data)
            }
        }
    }

    pub async fn download(
        &self,
        cancel: CancellationToken,
        mut tx: mpsc::Sender<Bytes>,
    ) -> Result<()> {
        let meta = match self.get_meta().await? {
            Some(m) => m,
            None => {
                return self
                    .download_s3(None, &mut tx)
                    .await
                    .context("Failed to download S3 object");
            }
        };
        self.try_download_cache(cancel, &meta, &mut tx)
            .await
            .context("Failed to download from cache")
    }

    async fn is_cached_from(
        &self,
        conn: &mut Connection,
        chunk: usize,
        total_chunks: usize,
    ) -> Result<bool> {
        let prefetch_count = 8; // how many chunks ahead to prefetch
        let max_chunk_idx = (chunk + prefetch_count).min(total_chunks) - 1;
        let mut cmd = redis::pipe();
        for idx in chunk..max_chunk_idx {
            cmd.exists(redis_chunk_key(
                self.region.as_deref(),
                self.endpoint.as_deref(),
                &self.bucket,
                &self.key,
                idx,
            ));
        }
        let exists: Vec<i32> = cmd.query_async(conn).await.with_context(|| {
            format!(
                "Failed to check chunk existence in Redis for key {}",
                self.key
            )
        })?;
        let cached: usize = exists.into_iter().map(|x| x as usize).sum();
        let p = (cached as f64) / (prefetch_count as f64);
        Ok(p > 0.5) // if more than half of the prefetched chunks are cached, consider it cached
    }

    async fn download_redis_chunk(&self, chunk_index: usize) -> Result<Option<Vec<u8>>> {
        self.redis
            .get()
            .await
            .context("Failed to get Redis connection")?
            .get(redis_chunk_key(
                self.region.as_deref(),
                self.endpoint.as_deref(),
                &self.bucket,
                &self.key,
                chunk_index,
            ))
            .await
            .context("Failed to get chunk from Redis")
    }

    async fn download_s3_chunk(
        &self,
        chunk_index: usize,
        file_size: usize,
        tx: &mut mpsc::Sender<Bytes>,
    ) -> Result<()> {
        let start = chunk_index * self.chunk_size;
        let end = (start + self.chunk_size).min(file_size) - 1;
        if end - start <= 0 {
            return Err(anyhow::anyhow!(
                "{}: {}-{}",
                INVALID_CHUNK_RANGE,
                start,
                end
            ));
        }
        let mut resp = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(&self.key)
            .range(format!("bytes={}-{}", start, end))
            .send()
            .await
            .with_context(|| {
                format!("Failed to get object {}/{} from S3", &self.bucket, self.key)
            })?;
        let mut buffer: Vec<u8> = Vec::with_capacity(self.chunk_size);
        loop {
            let bytes = match resp.body.next().await {
                Some(Ok(b)) => b,
                Some(Err(e)) => {
                    return Err(e).context("Failed to read S3 object body");
                }
                None => break,
            };

            // Immediately send the bytes to the writer
            tx.send(bytes.clone()).await.unwrap();

            // Accumulate the data into the running chunk buffer
            buffer.extend_from_slice(&bytes);
            if buffer.len() >= self.chunk_size {
                // This should never happen due to the min above
                panic!("Buffer overflow: chunk size surpassed before end of S3 object");
            }
        }
        if buffer.len() == 0 {
            return Err(anyhow::anyhow!("S3 chunk is empty"));
        }
        let chunk = Chunk::from(chunk_index, buffer);
        {
            let mut conn = &mut self
                .redis
                .get()
                .await
                .context("Failed to get Redis connection")?;
            upload_redis_chunk(
                &mut conn,
                self.region.as_deref(),
                self.endpoint.as_deref(),
                &self.bucket,
                &self.key,
                &chunk,
            )
            .await
            .context("Failed to upload Redis chunk")?;
        }
        Ok(())
    }

    async fn try_download_cache(
        &self,
        cancel: CancellationToken,
        meta: &FileMeta,
        tx: &mut mpsc::Sender<Bytes>,
    ) -> Result<()> {
        for i in 0..meta.total_chunks {
            if cancel.is_cancelled() {
                return Err(anyhow::anyhow!("Cancelled"));
            }
            match self.get_cache_chunk(i).await {
                Ok(Some(chunk)) => {
                    // Chunk was cached; send it to the writer
                    tx.send(Bytes::from(chunk.data)).await.unwrap();
                }
                Ok(None) => {
                    // See if it's worth doing a ranged S3 download for individual chunks.
                    if self
                        .is_cached_from(
                            &mut self
                                .redis
                                .get()
                                .await
                                .context("Failed to get Redis connection")?,
                            i,
                            meta.total_chunks,
                        )
                        .await?
                    {
                        // Download and cache the missing chunk from S3
                        self.download_s3_chunk(i, meta.size, tx).await?;
                    } else {
                        // Too many cache misses; fall back to full S3 download from this chunk
                        return self.download_s3(Some(i), tx).await;
                    }
                }
                Err(e) => return Err(e).context("Failed to get cached chunk from Redis"),
            }
        }
        Ok(())
    }

    async fn get_cache_chunk(&self, index: usize) -> Result<Option<Chunk>> {
        let key = redis_chunk_key(
            self.region.as_deref(),
            self.endpoint.as_deref(),
            &self.bucket,
            &self.key,
            index,
        );
        let data: Option<Vec<u8>> = redis::cmd("GET")
            .arg(&key)
            .query_async(
                self.redis
                    .get()
                    .await
                    .context("Failed to get Redis connection")?
                    .as_mut(),
            )
            .await
            .with_context(|| format!("Failed to get Redis key {}", key))?;
        Ok(data.map(|d| Chunk { index, data: d }))
    }

    async fn download_s3(
        &self,
        from_chunk: Option<usize>,
        tx: &mut mpsc::Sender<Bytes>,
    ) -> Result<()> {
        let head = self
            .client
            .head_object()
            .bucket(&self.bucket)
            .key(&self.key)
            .send()
            .await
            .with_context(|| {
                format!(
                    "Failed to get object metadata for {}/{} from S3",
                    &self.bucket, self.key,
                )
            })?;
        let from_chunk = from_chunk.unwrap_or(0);
        let mut resp = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(&self.key)
            .range(format!("bytes={}-", from_chunk * self.chunk_size))
            .send()
            .await
            .with_context(|| {
                format!("Failed to get object {}/{} from S3", &self.bucket, self.key)
            })?;
        let bucket_clone = self.bucket.clone();
        let (redis_tx, redis_rx) = mpsc::channel::<Arc<Chunk>>(8);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let redis = self.redis.clone();
        let key_clone = self.key.clone();
        let region = self.region.clone();
        let endpoint = self.endpoint.clone();
        let redis_join: JoinHandle<Result<()>> = tokio::spawn(async move {
            upload_redis_chunks(
                region.as_deref(),
                endpoint.as_deref(),
                &bucket_clone,
                &key_clone,
                redis_rx,
                cancel_clone,
                &redis,
            )
            .await
        });
        let mut chunk_index: usize = from_chunk;
        let mut hasher = sha2::Sha256::new();
        let mut buffer: Vec<u8> = Vec::with_capacity(self.chunk_size);
        let mut total_bytes_read = 0;
        let mut total_bytes_sent = 0;
        loop {
            let bytes = match resp.body.next().await {
                Some(Ok(b)) => b,
                Some(Err(e)) => {
                    cancel.cancel();
                    return Err(e).context("Failed to read S3 object body");
                }
                None => break,
            };

            // Immediately send the bytes to the writer
            tx.send(bytes.clone()).await.unwrap();

            // Imagine bytes.len() is much larger than chunk_size
            let mut read = 0;
            loop {
                // The amount of data left to read from the body (unbounded)
                let remaining = bytes.len() - read;

                // Check if we've read all the data from this body chunk
                if remaining == 0 {
                    break;
                }

                // The amount of data the current buffer can still take
                let capacity = self.chunk_size - buffer.len();

                // The amount of data to read this iteration
                let n = remaining.min(capacity);

                // The data to read this iteration
                let d = &bytes[read..(read + n)];

                // Accumulate the data into the running chunk buffer
                buffer.extend_from_slice(d);

                // Update the overall hash (integrity check)
                hasher.update(d);

                // Update how much we've read from the body
                read += n;

                // Possibly process the chunk
                if buffer.len() > self.chunk_size {
                    // This should never happen due to the min above
                    panic!("Buffer overflow: buffer size exceeded chunk size");
                } else if buffer.len() == self.chunk_size {
                    // We've filled a chunk, send it off.
                    // Create a new buffer for the next running chunk.
                    let mut data = Vec::with_capacity(self.chunk_size);

                    // Swap the buffers to avoid an allocation
                    std::mem::swap(&mut buffer, &mut data);

                    // Send the chunk to Redis caching
                    total_bytes_sent += data.len();
                    let chunk = Arc::new(Chunk::from(chunk_index, data));
                    redis_tx.send(chunk).await.unwrap();
                    chunk_index += 1;
                }
            }
            total_bytes_read += bytes.len();
        }
        if !buffer.is_empty() {
            // Send any remaining data as the last chunk
            total_bytes_sent += buffer.len();
            let chunk = Arc::new(Chunk::from(chunk_index, buffer));
            redis_tx.send(chunk).await.unwrap();
        };
        if total_bytes_read != total_bytes_sent {
            panic!(
                "Read {} bytes but sent {} bytes to cache",
                total_bytes_read, total_bytes_sent
            );
        }
        drop(redis_tx);
        redis_join
            .await
            .context("Redis task panicked")?
            .context("Redis task failed")?;
        cancel.cancel();
        let file_size = head.content_length().unwrap() as usize;
        let expected_size_from_chunks = file_size - (from_chunk * self.chunk_size);
        if expected_size_from_chunks != total_bytes_read {
            return Err(anyhow::anyhow!(
                "Expected to read {} bytes from S3, but read {} bytes",
                expected_size_from_chunks,
                total_bytes_read
            ));
        }
        Ok(())
    }
}

pub struct AppInner {
    pub redis: deadpool_redis::Pool,
    pub fs: synapse_fs::client::Client,
    pub scribe: synapse_scribe::client::Client,
    pub iam: synapse_iam_client::Client,
    pub s3_creds: S3Credentials,
    pub persistence: Option<Persistence>,
    pub chunk_size: usize,
    pub tracker: TaskTracker,
    pub cancel: CancellationToken,
}

#[derive(Clone)]
pub struct App {
    inner: Arc<AppInner>,
}

impl Deref for App {
    type Target = AppInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl App {
    pub fn new(
        redis: deadpool_redis::Pool,
        fs: synapse_fs::client::Client,
        scribe: synapse_scribe::client::Client,
        iam: synapse_iam_client::Client,
        s3_creds: S3Credentials,
        persistence: Option<Persistence>,
        chunk_size: usize,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            inner: Arc::new(AppInner {
                redis,
                fs,
                scribe,
                iam,
                s3_creds,
                persistence,
                chunk_size,
                tracker: TaskTracker::new(),
                cancel,
            }),
        }
    }

    pub async fn download<T>(
        &self,
        cancel: CancellationToken,
        key: String,
        bucket: String,
        region: Option<String>,
        endpoint: Option<String>,
        writer: &mut T,
    ) -> Result<()>
    where
        T: AsyncWrite + Unpin,
    {
        let downloader = Downloader::new(
            key,
            self.s3_creds.clone(),
            bucket,
            region,
            endpoint,
            self.chunk_size,
            self.redis.clone(),
        );
        let (tx, mut rx) = mpsc::channel::<Bytes>(8);
        let dl_join = tokio::spawn(async move { downloader.download(cancel, tx).await });
        tokio::spawn(async move {
            let result = match dl_join.await {
                Err(e) => Err(e).context("Downloader panicked"),
                Ok(Err(e)) => Err(e).context("Downloader failed"),
                Ok(Ok(())) => Ok(()),
            };
            if let Err(e) = result {
                eprintln!(
                    "{}",
                    format!("⚠️ Warning: Download task failed: {e:?}").yellow()
                );
            }
        });
        if let Err(e) = write_bytes(writer, &mut rx).await {
            // Asynchronously drain the receiver to avoid deadlock.
            // When the user retries the download, it will be cached in-memory.
            tokio::spawn(async move {
                loop {
                    match rx.recv().await {
                        Some(_) => {}
                        None => break,
                    }
                }
            });
            return Err(e).context("Failed to write downloaded data to writer");
        }
        Ok(())
    }

    pub async fn download_chunk_meta(
        &self,
        key: String,
        bucket: String,
        region: Option<String>,
        endpoint: Option<String>,
    ) -> Result<Option<FileMeta>> {
        Downloader::new(
            key,
            self.s3_creds.clone(),
            bucket,
            region,
            endpoint,
            self.chunk_size,
            self.redis.clone(),
        )
        .get_meta()
        .await
        .context("Failed to get file metadata")
    }

    pub async fn download_chunk(
        &self,
        key: String,
        bucket: String,
        region: Option<String>,
        endpoint: Option<String>,
        chunk: usize,
    ) -> Result<Option<Vec<u8>>> {
        let downloader = Downloader::new(
            key,
            self.s3_creds.clone(),
            bucket,
            region,
            endpoint,
            self.chunk_size,
            self.redis.clone(),
        );
        let meta = match downloader
            .get_meta()
            .await
            .context("Failed to get file metadata")?
        {
            Some(m) => m,
            None => return Ok(None),
        };
        Ok(Some(downloader.download_chunk(chunk, meta.size).await?))
    }

    pub async fn head(
        &self,
        key: &str,
        bucket: &str,
        region: &str,
        endpoint: Option<&str>,
    ) -> Result<Option<FileMeta>> {
        Downloader::new(
            key.to_string(),
            self.s3_creds.clone(),
            bucket.to_string(),
            Some(region.to_string()),
            endpoint.map(|s| s.to_string()),
            self.chunk_size,
            self.redis.clone(),
        )
        .get_meta()
        .await
    }

    pub async fn upload<T>(
        &self,
        key: String,
        bucket: String,
        region: Option<String>,
        endpoint: Option<String>,
        file_hash: &str,
        mime_type: Option<String>,
        origin_file_name: String,
        reader: &mut T,
    ) -> Result<()>
    where
        T: AsyncRead + Unpin,
    {
        let (redis_tx, redis_rx) = mpsc::channel::<Arc<Chunk>>(8);
        let (s3_tx, s3_rx) = mpsc::channel::<Arc<Chunk>>(8);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let cancel_clone2 = cancel.clone();
        let redis = self.redis.clone();
        let bucket_clone = bucket.clone();
        let bucket_clone2 = bucket.clone();
        let key_clone = key.clone();
        let key_clone2 = key.clone();
        let region_clone = region.clone();
        let endpoint_clone = endpoint.clone();
        let redis_join: JoinHandle<Result<()>> = tokio::spawn(async move {
            if let Err(e) = upload_redis_chunks(
                region_clone.as_deref(),
                endpoint_clone.as_deref(),
                &bucket_clone,
                &key_clone,
                redis_rx,
                cancel_clone.clone(),
                &redis,
            )
            .await
            {
                eprintln!(
                    "{}",
                    format!("⚠️ Warning: Redis upload failed: {e:?}").yellow()
                );
                cancel_clone.cancel();
                Err(e).context("Failed to upload Redis chunks")
            } else {
                Ok(())
            }
        });
        let s3_creds = self.s3_creds.clone();
        let region_clone = region.clone();
        let endpoint_clone = endpoint.clone();
        let s3_join: JoinHandle<Result<()>> = tokio::spawn(async move {
            if let Err(e) = upload_s3_chunks(
                &bucket_clone2,
                region_clone.as_deref(),
                endpoint_clone.as_deref(),
                s3_creds,
                &key_clone2,
                s3_rx,
                cancel_clone2.clone(),
            )
            .await
            {
                eprintln!(
                    "{}",
                    format!("⚠️ Warning: S3 upload failed: {e:?}").yellow()
                );
                cancel_clone2.cancel();
                Err(e).context("Failed to upload S3 chunks")
            } else {
                Ok(())
            }
        });
        let mut total_chunks: usize = 0;
        let mut total_size: usize = 0;
        let mut hasher = sha2::Sha256::new();
        let mut buffer = vec![0u8; self.chunk_size];
        let mut current_chunk_size = 0;
        let mut chunk_hashes = Vec::new();
        loop {
            let n = reader
                .read(&mut buffer[current_chunk_size..])
                .await
                .context("Failed to read chunk data")?;
            let end = current_chunk_size + n;
            hasher.update(&buffer[current_chunk_size..end]);
            current_chunk_size = end;
            total_size += n;
            assert!(
                current_chunk_size <= self.chunk_size,
                "Buffer overflow: chunk size surpassed during read"
            );
            if current_chunk_size == self.chunk_size || (n == 0 && current_chunk_size > 0) {
                let chunk = Arc::new(Chunk::from(
                    total_chunks,
                    buffer[..current_chunk_size].to_vec(),
                ));
                chunk_hashes.push(chunk.hash());
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(anyhow::anyhow!("Cancelled"));
                    }
                    result = s3_tx.send(chunk.clone()) => {
                        if let Err(e) = result {
                            cancel.cancel();
                            return Err(e).context("Failed to send chunk to S3 uploader");
                        }
                    }
                }
                tokio::select! {
                    _ = cancel.cancelled() => {
                        return Err(anyhow::anyhow!("Cancelled"));
                    }
                    result = redis_tx.send(chunk) => {
                        if let Err(e) = result {
                            cancel.cancel();
                            return Err(e).context("Failed to send chunk to Redis uploader");
                        }
                    }
                }
                total_chunks += 1;
                current_chunk_size = 0; // reset for next chunk
            }
            if n == 0 {
                break;
            }
        }
        let computed_hash = STANDARD.encode(hasher.finalize().as_slice());
        if computed_hash != file_hash {
            cancel.cancel();
            return Err(anyhow::anyhow!(
                "File hash mismatch: expected {}, got {}",
                file_hash,
                computed_hash
            ));
        }
        drop(s3_tx);
        drop(redis_tx);
        redis_join
            .await
            .context("Redis task panicked")?
            .context("Redis task failed")?;
        s3_join
            .await
            .context("S3 task panicked")?
            .context("S3 task failed")?;
        cancel.cancel();
        let meta = FileMeta {
            origin_file_name,
            mime_type,
            size: total_size,
            total_chunks,
            hash: computed_hash.clone(),
            chunk_hashes,
        };
        if let Err(e) = cache_meta(
            self.redis.clone(),
            self.s3_creds.clone(),
            &bucket,
            &key,
            region.as_deref(),
            endpoint.as_deref(),
            meta,
        )
        .await
        {
            // This is technically not fatal, so just log a warning
            eprintln!(
                "{}",
                format!("⚠️ Warning: Failed to cache file metadata in Redis: {e:?}").yellow()
            );
        }
        Ok(())
    }
}

async fn write_bytes<T>(writer: &mut T, rx: &mut mpsc::Receiver<Bytes>) -> Result<()>
where
    T: AsyncWrite + Unpin,
{
    loop {
        match rx.recv().await {
            Some(b) => {
                writer
                    .write_all(&b)
                    .await
                    .context("Failed to write bytes to writer")?;
            }
            None => return Ok(()),
        }
    }
}

async fn upload_s3_chunks(
    bucket: &str,
    region: Option<&str>,
    endpoint: Option<&str>,
    s3_creds: S3Credentials,
    key: &str,
    mut s3_rx: mpsc::Receiver<Arc<Chunk>>,
    cancel: CancellationToken,
) -> Result<()> {
    let mut builder = S3Builder::new().credentials_provider(s3_creds);
    if let Some(region) = region {
        builder = builder.region(Region::new(region.to_string()))
    }
    if let Some(endpoint) = endpoint {
        builder = builder.endpoint_url(endpoint);
    }
    let config = builder
        .force_path_style(true)
        .behavior_version_latest()
        .build();
    let client = S3Client::from_conf(config);
    let upload = client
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
    let upload_id = upload
        .upload_id()
        .context("missing upload_id from create_multipart_upload")?
        .to_string();
    let semaphore = Arc::new(Semaphore::new(2));
    let mut tasks = Vec::new();
    loop {
        tokio::select! {
            maybe_chunk = s3_rx.recv() => {
                let part = match maybe_chunk {
                    Some(c) => {
                        let bucket = bucket.to_string();
                        let key = key.to_string();
                        let upload_id = upload_id.clone();
                        let client = client.clone();
                        let semaphore = semaphore.clone();
                        tokio::spawn(async move {
                            let _permit = semaphore.acquire_owned().await.unwrap();
                            upload_s3_chunk(
                                &client,
                                &bucket,
                                &key,
                                &upload_id,
                                &c,
                            ).await.context("Failed to upload S3 chunk")
                        })
                    },
                    None => break,
                };
                tasks.push(part);
            }
            _ = cancel.cancelled() => {
                let _ = client
                    .abort_multipart_upload()
                    .bucket(bucket)
                    .key(key)
                    .upload_id(&upload_id)
                    .send()
                    .await;
                return Err(anyhow::anyhow!("Cancelled"));
            }
        }
    }
    let mut parts = Vec::with_capacity(tasks.len());
    for t in tasks {
        match t.await {
            Err(e) => {
                let _ = client
                    .abort_multipart_upload()
                    .bucket(bucket)
                    .key(key)
                    .upload_id(&upload_id)
                    .send()
                    .await;
                return Err(e).context("S3 upload task panicked");
            }
            Ok(Err(e)) => {
                let _ = client
                    .abort_multipart_upload()
                    .bucket(bucket)
                    .key(key)
                    .upload_id(&upload_id)
                    .send()
                    .await;
                return Err(e).context("S3 upload task failed");
            }
            Ok(Ok(part)) => parts.push(part),
        }
    }
    parts.sort_by_key(|p| p.part_number().unwrap_or_default());
    let cmu = CompletedMultipartUpload::builder()
        .set_parts(Some(parts))
        .build();
    if let Err(e) = client
        .complete_multipart_upload()
        .bucket(bucket)
        .key(key)
        .upload_id(&upload_id)
        .multipart_upload(cmu)
        .send()
        .await
    {
        // Best effort cleanup if completion fails
        let _ = client
            .abort_multipart_upload()
            .bucket(bucket)
            .key(key)
            .upload_id(&upload_id)
            .send()
            .await;
        return Err(e).context("complete_multipart_upload");
    }
    Ok(())
}

async fn upload_redis_chunks(
    region: Option<&str>,
    endpoint: Option<&str>,
    bucket: &str,
    key: &str,
    mut redis_rx: mpsc::Receiver<Arc<Chunk>>,
    cancel: CancellationToken,
    redis: &Pool,
) -> Result<()> {
    let mut conn = redis
        .get()
        .await
        .context("Failed to get Redis connection from pool")?;
    loop {
        tokio::select! {
            maybe_chunk = redis_rx.recv() => {
                match maybe_chunk {
                    Some(c) => upload_redis_chunk(
                        &mut conn,
                        region,
                        endpoint,
                        bucket,
                        key,
                        &c
                    ).await.context("Failed to upload Redis chunk")?,
                    None => return Ok(()),
                }
            }
            _ = cancel.cancelled() => {
                return Err(anyhow::anyhow!("Cancelled"));
            }
        }
    }
}

struct Chunk {
    index: usize,
    data: Vec<u8>,
}

impl Chunk {
    fn from(index: usize, data: Vec<u8>) -> Self {
        Self { index, data }
    }

    fn hash(&self) -> String {
        let mut hasher = sha2::Sha256::new();
        hasher.update(&self.data);
        STANDARD.encode(hasher.finalize().as_slice())
    }
}

fn hash_parts(region: Option<&str>, endpoint: Option<&str>, bucket: &str, key: &str) -> String {
    let mut hasher = sha2::Sha256::new();
    if let Some(region) = region
        && region != "us-east-1"
    {
        hasher.update(region.as_bytes());
    }
    if let Some(endpoint) = endpoint {
        hasher.update(endpoint.as_bytes());
    }
    hasher.update(bucket.as_bytes());
    hasher.update(key.as_bytes());
    STANDARD.encode(hasher.finalize().as_slice())
}

fn redis_chunk_key(
    region: Option<&str>,
    endpoint: Option<&str>,
    bucket: &str,
    key: &str,
    index: usize,
) -> String {
    format!(
        "chunk:{}:{}",
        hash_parts(region, endpoint, bucket, key),
        index
    )
}

fn redis_meta_key(region: Option<&str>, endpoint: Option<&str>, bucket: &str, key: &str) -> String {
    format!("meta:{}", hash_parts(region, endpoint, bucket, key))
}

async fn upload_redis_chunk(
    conn: &mut Connection,
    region: Option<&str>,
    endpoint: Option<&str>,
    bucket: &str,
    key: &str,
    chunk: &Chunk,
) -> Result<()> {
    let key = redis_chunk_key(region, endpoint, bucket, key, chunk.index);
    redis::cmd("SET")
        .arg(&key)
        .arg(&chunk.data)
        .query_async(conn)
        .await
        .with_context(|| format!("Failed to set Redis key {}", key))
}

async fn upload_s3_chunk(
    client_cl: &S3Client,
    bucket: &str,
    key: &str,
    upload_id: &str,
    chunk: &Chunk,
) -> Result<CompletedPart> {
    let part_no = chunk.index as i32 + 1; // S3 part numbers are 1-based
    let out = client_cl
        .upload_part()
        .bucket(bucket)
        .key(key)
        .upload_id(upload_id)
        .part_number(part_no)
        .body(ByteStream::from(chunk.data.clone()))
        .send()
        .await
        .with_context(|| format!("upload_part {}", part_no))?;
    let etag = out
        .e_tag()
        .map(str::to_string)
        .context("missing ETag in upload_part")?;
    Ok(CompletedPart::builder()
        .set_e_tag(Some(etag))
        .part_number(part_no)
        .build())
}

async fn cache_meta(
    redis: deadpool_redis::Pool,
    s3_creds: S3Credentials,
    bucket: &str,
    key: &str,
    region: Option<&str>,
    endpoint: Option<&str>,
    meta: FileMeta,
) -> Result<()> {
    let meta_json =
        Bytes::from(serde_json::to_vec(&meta).context("Failed to serialize file metadata")?);
    let meta_json_clone = meta_json.clone();
    let redis_key = redis_meta_key(region, endpoint, bucket, key);
    let redis_join = tokio::spawn(async move {
        cache_meta_redis(&redis, &redis_key, meta_json_clone)
            .await
            .context("Failed to cache file metadata in Redis")
    });
    let bucket = bucket.to_string();
    let key = key.to_string();
    let region = region.map(|s| s.to_string());
    let endpoint = endpoint.map(|s| s.to_string());
    let s3_join = tokio::spawn(async move {
        cache_meta_s3(s3_creds, bucket, key, region, endpoint, meta_json)
            .await
            .context("Failed to cache file metadata in S3")
    });
    redis_join
        .await
        .context("Redis meta task panicked")?
        .context("Redis meta task failed")?;
    s3_join
        .await
        .context("S3 meta task panicked")?
        .context("S3 meta task failed")?;
    Ok(())
}

async fn cache_meta_s3(
    s3_creds: S3Credentials,
    bucket: String,
    key: String,
    region: Option<String>,
    endpoint: Option<String>,
    meta_json: Bytes,
) -> Result<()> {
    let key = meta_json_key(&key);
    let mut builder = S3Builder::new().credentials_provider(s3_creds);
    if let Some(region) = region.as_deref() {
        builder = builder.region(Region::new(region.to_string()));
    }
    if let Some(endpoint) = endpoint.as_deref() {
        builder = builder.endpoint_url(endpoint); // require endpoint for upload
    }
    let config = builder
        .force_path_style(true)
        .behavior_version_latest()
        .build();
    let client = S3Client::from_conf(config);
    client
        .put_object()
        .bucket(bucket)
        .key(&key)
        .body(ByteStream::from(meta_json))
        .send()
        .await
        .with_context(|| {
            format!(
                "Failed to put object {} to S3 (endpoint={:?}, region={:?})",
                key, endpoint, region
            )
        })?;
    Ok(())
}

pub fn meta_json_key(key: &str) -> String {
    format!("{}.meta.json", key)
}

async fn cache_meta_redis(
    redis: &deadpool_redis::Pool,
    redis_key: &str,
    meta_json: Bytes,
) -> Result<()> {
    let _: () = redis::cmd("SET")
        .arg(redis_key)
        .arg(&meta_json[..])
        .query_async(
            redis
                .get()
                .await
                .context("Failed to get Redis connection")?
                .as_mut(),
        )
        .await
        .with_context(|| format!("Failed to set Redis key {}", redis_key))?;
    Ok(())
}
