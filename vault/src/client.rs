#![allow(unused)]
#![allow(dead_code)]
use anyhow::{Context, Result};
use base64::Engine;
use bytes::Bytes;
use futures_util::TryStreamExt;
use http_body_util::StreamBody;
use reqwest::Body;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, ops::Deref, sync::Arc};
use synapse_iam_client::JwtLike;
use tokio::io::{self, AsyncWrite, AsyncWriteExt};
use tokio_util::io::StreamReader;
use uuid::Uuid;

pub struct ClientInner {
    client: reqwest::Client,
    endpoint: String,
    jwt: Option<JwtLike>,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<ClientInner>,
}

#[derive(Clone)]
pub struct BasicAuth {
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Clone)]
pub enum Auth {
    BasicAuth(BasicAuth),
    AccessToken(String),
}

impl Deref for Client {
    type Target = ClientInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl Client {
    pub fn new(endpoint: &str) -> Self {
        Self::new_with_jwt(endpoint, None)
    }

    pub fn new_with_jwt(endpoint: &str, jwt: Option<JwtLike>) -> Self {
        let client = reqwest::Client::new();
        let inner = ClientInner {
            client,
            endpoint: endpoint.to_string(),
            jwt,
        };
        Self {
            inner: Arc::new(inner),
        }
    }

    pub async fn download<T>(&self, req: &DownloadRequest, writer: &mut T) -> Result<()>
    where
        T: tokio::io::AsyncWrite + Unpin,
    {
        let resp = self
            .add_auth(
                self.inner
                    .client
                    .get(&format!("{}/download", self.endpoint)),
            )
            .query(req)
            .send()
            .await
            .context("Failed to send download request")?
            .error_for_status()
            .context("Received error status")?;
        let byte_stream = resp
            .bytes_stream()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e));
        let mut reader = StreamReader::new(byte_stream);
        tokio::io::copy(&mut reader, writer)
            .await
            .context("Failed to copy data")?;
        writer.flush().await.context("Failed to flush writer")?;
        Ok(())
    }

    pub async fn download_chunk_info(&self, req: &DownloadRequest) -> Result<FileMeta> {
        self.add_auth(
            self.inner
                .client
                .get(&format!("{}/download/chunk_info", self.endpoint)),
        )
        .query(req)
        .send()
        .await
        .context("Failed to send download request")?
        .error_for_status()
        .context("Received error status")?
        .json()
        .await
        .context("Failed to parse chunk info response")
    }

    pub async fn download_chunk_to<W>(
        &self,
        req: &DownloadChunkRequest,
        mut writer: W,
    ) -> anyhow::Result<u64>
    where
        W: AsyncWrite + Unpin,
    {
        let resp = self
            .add_auth(
                self.inner
                    .client
                    .get(&format!("{}/download/chunk", self.endpoint)),
            )
            .query(req)
            .send()
            .await
            .context("Failed to send download request")?
            .error_for_status()
            .context("Received error status")?;
        let stream = resp
            .bytes_stream()
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e));
        let mut reader = StreamReader::new(stream);
        let written = tokio::io::copy(&mut reader, &mut writer)
            .await
            .context("Failed while streaming response into writer")?;
        writer.flush().await.context("Failed to flush writer")?;
        Ok(written)
    }

    pub async fn download_chunk(&self, req: &DownloadChunkRequest) -> Result<Bytes> {
        self.add_auth(
            self.inner
                .client
                .get(&format!("{}/download/chunk", self.endpoint)),
        )
        .query(req)
        .send()
        .await
        .context("Failed to send download request")?
        .error_for_status()
        .context("Received error status")?
        .bytes()
        .await
        .context("Failed to read chunk data")
    }

    fn add_auth(&self, resp: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(jwt) = &self.jwt {
            resp.bearer_auth(&jwt.access_token)
        } else {
            resp
        }
    }

    pub async fn upload<T>(&self, req: &UploadRequest, reader: T) -> Result<()>
    where
        T: tokio::io::AsyncRead + Unpin + Send + Sync + 'static,
    {
        let stream = tokio_util::io::ReaderStream::new(reader);
        let http_body = StreamBody::new(stream.map_ok(hyper::body::Frame::data));
        let body = Body::wrap(http_body);
        self.add_auth(self.inner.client.post(&format!("{}/upload", self.endpoint)))
            .query(req)
            .body(body)
            .send()
            .await
            .context("Failed to send upload request")?
            .error_for_status()
            .context("Upload request returned error status")?;
        Ok(())
    }

    pub async fn upload_chunk(
        &self,
        upload_id: Uuid,
        chunk_no: usize,
        chunk: Vec<u8>,
    ) -> Result<UploadChunkResponse> {
        self.add_auth(self.inner.client.post(&format!(
            "{}/upload/{}/chunk/{}",
            self.endpoint, upload_id, chunk_no
        )))
        .body(chunk)
        .send()
        .await
        .context("Failed to send upload request")?
        .error_for_status()
        .context("Upload request returned error status")?
        .json()
        .await
        .context("Failed to parse upload chunk response")
    }

    pub async fn start_upload(
        &self,
        upload_id: &Uuid,
        req: &StartUploadRequest,
    ) -> Result<StartUploadResponse> {
        self.add_auth(
            self.inner
                .client
                .post(&format!("{}/upload/{}/start", self.endpoint, upload_id)),
        )
        .json(req)
        .send()
        .await
        .context("Failed to send upload request")?
        .error_for_status()
        .context("Upload request returned error status")?
        .json()
        .await
        .context("Failed to parse start upload response")
    }

    pub async fn complete_upload(
        &self,
        upload_id: &Uuid,
        num_chunks: usize,
    ) -> Result<CompleteUploadResponse> {
        if num_chunks == 0 {
            anyhow::bail!("Number of chunks cannot be zero");
        }
        self.add_auth(
            self.inner
                .client
                .post(&format!("{}/upload/{}/complete", self.endpoint, upload_id)),
        )
        .json(&CompleteUploadRequest { num_chunks })
        .send()
        .await
        .context("Failed to send upload request")?
        .error_for_status()
        .context("Upload request returned error status")?
        .json()
        .await
        .context("Failed to parse response")
    }

    pub async fn free_upload(&self, upload_id: &Uuid) -> Result<()> {
        self.cancel_upload(upload_id).await
    }

    pub async fn cancel_upload(&self, upload_id: &Uuid) -> Result<()> {
        let _resp = self
            .add_auth(
                self.inner
                    .client
                    .post(&format!("{}/upload/{}/cancel", self.endpoint, upload_id)),
            )
            .send()
            .await
            .context("Failed to send upload request")?
            .error_for_status()
            .context("Upload request returned error status")?;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DownloadRequest {
    #[serde(rename = "w")]
    pub workspace_id: Uuid,

    #[serde(rename = "p")]
    pub path: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DownloadChunkRequest {
    #[serde(rename = "w")]
    pub workspace_id: Uuid,

    #[serde(rename = "p")]
    pub path: String,

    #[serde(rename = "c")]
    pub chunk_no: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UploadRequest {
    #[serde(rename = "w")]
    pub workspace_id: Uuid,

    #[serde(rename = "c")]
    pub creator_id: Option<Uuid>,

    #[serde(rename = "p")]
    pub path: String,

    #[serde(rename = "h")]
    pub hash: String,

    #[serde(rename = "m")]
    pub mime_type: Option<String>,

    #[serde(rename = "n")]
    pub origin_file_name: String,

    #[serde(rename = "s")]
    pub size: i64,

    #[serde(rename = "a", skip_serializing_if = "Option::is_none")]
    pub annotations: Option<String>,

    #[serde(rename = "f", default)]
    pub force_process: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StartUploadRequest {
    pub workspace_id: Uuid,

    pub uploader_id: Uuid,

    pub path: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,

    pub origin_file_name: String,

    pub file_size: usize,

    pub file_hash: String,

    #[serde(default)]
    pub force: bool,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<serde_json::Value>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum UploadProgress {
    Started,
    InProgress(HashMap<usize, String>),
    Completed(usize),
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StartUploadResponse {
    pub chunk_size: usize,
    pub num_chunks: usize,
    pub progress: UploadProgress,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UploadChunkResponse {
    pub chunk_hash: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CompleteUploadResponse {
    pub file_hash: String,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CompleteUploadRequest {
    pub num_chunks: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FileMeta {
    pub origin_file_name: String,
    pub mime_type: Option<String>,
    pub size: usize,
    pub total_chunks: usize,
    pub hash: String,
    pub chunk_hashes: Vec<String>,
}
