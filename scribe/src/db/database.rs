use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use synapse_common::{
    args::DatabaseArgs,
    types::{MemberReference, MemberReferenceItem, Message, Thread},
};
use uuid::Uuid;

use crate::client::{
    Agent, GetWorkspaceStorageResponse, Group, GroupMember, GroupRole, ListAgentsResponse,
    ListGroupMembersResponse, ListGroupsResponse, ListThreadMembersResponse,
    ListThreadMessagesResponse, ListThreadsResponse, ListWorkspaceMembersResponse,
    ListWorkspacesResponse, MemberType, UserGroupMembership, UserWorkspaceMembership, Workspace,
    WorkspaceMember, WorkspaceStorage,
};

#[derive(Serialize, Deserialize)]
pub struct SearchResultItem {
    pub message: Message,
    pub headline: String,
    pub rank: f64,
}

#[derive(Serialize, Deserialize)]
pub struct SearchResults {
    pub items: Vec<SearchResultItem>,
    pub full_count: i64,
}

#[async_trait]
pub trait Database: Send + Sync {
    async fn init(args: &DatabaseArgs) -> Result<Self>
    where
        Self: Sized;

    async fn lookup_agent(&self, agent_name: &str) -> Result<Option<Uuid>>;

    async fn get_agent(&self, id: &Uuid) -> Result<Option<Agent>>;

    async fn list_agents(&self, page: i64, limit: i64) -> Result<ListAgentsResponse>;

    async fn create_agent(&self, agent: &Agent) -> Result<Agent>;

    async fn delete_agent(&self, id: &Uuid) -> Result<()>;

    async fn lookup_group(&self, group_name: &str) -> Result<Option<Uuid>>;

    async fn lookup_workspace(&self, workspace_name: &str) -> Result<Option<Uuid>>;

    async fn list_user_workspace_ids(&self, user_id: &Uuid) -> Result<Vec<Uuid>>;

    async fn get_workspace_sources_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<WorkspaceStorage>>;

    async fn add_group_member(
        &self,
        group_id: &Uuid,
        user_id: &Uuid,
        role: GroupRole,
    ) -> Result<()>;

    async fn remove_group_member(&self, group_id: &Uuid, user_id: &Uuid) -> Result<()>;

    async fn get_workspace_thumbnail_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<WorkspaceStorage>>;

    async fn list_user_workspaces(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<UserWorkspaceMembership>>;

    async fn list_user_groups(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<UserGroupMembership>>;

    async fn get_workspace_member(
        &self,
        workspace_id: &Uuid,
        member_id: &Uuid,
    ) -> Result<Option<WorkspaceMember>>;

    async fn get_group_member(
        &self,
        group_id: &Uuid,
        user_id: &Uuid,
    ) -> Result<Option<GroupMember>>;

    async fn list_group_members(
        &self,
        group_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListGroupMembersResponse>;

    async fn get_group_by_name(&self, group_name: &str) -> Result<Option<Group>>;

    async fn list_groups(&self, page: i64, limit: i64) -> Result<ListGroupsResponse>;

    async fn is_user_in_group(&self, group_id: &Uuid, user_id: &Uuid) -> Result<bool>;

    async fn create_group(&self, group: &Group) -> Result<Group>;

    async fn delete_group(&self, group_id: &Uuid, deleter_id: Option<&Uuid>) -> Result<()>;

    async fn get_group(&self, group_id: &Uuid) -> Result<Option<Group>>;

    async fn add_workspace_member(
        &self,
        workspace_id: &Uuid,
        member: &WorkspaceMember,
    ) -> Result<()>;

    async fn create_workspace(
        &self,
        workspace: &Workspace,
        source_storage: &WorkspaceStorage,
        thumbnail_storage: &WorkspaceStorage,
    ) -> Result<Workspace>;

    async fn delete_workspace(&self, id: &Uuid, deleter_id: &Uuid) -> Result<()>;

    async fn list_workspace_members(
        &self,
        workspace_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListWorkspaceMembersResponse>;

    async fn list_workspaces(&self, page: i64, limit: i64) -> Result<ListWorkspacesResponse>;

    async fn is_user_in_workspace(&self, workspace_id: &Uuid, user_id: &Uuid) -> Result<bool>;

    async fn get_workspace(&self, workspace_id: &Uuid) -> Result<Option<Workspace>>;

    async fn get_workspace_by_name(&self, workspace_name: &str) -> Result<Option<Workspace>>;

    async fn get_workspace_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<GetWorkspaceStorageResponse>>;

    async fn lookup_workspaces(&self, workspace_ids: &[Uuid]) -> Result<Vec<Workspace>>;

    async fn remove_workspace_member(&self, workspace_id: &Uuid, user_id: &Uuid) -> Result<()>;

    async fn get_thread(&self, id: &Uuid) -> Result<Option<Thread>>;

    async fn list_threads(&self, page: i64, limit: i64) -> Result<ListThreadsResponse>;

    async fn thread_exists(&self, id: &Uuid) -> Result<bool>;

    async fn search_messages(
        &self,
        query: &str,
        page: i64,
        limit: i64,
        positional_awareness: bool,
    ) -> Result<SearchResults>;

    async fn list_thread_messages(
        &self,
        id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListThreadMessagesResponse>;

    /// For now, make sure to pass the creator as a member.
    /// We might later remove the default behavior of always assuming the creator is a member.
    async fn create_thread(&self, thread: &Thread, members: &[MemberReference]) -> Result<()>;

    async fn delete_thread(&self, id: &Uuid, deleter_id: &Uuid) -> Result<()>;

    async fn search_messages_visible_to(
        &self,
        user_id: &Uuid,
        query: &str,
        page: i64,
        limit: i64,
        positional_awareness: bool,
    ) -> Result<SearchResults>;

    async fn list_threads_visible_to(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<Thread>>;

    async fn create_thread_member(&self, thread_id: &Uuid, member: MemberReference) -> Result<()>;

    async fn remove_thread_member(&self, thread_id: &Uuid, member: &Uuid) -> Result<()>;

    async fn list_thread_members(
        &self,
        thread_id: &Uuid,
        page: i64,
        limit: i64,
        member_type: Option<MemberType>,
    ) -> Result<ListThreadMembersResponse>;

    async fn create_message(&self, message: &Message) -> Result<()>;

    async fn is_thread_visible_to(&self, thread_id: &Uuid, user_id: &Uuid) -> Result<bool>;
}
