use anyhow::{Context, Result};
use aws_sdk_s3::{Client as S3Client, error::SdkError, primitives::ByteStream};
use bytes::Bytes;
use std::{ops::Deref, sync::Arc};
use uuid::Uuid;

pub fn chunk_key(upload_id: &Uuid, chunk_no: usize) -> String {
    format!("{}/{}", upload_id, chunk_no)
}

pub fn chunk_hash_key(upload_id: &Uuid, chunk_no: usize) -> String {
    format!("{}.sha256", chunk_key(upload_id, chunk_no))
}

pub struct PersistenceInner {
    pub bucket: String,
    pub client: S3Client,
}

#[derive(Clone)]
pub struct Persistence {
    inner: Arc<PersistenceInner>,
}

impl Deref for Persistence {
    type Target = PersistenceInner;
    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl Persistence {
    pub fn new(bucket: String, client: S3Client) -> Self {
        Self {
            inner: Arc::new(PersistenceInner { bucket, client }),
        }
    }

    pub async fn get_chunk(&self, upload_id: &Uuid, chunk_no: usize) -> Result<Option<Bytes>> {
        let key = chunk_key(upload_id, chunk_no);
        let resp = self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
            .context("Failed to get chunk from S3")?;
        let data = resp
            .body
            .collect()
            .await
            .context("Failed to read chunk body from S3")?;
        Ok(Some(data.into_bytes()))
    }

    pub async fn get_chunk_hash(
        &self,
        upload_id: &Uuid,
        chunk_no: usize,
    ) -> Result<Option<String>> {
        let key = chunk_hash_key(upload_id, chunk_no);
        let resp = match self
            .client
            .get_object()
            .bucket(&self.bucket)
            .key(key)
            .send()
            .await
        {
            Ok(resp) => resp,
            Err(SdkError::ServiceError(err)) if err.err().is_no_such_key() => return Ok(None),
            Err(e) => {
                return Err(anyhow::anyhow!("Failed to get chunk hash from S3: {}", e));
            }
        };
        let data = resp
            .body
            .collect()
            .await
            .context("Failed to read chunk body from S3")?;
        let hash = std::str::from_utf8(&data.into_bytes())
            .context("Failed to parse chunk hash as UTF-8")?
            .to_string();
        Ok(Some(hash))
    }

    pub async fn cancel_upload(&self, upload_id: &Uuid) -> Result<()> {
        // List all objects with the upload_id prefix and delete them
        let prefix = format!("{}/", upload_id);
        let mut continuation_token = None;
        loop {
            let resp = self
                .client
                .list_objects_v2()
                .bucket(&self.bucket)
                .prefix(&prefix)
                .set_continuation_token(continuation_token.clone())
                .send()
                .await
                .context("Failed to list objects for cancellation")?;
            if let Some(contents) = resp.contents {
                for object in contents {
                    if let Some(key) = object.key {
                        self.client
                            .delete_object()
                            .bucket(&self.bucket)
                            .key(key)
                            .send()
                            .await
                            .context("Failed to delete object during cancellation")?;
                    }
                }
            }
            if resp.is_truncated == Some(true) {
                continuation_token = resp.next_continuation_token;
            } else {
                break;
            }
        }
        Ok(())
    }

    pub async fn upload_chunk(
        &self,
        upload_id: &Uuid,
        chunk_no: usize,
        data: Bytes,
        hash: &str,
    ) -> Result<()> {
        let key = chunk_key(upload_id, chunk_no);
        let hash_key = chunk_hash_key(upload_id, chunk_no);
        self.client
            .put_object()
            .bucket(&self.bucket)
            .key(key)
            .body(data.into())
            .send()
            .await
            .context("Failed to upload chunk to S3")?;
        let _ = self
            .client
            .put_object()
            .bucket(&self.bucket)
            .key(&hash_key)
            .body(ByteStream::from(hash.as_bytes().to_vec()))
            .send()
            .await
            .context("put_object for .sha256 failed")?;
        Ok(())
    }
}
