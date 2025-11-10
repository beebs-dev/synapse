use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use synapse_iam_client::JwtLike;
use synapse_scribe::client::PaginationParams;
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
enum EntityType {
    File,
    Directory,
}

impl EntityType {
    pub fn as_str(&self) -> &str {
        match self {
            EntityType::File => "file",
            EntityType::Directory => "directory",
        }
    }

    pub fn as_i8(&self) -> i8 {
        match self {
            EntityType::File => 0,
            EntityType::Directory => 1,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityMeta {
    pub name: String,
    pub parent: Option<String>,
    pub created_at: i64,
    pub creator_id: Uuid,
    pub updated_at: i64,
    pub updater_id: Uuid,
    pub workspace_id: Uuid,
}

impl EntityMeta {
    pub fn full_path(&self) -> String {
        match &self.parent {
            Some(parent) if !parent.is_empty() => format!("{}/{}", parent, self.name),
            _ => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entity {
    #[serde(flatten)]
    pub meta: EntityMeta,

    #[serde(flatten)]
    pub payload: Payload,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<serde_json::Value>,
}

impl Entity {
    pub fn full_path(&self) -> String {
        self.meta.full_path()
    }

    pub fn is_file(&self) -> bool {
        matches!(&self.payload, Payload::File(_))
    }

    pub fn is_directory(&self) -> bool {
        matches!(&self.payload, Payload::Directory(_))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Payload {
    File(File),
    Directory(Directory),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct File {
    pub size: i64,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Directory {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeadRequest {
    #[serde(rename = "p")]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LsRequest {
    #[serde(rename = "pd")]
    pub parent_directory: String,

    #[serde(flatten)]
    pub pagination: PaginationParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LsResponse {
    pub entities: Vec<Entity>,
    pub page: i64,
    pub limit: i64,
    pub full_count: i64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CountRequest {
    #[serde(rename = "p")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MkdirRequest {
    pub path: String,
    pub annotations: Option<Value>,
    pub creator_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchRequest {
    pub path: String,

    pub file_hash: String,

    pub file_size: i64,

    pub annotations: Option<Value>,

    pub creator_id: Uuid,

    #[serde(default)]
    pub force_dispatch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MvRequest {
    pub src: String,
    pub dest: String,
    pub updater_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RmRequest {
    pub path: String,
    pub recursive: bool,
    pub deleter_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LookupRequest {
    pub file_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MultiLookupRequest {
    pub file_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", content = "d", rename_all = "lowercase")]
pub enum GetThumbnailType {
    Pdf(GetPdfThumbnail),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetPdfThumbnail {
    #[serde(rename = "p", skip_serializing_if = "Option::is_none")]
    pub page: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetThumbnailRequest {
    #[serde(rename = "p")]
    pub path: String,

    #[serde(rename = "r", skip_serializing_if = "Option::is_none")]
    pub res: Option<usize>,

    #[serde(rename = "f", skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetPreviewRequest {
    #[serde(rename = "p")]
    pub path: String,

    #[serde(rename = "r", skip_serializing_if = "Option::is_none")]
    pub res: Option<usize>,

    #[serde(rename = "f", skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,

    #[serde(rename = "a")]
    pub annotations: String,
}

#[derive(Clone)]
pub struct Client {
    endpoint: String,
    client: reqwest::Client,
    jwt: Option<JwtLike>,
}

impl Client {
    pub fn new(endpoint: &str) -> Self {
        Self::new_with_jwt(endpoint, None)
    }

    pub fn new_with_jwt(endpoint: &str, jwt: Option<JwtLike>) -> Self {
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
            jwt,
        }
    }

    fn with_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(jwt) = &self.jwt {
            req.bearer_auth(&jwt.access_token)
        } else {
            req
        }
    }

    pub async fn get_thumbnail(
        &self,
        workspace_id: &Uuid,
        req: &GetThumbnailRequest,
    ) -> Result<Vec<u8>> {
        self.with_auth(
            self.client
                .get(format!("{}/fs/thumb/{}", self.endpoint, workspace_id)),
        )
        .query(req)
        .send()
        .await
        .context("Failed to send request")?
        .error_for_status()
        .context("Server returned error status")?
        .bytes()
        .await
        .context("Failed to read response bytes")
        .map(|b| b.to_vec())
    }

    pub async fn ls(
        &self,
        workspace_id: &Uuid,
        path: String,
        pagination: Option<PaginationParams>,
    ) -> Result<LsResponse> {
        self.with_auth(
            self.client
                .get(format!("{}/fs/ls/{}", self.endpoint, workspace_id)),
        )
        .query(&LsRequest {
            parent_directory: path,
            pagination: pagination.unwrap_or_default(),
        })
        .send()
        .await
        .context("Failed to list directory contents")?
        .error_for_status()
        .context("Server returned error status")?
        .json()
        .await
        .context("Failed to parse response")
    }

    pub async fn head(&self, workspace_id: &Uuid, path: String) -> Result<Option<Entity>> {
        self.with_auth(
            self.client
                .get(format!("{}/fs/head/{}", self.endpoint, workspace_id))
                .query(&HeadRequest { path }),
        )
        .send()
        .await
        .context("Failed to head file")?
        .error_for_status()
        .context("Server returned error status")?
        .json()
        .await
        .context("Failed to parse response")
    }

    pub async fn lookup(&self, file_hash: String) -> Result<Vec<Entity>> {
        self.client
            .post(format!("{}/fs/lookup", self.endpoint))
            .json(&LookupRequest { file_hash })
            .send()
            .await
            .context("Failed to lookup file")?
            .error_for_status()
            .context("Server returned error status")?
            .json()
            .await
            .context("Failed to parse response")
    }

    pub async fn lookup_by_workspace(
        &self,
        workspace_id: &Uuid,
        file_hash: String,
    ) -> Result<Vec<Entity>> {
        self.client
            .post(format!("{}/fs/lookup/{}", self.endpoint, workspace_id))
            .json(&LookupRequest { file_hash })
            .send()
            .await
            .context("Failed to lookup file")?
            .error_for_status()
            .context("Server returned error status")?
            .json()
            .await
            .context("Failed to parse response")
    }

    pub async fn lookup_multi(&self, file_hashes: Vec<String>) -> Result<Vec<Entity>> {
        self.client
            .post(format!("{}/fs/lookup_multi", self.endpoint))
            .json(&MultiLookupRequest { file_hashes })
            .send()
            .await
            .context("Failed to lookup file")?
            .error_for_status()
            .context("Server returned error status")?
            .json()
            .await
            .context("Failed to parse response")
    }

    pub async fn lookup_multi_by_workspace(
        &self,
        workspace_id: &Uuid,
        file_hashes: Vec<String>,
    ) -> Result<Vec<Entity>> {
        self.client
            .post(format!(
                "{}/fs/lookup_multi/{}",
                self.endpoint, workspace_id
            ))
            .json(&MultiLookupRequest { file_hashes })
            .send()
            .await
            .context("Failed to lookup file")?
            .error_for_status()
            .context("Server returned error status")?
            .json()
            .await
            .context("Failed to parse response")
    }

    pub async fn mkdir(
        &self,
        workspace_id: &Uuid,
        path: String,
        annotations: Option<Value>,
        creator_id: Option<Uuid>,
    ) -> Result<()> {
        self.with_auth(
            self.client
                .post(format!("{}/fs/mkdir/{}", self.endpoint, workspace_id)),
        )
        .json(&MkdirRequest {
            path,
            annotations,
            creator_id,
        })
        .send()
        .await
        .context("Failed to make directory")?
        .error_for_status()
        .context("Server returned error status")?;
        Ok(())
    }

    pub async fn mv(
        &self,
        workspace_id: &Uuid,
        source: String,
        destination: String,
        updater_id: Option<Uuid>,
    ) -> Result<()> {
        self.with_auth(
            self.client
                .post(format!("{}/fs/mv/{}", self.endpoint, workspace_id)),
        )
        .json(&MvRequest {
            src: source,
            dest: destination,
            updater_id,
        })
        .send()
        .await
        .context("Failed to move entity")?
        .error_for_status()
        .context("Server returned error status")?;
        Ok(())
    }

    pub async fn rm(
        &self,
        workspace_id: &Uuid,
        path: String,
        recursive: bool,
        deleter_id: Option<Uuid>,
    ) -> Result<()> {
        self.with_auth(
            self.client
                .post(format!("{}/fs/rm/{}", self.endpoint, workspace_id)),
        )
        .json(&RmRequest {
            path,
            recursive,
            deleter_id,
        })
        .send()
        .await
        .context("Failed to remove entity")?
        .error_for_status()
        .context("Server returned error status")?;
        Ok(())
    }

    pub async fn touch(
        &self,
        workspace_id: &Uuid,
        path: String,
        file_hash: String,
        file_size: i64,
        annotations: Option<Value>,
        creator_id: Uuid,
        force_dispatch: bool,
    ) -> Result<Entity> {
        self.with_auth(
            self.client
                .post(format!("{}/fs/touch/{}", self.endpoint, workspace_id)),
        )
        .json(&TouchRequest {
            path,
            file_hash,
            file_size,
            annotations,
            creator_id,
            force_dispatch,
        })
        .send()
        .await
        .context("Failed to touch entity")?
        .error_for_status()
        .context("Server returned error status")?
        .json()
        .await
        .context("Failed to parse response")
    }

    pub async fn query(
        &self,
        workspace_id: &Uuid,
        selectors: Option<&serde_json::Map<String, Value>>,
    ) -> Result<Vec<Entity>> {
        let json_body = match selectors {
            Some(s) => s,
            None => &serde_json::Map::new(),
        };
        self.with_auth(
            self.client
                .post(format!("{}/fs/query/{}", self.endpoint, workspace_id)),
        )
        .json(json_body)
        .send()
        .await
        .context("Failed to query files")?
        .error_for_status()
        .context("Server returned error status")?
        .json()
        .await
        .context("Failed to parse response")
    }
}
