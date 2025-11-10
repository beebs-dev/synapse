use anyhow::{Context, Result, anyhow};
use reqwest::Method;
use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};
use std::{fmt::Display, ops::Deref, sync::Arc};
use synapse_common::types::{MemberReferenceItem, Message, Thread};
use synapse_iam_client::JwtLike;
use tokio::sync::Mutex;
use uuid::Uuid;

pub const DEFAULT_SEARCH_LIMIT: i64 = 10;

#[derive(Serialize, Deserialize)]
pub struct SearchOptions {
    #[serde(rename = "q")]
    pub query: String,

    #[serde(rename = "p", skip_serializing_if = "Option::is_none")]
    pub page: Option<i64>,

    #[serde(rename = "l", skip_serializing_if = "Option::is_none")]
    pub limit: Option<i64>,

    #[serde(rename = "a", skip_serializing_if = "Option::is_none")]
    pub positional_awareness: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceStorage {
    pub bucket: String,
    pub endpoint: Option<String>,
    pub region: Option<String>,
    pub access_key_id: String,
    pub secret_access_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GetWorkspaceStorageResponse {
    pub sources: WorkspaceStorage,
    pub thumbnails: WorkspaceStorage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: Uuid,

    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<serde_json::Value>,

    pub created_at: i64,
    pub creator_id: Uuid,
    pub updated_at: i64,
    pub updater_id: Uuid,
}

impl Workspace {
    pub fn from(row: &postgres::Row) -> Self {
        Self {
            id: row.get("id"),
            name: row.get("name"),
            description: row.get("description"),
            annotations: row.get("annotations"),
            created_at: row.get("created_at"),
            creator_id: row.get("creator_id"),
            updated_at: row.get("updated_at"),
            updater_id: row.get("updater_id"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: Uuid,

    pub name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<serde_json::Value>,

    pub created_at: i64,

    pub creator_id: Uuid,
}

impl Group {
    pub fn from(row: &postgres::Row) -> Self {
        Self {
            id: row.get("id"),
            name: row.get("name"),
            description: row.get("description"),
            annotations: row.get("annotations"),
            created_at: row.get("created_at"),
            creator_id: row.get("creator_id"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMember {
    pub user_id: Uuid,

    pub joined_at: i64,

    pub role: GroupRole,
}

#[derive(Clone, PartialEq, PartialOrd, Copy, Debug)]
pub enum GroupRole {
    User = 0,
    Admin = 1,
}

impl Serialize for GroupRole {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let s: &str = (*self).into();
        serializer.serialize_str(s)
    }
}

impl<'de> Deserialize<'de> for GroupRole {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        match &s as &str {
            "admin" => Ok(GroupRole::Admin),
            "user" => Ok(GroupRole::User),
            value => Err(serde::de::Error::custom(format!(
                "Invalid value for GroupRole: {}",
                value
            ))),
        }
    }
}

impl Display for GroupRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s: &str = (*self).into();
        write!(f, "{}", s)
    }
}

impl Into<String> for GroupRole {
    fn into(self) -> String {
        match self {
            GroupRole::Admin => "admin".to_string(),
            GroupRole::User => "user".to_string(),
        }
    }
}

impl From<&str> for GroupRole {
    fn from(s: &str) -> Self {
        match s {
            "admin" => GroupRole::Admin,
            "user" => GroupRole::User,
            value => panic!("Invalid value for GroupRole: {}", value),
        }
    }
}

impl From<i16> for GroupRole {
    fn from(value: i16) -> Self {
        match value {
            0 => GroupRole::User,
            1 => GroupRole::Admin,
            value => panic!("Invalid value for GroupRole: {}", value),
        }
    }
}

impl Into<i16> for GroupRole {
    fn into(self) -> i16 {
        match self {
            GroupRole::User => 0,
            GroupRole::Admin => 1,
        }
    }
}

impl Into<&'static str> for GroupRole {
    fn into(self) -> &'static str {
        match self {
            GroupRole::User => "user",
            GroupRole::Admin => "admin",
        }
    }
}

impl Default for GroupRole {
    fn default() -> Self {
        GroupRole::User
    }
}

pub struct ClientInner {
    pub endpoint: String,
    pub jwt: Option<Mutex<JwtLike>>,
    pub client: reqwest::Client,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<ClientInner>,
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
        Self {
            inner: Arc::new(ClientInner {
                endpoint: endpoint.to_string(),
                client,
                jwt: jwt.map(Mutex::new),
            }),
        }
    }

    pub async fn list_groups(
        &self,
        pagination: Option<PaginationParams>,
    ) -> Result<ListGroupsResponse> {
        self.req_val(
            Method::GET,
            "groups",
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }

    pub async fn list_workspaces(
        &self,
        req: Option<ListUserWorkspacesParams>,
    ) -> Result<ListWorkspacesResponse> {
        self.req_val(Method::GET, "workspaces", Option::<&()>::None, req.as_ref())
            .await
    }

    pub async fn list_user_workspace_ids(&self, user_id: Uuid) -> Result<Vec<Uuid>> {
        self.req_val(
            Method::GET,
            "list_user_workspace_ids",
            Option::<&()>::None,
            Some(&ListUserWorkspaceIDs { user_id }),
        )
        .await
    }

    pub async fn list_group_members(
        &self,
        group_id: &Uuid,
        pagination: Option<PaginationParams>,
    ) -> Result<ListGroupMembersResponse> {
        self.req_val(
            Method::GET,
            &format!("groups/{}/members", group_id),
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }

    pub async fn list_workspace_members(
        &self,
        workspace_id: &Uuid,
        pagination: Option<PaginationParams>,
    ) -> Result<ListWorkspaceMembersResponse> {
        self.req_val(
            Method::GET,
            &format!("workspaces/{}/members", workspace_id),
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }

    pub async fn get_workspace(&self, workspace_id: &Uuid) -> Result<Option<Workspace>> {
        self.req(
            Method::GET,
            &format!("workspaces/{}", workspace_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_group(&self, group_id: &Uuid) -> Result<Option<Group>> {
        self.req(
            Method::GET,
            &format!("groups/{}", group_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_group_by_name(&self, group_name: &str) -> Result<Option<Group>> {
        self.req(
            Method::GET,
            &format!("group_by_name/{}", group_name),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn lookup_group(&self, group_name: &str) -> Result<Option<Uuid>> {
        let resp = self
            .with_auth(
                self.client
                    .get(format!("{}/lookup_group/{}", self.endpoint, group_name)),
            )
            .await?
            .send()
            .await
            .context("Failed to send request")?;
        match resp.status() {
            reqwest::StatusCode::NOT_FOUND => Ok(None),
            _ => resp
                .error_for_status()
                .context("get request returned error status")?
                .bytes()
                .await
                .context("Failed to parse response")
                .and_then(|bytes| {
                    Uuid::from_slice(&bytes)
                        .map(Some)
                        .map_err(|e| anyhow!("Failed to parse UUID from response: {}", e))
                }),
        }
    }

    pub async fn lookup_workspace(&self, workspace_name: &str) -> Result<Option<Uuid>> {
        let resp = self
            .with_auth(self.client.get(format!(
                "{}/lookup_workspace/{}",
                self.endpoint, workspace_name
            )))
            .await?
            .send()
            .await
            .context("Failed to send request")?;
        match resp.status() {
            reqwest::StatusCode::NOT_FOUND => Ok(None),
            _ => resp
                .error_for_status()
                .context("get request returned error status")?
                .bytes()
                .await
                .context("Failed to parse response")
                .and_then(|bytes| {
                    Uuid::from_slice(&bytes)
                        .map(Some)
                        .map_err(|e| anyhow!("Failed to parse UUID from response: {}", e))
                }),
        }
    }

    pub async fn get_workspace_by_name(&self, workspace_name: &str) -> Result<Option<Workspace>> {
        self.req(
            Method::GET,
            &format!("workspace_by_name/{}", workspace_name),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    async fn with_refresh(&self, resp: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        // TODO: Implement token refresh logic here.
        Ok(resp)
    }

    async fn with_auth(&self, resp: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        if let Some(jwt) = &self.jwt {
            let jwt = { jwt.lock().await.clone() };
            Ok(resp.bearer_auth(&jwt.access_token))
        } else {
            Ok(resp)
        }
    }

    async fn do_request<B, Q>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        query: Option<&Q>,
    ) -> Result<()>
    where
        B: Serialize + ?Sized,
        Q: Serialize + ?Sized,
    {
        self.build_req(method, path, body, query)
            .await?
            .send()
            .await
            .context("Failed to send request")?
            .error_for_status()
            .context("Server returned error status")?;
        Ok(())
    }

    async fn build_req<B, Q>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        query: Option<&Q>,
    ) -> Result<reqwest::RequestBuilder, anyhow::Error>
    where
        B: Serialize + ?Sized,
        Q: Serialize + ?Sized,
    {
        let url = format!("{}/{}", self.endpoint, path);
        let mut req = self.with_auth(self.client.request(method, url)).await?;
        if let Some(b) = body {
            req = req.json(b);
        }
        if let Some(q) = query {
            req = req.query(q);
        }
        Ok(req)
    }

    async fn req_val<T, B, Q>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        query: Option<&Q>,
    ) -> Result<T>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
        Q: Serialize + ?Sized,
    {
        self.build_req(method, path, body, query)
            .await?
            .send()
            .await
            .context("Failed to send request")?
            .error_for_status()
            .context("Server returned error status")?
            .json()
            .await
            .context("Failed to parse response")
    }

    async fn req<T, B, Q>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        query: Option<&Q>,
    ) -> Result<Option<T>>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
        Q: Serialize + ?Sized,
    {
        let resp = self
            .build_req(method, path, body, query)
            .await?
            .send()
            .await
            .context("Failed to send request")?;
        match resp.status() {
            reqwest::StatusCode::NOT_FOUND => Ok(None),
            _ => resp
                .error_for_status()
                .context("Server returned error status")?
                .json()
                .await
                .context("Failed to parse response"),
        }
    }

    pub async fn delete_group(
        &self,
        group_id: &Uuid,
        req: Option<&DeleteGroupRequest>,
    ) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("groups/{}", group_id),
            req,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn delete_workspace(
        &self,
        workspace_id: &Uuid,
        req: Option<&DeleteWorkspaceRequest>,
    ) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("workspaces/{}", workspace_id),
            req,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn add_thread_member(&self, thread_id: &Uuid, user_id: &Uuid) -> Result<()> {
        self.do_request(
            Method::POST,
            &format!("threads/{}/members/{}", thread_id, user_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn remove_thread_member(&self, thread_id: &Uuid, user_id: &Uuid) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("threads/{}/members/{}", thread_id, user_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn create_thread(&self, thread: &Thread) -> Result<()> {
        self.do_request(
            Method::POST,
            &format!("threads/{}", thread.id),
            Some(thread),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn delete_thread(&self, thread_id: &Uuid) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("threads/{}", thread_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn add_workspace_member(
        &self,
        workspace_id: &Uuid,
        member: &WorkspaceMember,
    ) -> Result<()> {
        self.do_request(
            Method::PUT,
            &format!("workspaces/{}/members/{}", workspace_id, member.member_id,),
            Some(member),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn add_group_member(&self, group_id: &Uuid, member: &GroupMember) -> Result<()> {
        self.do_request(
            Method::PUT,
            &format!("groups/{}/members/{}", group_id, member.user_id),
            Some(member),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn remove_group_member(&self, group_id: &Uuid, user_id: &Uuid) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("groups/{}/members/{}", group_id, user_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn remove_workspace_member(
        &self,
        workspace_id: &Uuid,
        member_id: &Uuid,
    ) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("workspaces/{}/members/{}", workspace_id, member_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_thread(&self, id: &Uuid) -> Result<Option<Thread>> {
        self.req(
            Method::GET,
            &format!("threads/{}", id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn list_threads(
        &self,
        pagination: Option<PaginationParams>,
    ) -> Result<ListThreadsResponse> {
        self.req_val(
            Method::GET,
            "/threads",
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }

    pub async fn create_workspace(&self, req: &CreateWorkspaceRequest) -> Result<Workspace> {
        self.req_val(
            Method::POST,
            &format!("workspaces/{}", req.workspace.id),
            Some(req),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn create_group(&self, req: &Group) -> Result<Group> {
        self.req_val(
            Method::POST,
            &format!("groups/{}", req.id),
            Some(req),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_workspace_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<GetWorkspaceStorageResponse> {
        self.req_val(
            Method::GET,
            &format!("workspaces/{}/storage", workspace_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_workspace_sources_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<WorkspaceStorage> {
        self.req_val(
            Method::GET,
            &format!("workspaces/{}/storage/sources", workspace_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_workspace_thumbnail_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<WorkspaceStorage> {
        self.req_val(
            Method::GET,
            &format!("workspaces/{}/storage/thumbnails", workspace_id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn lookup_workspaces(&self, workspace_ids: &[Uuid]) -> Result<Vec<Workspace>> {
        self.req_val(
            Method::POST,
            "lookup_workspaces",
            Some(workspace_ids),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn create_message(&self, message: &Message) -> Result<()> {
        self.do_request(Method::POST, "messages", Some(message), Option::<&()>::None)
            .await
    }

    pub async fn list_thread_messages(
        &self,
        thread_id: &Uuid,
        opts: Option<PaginationParams>,
    ) -> Result<ListThreadMessagesResponse> {
        self.req_val(
            Method::GET,
            &format!("threads/{}/messages", thread_id),
            Option::<&()>::None,
            opts.as_ref(),
        )
        .await
    }

    pub async fn is_thread_visible_to(&self, thread_id: &Uuid, user_id: Uuid) -> Result<bool> {
        let resp: IsThreadVisibleToResponse = self
            .req_val(
                Method::GET,
                &format!("threads/{}/visible", thread_id),
                Option::<&()>::None,
                Some(&IsThreadVisibleToRequest { user_id }),
            )
            .await?;
        Ok(resp.visible)
    }

    pub async fn is_user_in_workspace(&self, workspace_id: &Uuid, user_id: &Uuid) -> Result<bool> {
        let resp: IsUserInWorkspaceResponse = self
            .req_val(
                Method::GET,
                &format!("workspaces/{}/members/{}", workspace_id, user_id),
                Option::<&()>::None,
                Option::<&()>::None,
            )
            .await?;
        Ok(resp.is_member)
    }

    pub async fn is_user_in_workspaces(
        &self,
        workspace_ids: Vec<Uuid>,
        user_id: Uuid,
    ) -> Result<bool> {
        let resp: IsUserInWorkspaceResponse = self
            .req_val(
                Method::POST,
                "is_user_in_workspaces",
                Some(&IsUserInWorkspacesRequest {
                    user_id,
                    workspace_ids,
                }),
                Option::<&()>::None,
            )
            .await?;
        Ok(resp.is_member)
    }

    pub async fn list_thread_members(
        &self,
        thread_id: &Uuid,
        pagination: Option<PaginationParams>,
    ) -> Result<ListThreadMembersResponse> {
        self.req_val(
            Method::GET,
            &format!("threads/{}/members", thread_id),
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }

    pub async fn lookup_agent(&self, name: &str) -> Result<Option<Uuid>> {
        self.req(
            Method::GET,
            &format!("lookup_agent/{}", name),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn get_agent(&self, id: &Uuid) -> Result<Option<Agent>> {
        self.req(
            Method::GET,
            &format!("agents/{}", id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn create_agent(&self, agent: &Agent) -> Result<Agent> {
        self.req_val(
            Method::PUT,
            &format!("agents/{}", agent.id),
            Some(agent),
            Option::<&()>::None,
        )
        .await
    }

    pub async fn delete_agent(&self, id: &Uuid) -> Result<()> {
        self.do_request(
            Method::DELETE,
            &format!("agents/{}", id),
            Option::<&()>::None,
            Option::<&()>::None,
        )
        .await
    }

    pub async fn list_agents(
        &self,
        pagination: Option<PaginationParams>,
    ) -> Result<ListAgentsResponse> {
        self.req_val(
            Method::GET,
            "agents",
            Option::<&()>::None,
            pagination.as_ref(),
        )
        .await
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListThreadMembersResponse {
    pub items: Vec<MemberReferenceItem>,
    pub page: i64,
    pub limit: i64,
    pub full_count: i64,
    pub truncated: bool,
}

#[derive(Serialize, Deserialize)]
pub struct IsThreadVisibleToRequest {
    #[serde(rename = "u")]
    pub user_id: Uuid,
}

#[derive(Serialize, Deserialize)]
pub struct IsThreadVisibleToResponse {
    /// Whether the thread is visible to the user.
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum MemberType {
    #[serde(rename = "user")]
    User,
    #[serde(rename = "group")]
    Group,
}

impl From<&str> for MemberType {
    fn from(s: &str) -> Self {
        match s {
            "user" => MemberType::User,
            "group" => MemberType::Group,
            value => panic!("Invalid value for MemberType: {}", value),
        }
    }
}

impl From<i16> for MemberType {
    fn from(value: i16) -> Self {
        match value {
            0 => MemberType::User,
            1 => MemberType::Group,
            value => panic!("Invalid value for MemberType: {}", value),
        }
    }
}

impl Into<i16> for MemberType {
    fn into(self) -> i16 {
        match self {
            MemberType::User => 0,
            MemberType::Group => 1,
        }
    }
}

impl MemberType {
    pub fn to_str(&self) -> &str {
        match self {
            MemberType::User => "user",
            MemberType::Group => "group",
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct ListThreadMembersParams {
    #[serde(flatten, default)]
    pub pagination: PaginationParams,

    #[serde(rename = "t", skip_serializing_if = "Option::is_none")]
    pub member_type: Option<MemberType>,
}

fn opt_uuid<'de, D>(d: D) -> Result<Option<Uuid>, D::Error>
where
    D: Deserializer<'de>,
{
    let s: Option<String> = Option::deserialize(d)?;
    match s.as_deref() {
        None | Some("") => Ok(None),
        Some(v) => Uuid::parse_str(v)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

fn opt_i64<'de, D>(d: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let s: Option<String> = Option::deserialize(d)?;
    match s.as_deref() {
        None | Some("") => Ok(None),
        Some(v) => v.parse::<i64>().map(Some).map_err(serde::de::Error::custom),
    }
}

#[derive(Serialize, Clone, Deserialize, Default, Debug)]
pub struct PaginationParams {
    /// The page number, starting from 1. Optional.
    #[serde(
        rename = "p",
        default,
        deserialize_with = "opt_i64",
        skip_serializing_if = "Option::is_none"
    )]
    pub page: Option<i64>,

    /// The number of items per page. Optional.
    #[serde(
        rename = "l",
        default,
        deserialize_with = "opt_i64",
        skip_serializing_if = "Option::is_none"
    )]
    pub limit: Option<i64>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct ListUserGroupsParams {
    #[serde(flatten, default)]
    pub pagination: PaginationParams,

    #[serde(
        rename = "u",
        default,
        deserialize_with = "opt_uuid",
        skip_serializing_if = "Option::is_none"
    )]
    pub user_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct ListUserWorkspacesParams {
    #[serde(flatten, default)]
    pub pagination: PaginationParams,

    #[serde(rename = "u", skip_serializing_if = "Option::is_none")]
    pub user_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize)]
pub struct ListThreadMessagesResponse {
    /// The messages in the thread.
    pub items: Vec<Message>,

    /// The total number of messages in the thread.
    pub full_count: i64,

    /// Whether the results are truncated.
    pub truncated: bool,

    /// The current page number.
    pub page: i64,

    /// The number of messages per page. May be less than the requested limit.
    pub limit: i64,
}

#[derive(Serialize, Deserialize)]
pub struct IsUserInWorkspaceResponse {
    pub is_member: bool,
}

#[derive(Serialize, Deserialize)]
pub struct IsUserInWorkspacesRequest {
    pub user_id: Uuid,
    pub workspace_ids: Vec<Uuid>,
}

#[derive(Serialize, Deserialize)]
pub struct IsUserInGroupResponse {
    pub is_member: bool,
}

#[derive(Serialize, Deserialize)]
pub struct CreateWorkspaceRequest {
    pub workspace: Workspace,
    pub source_storage: WorkspaceStorage,
    pub thumbnail_storage: WorkspaceStorage,
}

#[derive(Serialize, Deserialize)]
pub struct DeleteThreadRequest {
    pub deleter_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize)]
pub struct DeleteWorkspaceRequest {
    pub deleter_id: Option<Uuid>,
}

#[derive(Serialize, Deserialize)]
pub struct DeleteGroupRequest {
    pub deleter_id: Option<Uuid>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct WorkspaceMember {
    pub member_type: MemberType,
    pub member_id: Uuid,
    pub joined_at: i64,
    pub permissions: WorkspacePermissions,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WorkspacePermissions {
    ReadOnly,
    ReadWrite,
    AgentReadOnly,
    Admin,
}

impl Serialize for WorkspacePermissions {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            WorkspacePermissions::ReadOnly => serializer.serialize_str("ro"),
            WorkspacePermissions::ReadWrite => serializer.serialize_str("rw"),
            WorkspacePermissions::AgentReadOnly => serializer.serialize_str("aro"),
            WorkspacePermissions::Admin => serializer.serialize_str("admin"),
        }
    }
}

impl<'de> Deserialize<'de> for WorkspacePermissions {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        match s.as_str() {
            "ro" => Ok(WorkspacePermissions::ReadOnly),
            "rw" => Ok(WorkspacePermissions::ReadWrite),
            "aro" => Ok(WorkspacePermissions::AgentReadOnly),
            "admin" => Ok(WorkspacePermissions::Admin),
            value => Err(serde::de::Error::custom(format!(
                "Invalid value for WorkspacePermissions: {}",
                value
            ))),
        }
    }
}

impl From<&str> for WorkspacePermissions {
    fn from(s: &str) -> Self {
        match s {
            "ro" => WorkspacePermissions::ReadOnly,
            "rw" => WorkspacePermissions::ReadWrite,
            "aro" => WorkspacePermissions::AgentReadOnly,
            "admin" => WorkspacePermissions::Admin,
            value => panic!("Invalid value for WorkspacePermissions: {}", value),
        }
    }
}

impl Into<i16> for WorkspacePermissions {
    fn into(self) -> i16 {
        match self {
            WorkspacePermissions::ReadOnly => 0,
            WorkspacePermissions::ReadWrite => 1,
            WorkspacePermissions::AgentReadOnly => 2,
            WorkspacePermissions::Admin => 3,
        }
    }
}

impl From<i16> for WorkspacePermissions {
    fn from(value: i16) -> Self {
        match value {
            0 => WorkspacePermissions::ReadOnly,
            1 => WorkspacePermissions::ReadWrite,
            2 => WorkspacePermissions::AgentReadOnly,
            3 => WorkspacePermissions::Admin,
            value => panic!("Invalid value for WorkspacePermissions: {}", value),
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct AddGroupMemberRequest {
    #[serde(rename = "r", default)]
    pub role: GroupRole,
}

#[derive(Serialize, Deserialize)]
pub struct UserGroupMembership {
    pub group: Group,

    pub joined_at: i64,

    pub role: GroupRole,
}

impl UserGroupMembership {
    pub fn from(row: postgres::Row) -> Self {
        Self {
            group: Group::from(&row),
            joined_at: row.get("joined_at"),
            role: row.get::<_, i16>("permissions").into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct ListUserWorkspaceIDs {
    #[serde(rename = "u")]
    pub user_id: Uuid,
}

#[derive(Serialize, Deserialize)]
pub struct UserWorkspaceMembership {
    pub workspace: Workspace,

    pub joined_at: i64,

    pub permissions: WorkspacePermissions,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub via_group_id: Option<Uuid>,
}

impl UserWorkspaceMembership {
    pub fn from(row: postgres::Row) -> Self {
        Self {
            workspace: Workspace::from(&row),
            joined_at: row.get("joined_at"),
            permissions: row.get::<_, i16>("permissions").into(),
            via_group_id: row.get("via_group_id"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Agent {
    pub id: Uuid,

    pub name: String,

    pub endpoint: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub annotations: Option<serde_json::Value>,

    pub created_at: i64,

    pub creator_id: Uuid,

    pub updated_at: i64,

    pub updater_id: Uuid,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListAgentsResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<Agent>,

    /// True if there are more results available.
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListGroupsResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<Group>,

    /// True if there are more results available.
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListWorkspacesResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<Workspace>,

    /// True if there are more results available.
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListThreadsResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<Thread>,

    /// True if there are more results available.
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListGroupMembersResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<GroupMember>,

    /// True if there are more results available.
    pub truncated: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ListWorkspaceMembersResponse {
    pub full_count: i64,

    pub page: i64,

    pub limit: i64,

    pub items: Vec<WorkspaceMember>,

    /// True if there are more results available.
    pub truncated: bool,
}
