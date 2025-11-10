use crate::{
    client::{
        Agent, GetWorkspaceStorageResponse, Group, GroupMember, GroupRole, ListAgentsResponse,
        ListGroupMembersResponse, ListGroupsResponse, ListThreadMembersResponse,
        ListThreadMessagesResponse, ListThreadsResponse, ListWorkspaceMembersResponse,
        ListWorkspacesResponse, MemberType, UserGroupMembership, UserWorkspaceMembership,
        Workspace, WorkspaceMember, WorkspacePermissions, WorkspaceStorage,
    },
    db::{Database, SearchResultItem, SearchResults},
};
use anyhow::{Context, Result};
use async_trait::async_trait;
use deadpool_postgres::Pool;
use postgres::Statement;
use postgres_types::{Json, ToSql};
use synapse_common::{
    args::DatabaseArgs,
    types::{MemberReference, MemberReferenceItem, Message, Thread},
};
use tokio_postgres::{Row, Transaction};
use uuid::Uuid;

const USER_REF: i16 = 0;
const GROUP_REF: i16 = 1;

use super::sql;

fn map_agent(row: Row) -> Agent {
    Agent {
        id: row.get("id"),
        name: row.get("name"),
        endpoint: row.get("endpoint"),
        annotations: row.get("annotations"),
        description: row.get("description"),
        created_at: row.get("created_at"),
        creator_id: row.get("creator_id"),
        updated_at: row.get("updated_at"),
        updater_id: row.get("updater_id"),
    }
}

fn map_thread(row: Row) -> Thread {
    Thread {
        id: row.get("id"),
        creator_id: row.get("creator_id"),
        created_at: row.get("created_at"),
        title: row.get("title"),
        deleted_at: row.get("deleted_at"),
    }
}

fn map_workspace_member(row: tokio_postgres::Row) -> WorkspaceMember {
    WorkspaceMember {
        member_id: row.get("member_id"),
        member_type: MemberType::from(row.get::<_, i16>("member_type")),
        permissions: WorkspacePermissions::from(row.get::<_, i16>("perm")),
        joined_at: row.get("joined_at"),
    }
}

fn map_group(row: tokio_postgres::Row) -> Group {
    Group {
        annotations: row.get("annotations"),
        created_at: row.get("created_at"),
        creator_id: row.get("creator_id"),
        id: row.get("id"),
        description: row.get("description"),
        name: row.get("name"),
    }
}

fn map_group_member(row: tokio_postgres::Row) -> GroupMember {
    GroupMember {
        user_id: row.get("user_id"),
        joined_at: row.get("joined_at"),
        role: GroupRole::from(row.get::<_, i16>("user_role")),
    }
}

fn map_workspace_sources_storage(row: tokio_postgres::Row) -> WorkspaceStorage {
    WorkspaceStorage {
        bucket: row.get("source_bucket"),
        endpoint: row.get("source_endpoint"),
        region: row.get("source_region"),
        access_key_id: row.get("source_access_key_id"),
        secret_access_key: row.get("source_secret_access_key"),
    }
}

fn map_workspace_thumbnail_storage(row: tokio_postgres::Row) -> WorkspaceStorage {
    WorkspaceStorage {
        bucket: row.get("thumbnail_bucket"),
        endpoint: row.get("thumbnail_endpoint"),
        region: row.get("thumbnail_region"),
        access_key_id: row.get("thumbnail_access_key_id"),
        secret_access_key: row.get("thumbnail_secret_access_key"),
    }
}

fn map_workspace(row: tokio_postgres::Row) -> Workspace {
    Workspace {
        description: row.get("description"),
        id: row.get("id"),
        name: row.get("name"),
        annotations: row.get("annotations"),
        created_at: row.get("created_at"),
        creator_id: row.get("creator_id"),
        updated_at: row.get("updated_at"),
        updater_id: row.get("updater_id"),
    }
}

fn map_message(row: Row) -> Message {
    Message {
        id: row.get("id"),
        thread_id: row.get("thread_id"),
        sender_id: row.get("sender_id"),
        sender_display_name: row.get("sender_display_name"),
        sender_avatar_url: row.get("sender_avatar_url"),
        timestamp: row.get("created_at"),
        reply_to: row.get("reply_to"),
        content: row.get("content"),
        response_meta: row
            .get::<_, Option<serde_json::Value>>("response_meta")
            .map(|v| {
                serde_json::from_value(v)
                    .expect("Failed to deserialize response_meta from database")
            }),
    }
}

#[derive(Clone)]
pub struct PostgresDatabase {
    pub pool: Pool,
}

impl PostgresDatabase {
    async fn get(&self) -> Result<deadpool_postgres::Object> {
        self.pool
            .get()
            .await
            .context("Failed to get database connection")
    }

    async fn do_insert_thread(
        &self,
        stmt: &Statement,
        tx: &mut Transaction<'_>,
        thread: &Thread,
    ) -> Result<()> {
        tx.execute(
            stmt,
            &[
                &thread.id,
                &thread.creator_id,
                &thread.created_at,
                &thread.title,
                &thread.deleted_at,
            ],
        )
        .await?;
        Ok(())
    }

    async fn do_insert_thread_member(
        &self,
        stmt: &Statement,
        tx: &mut Transaction<'_>,
        thread_id: &Uuid,
        member: &MemberReference,
    ) -> Result<()> {
        let (ty, ref_id) = match member {
            MemberReference::User(id) => (USER_REF, id),
            MemberReference::Group(id) => (GROUP_REF, id),
        };
        let joined_at = chrono::Utc::now().timestamp_millis();
        tx.execute(stmt, &[&ty, &thread_id, ref_id, &joined_at])
            .await?;
        Ok(())
    }
}

#[async_trait]
impl Database for PostgresDatabase {
    async fn init(args: &DatabaseArgs) -> Result<Self> {
        if args.db == "postgres" {
            let db = crate::db::postgres::init_postgres(args.postgres.clone()).await;
            Ok(db)
        } else {
            panic!("Unsupported database type")
        }
    }

    async fn lookup_agent(&self, agent_name: &str) -> Result<Option<Uuid>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_AGENT).await?;
        let item = tx
            .query_opt(&stmt, &[&agent_name])
            .await
            .context("Failed to lookup agent")?
            .map(|row| row.get("id"));
        tx.commit().await?;
        Ok(item)
    }

    async fn get_agent(&self, id: &Uuid) -> Result<Option<Agent>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::GET_AGENT)
            .await
            .context("Failed to prepare statement")?;
        let item = tx
            .query_opt(&stmt, &[id])
            .await
            .context("Failed to get agent")?
            .map(map_agent);
        tx.commit().await?;
        Ok(item)
    }

    async fn list_agents(&self, page: i64, limit: i64) -> Result<ListAgentsResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_AGENTS).await?;
        let list_stmt = tx.prepare_cached(sql::LIST_AGENTS).await?;
        let full_count = tx.query_one(&count_stmt, &[]).await?.get("full_count");
        let items = tx
            .query(&list_stmt, &[&((page - 1) * limit), &limit])
            .await
            .context("Failed to list agents")?
            .into_iter()
            .map(map_agent)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(ListAgentsResponse {
            full_count,
            page,
            limit,
            items,
            truncated: (full_count > page * limit),
        })
    }

    async fn create_agent(&self, agent: &Agent) -> Result<Agent> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::CREATE_AGENT).await?;
        let row = tx
            .query_one(
                &stmt,
                &[
                    &agent.id,
                    &agent.name,
                    &agent.endpoint,
                    &agent.annotations,
                    &agent.description,
                    &agent.created_at,
                    &agent.creator_id,
                    &agent.updated_at,
                    &agent.updater_id,
                ],
            )
            .await
            .context("Failed to create agent")?;
        Ok(map_agent(row))
    }

    async fn delete_agent(&self, id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::DELETE_AGENT).await?;
        tx.execute(&stmt, &[id]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_user_workspaces(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<UserWorkspaceMembership>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LIST_USER_WORKSPACES).await?;
        let items = tx
            .query(&stmt, &[user_id, &((page - 1) * limit), &limit])
            .await
            .context("Failed to list user workspaces")?
            .into_iter()
            .map(UserWorkspaceMembership::from)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    async fn list_user_groups(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<UserGroupMembership>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LIST_USER_GROUPS).await?;
        let items = tx
            .query(&stmt, &[user_id, &((page - 1) * limit), &limit])
            .await
            .context("Failed to list user groups")?
            .into_iter()
            .map(UserGroupMembership::from)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    async fn lookup_group(&self, group_name: &str) -> Result<Option<Uuid>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_GROUP).await?;
        let item = tx
            .query_opt(&stmt, &[&group_name])
            .await
            .context("Failed to lookup group")?
            .map(|row| row.get("id"));
        tx.commit().await?;
        Ok(item)
    }

    async fn lookup_workspace(&self, workspace_name: &str) -> Result<Option<Uuid>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_WORKSPACE).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_name])
            .await
            .context("Failed to lookup workspaces")?
            .map(|row| row.get("id"));
        tx.commit().await?;
        Ok(item)
    }

    async fn add_group_member(
        &self,
        group_id: &Uuid,
        user_id: &Uuid,
        role: GroupRole,
    ) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        let role: i16 = role.into();
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::ADD_GROUP_MEMBER).await?;
        tx.execute(&stmt, &[group_id, user_id, &role, &now]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn remove_group_member(&self, group_id: &Uuid, user_id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::REMOVE_GROUP_MEMBER).await?;
        tx.execute(&stmt, &[group_id, user_id]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_groups(&self, page: i64, limit: i64) -> Result<ListGroupsResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_GROUPS).await?;
        let full_count = tx.query_one(&count_stmt, &[]).await?.get("full_count");
        let list_stmt = tx.prepare_cached(sql::LIST_GROUPS).await?;
        let items = tx
            .query(&list_stmt, &[&((page - 1) * limit), &limit])
            .await
            .context("Failed to list groups")?
            .into_iter()
            .map(map_group)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(ListGroupsResponse {
            full_count,
            page,
            limit,
            items,
            truncated: (full_count > page * limit),
        })
    }

    async fn get_group_by_name(&self, group_name: &str) -> Result<Option<Group>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_GROUP_BY_NAME).await?;
        let item = tx
            .query_opt(&stmt, &[&group_name])
            .await
            .context("Failed to get group by name")?
            .map(map_group);
        tx.commit().await?;
        Ok(item)
    }

    async fn is_user_in_group(&self, group_id: &Uuid, user_id: &Uuid) -> Result<bool> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::IS_USER_IN_GROUP).await?;
        let item = tx.query_opt(&stmt, &[group_id, user_id]).await?.is_some();
        tx.commit().await?;
        Ok(item)
    }

    async fn list_group_members(
        &self,
        group_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListGroupMembersResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_GROUP_MEMBERS).await?;
        let full_count: i64 = tx
            .query_one(&count_stmt, &[&group_id])
            .await?
            .get("full_count");
        let list_stmt = tx.prepare_cached(sql::LIST_GROUP_MEMBERS).await?;
        let items = tx
            .query(&list_stmt, &[&group_id, &((page - 1) * limit), &limit])
            .await
            .context("Failed to list group members")?
            .into_iter()
            .map(map_group_member)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(ListGroupMembersResponse {
            items,
            page,
            limit,
            full_count,
            truncated: (full_count > page * limit),
        })
    }

    async fn create_group(&self, group: &Group) -> Result<Group> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let create_stmt = tx
            .prepare_cached(sql::CREATE_GROUP)
            .await
            .context("Failed to prepare create group statement")?;
        let add_member_stmt = tx
            .prepare_cached(sql::ADD_GROUP_MEMBER)
            .await
            .context("Failed to prepare add group member statement")?;
        let row = tx
            .query_one(
                &create_stmt,
                &[
                    &group.id,
                    &group.name,
                    &group.created_at,
                    &group.creator_id,
                    &group.description,
                    &group.annotations,
                ],
            )
            .await
            .context("Failed to create group")?;
        if !group.creator_id.is_nil() {
            // Add the creator as an admin member of the group.
            // If the creator_id is nil, as is the case with non-authenticated requests
            // made from the clibox, we skip this step. No reason to have a nil member.
            tx.execute(
                &add_member_stmt,
                &[
                    &group.id,
                    &group.creator_id,
                    &Into::<i16>::into(GroupRole::Admin),
                    &group.created_at,
                ],
            )
            .await
            .context("Failed to add group member")?;
        }
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(map_group(row))
    }

    async fn delete_group(&self, group_id: &Uuid, deleter_id: Option<&Uuid>) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::DELETE_GROUP).await?;
        let now = chrono::Utc::now().timestamp_millis();
        tx.execute(&stmt, &[group_id, &now, &deleter_id]).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn get_group(&self, group_id: &Uuid) -> Result<Option<Group>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::GET_GROUP)
            .await
            .context("Failed to prepare statement")?;
        let item = tx
            .query_opt(&stmt, &[group_id])
            .await
            .context("Failed to get group")?
            .map(map_group);
        tx.commit().await?;
        Ok(item)
    }

    async fn is_user_in_workspace(&self, workspace_id: &Uuid, user_id: &Uuid) -> Result<bool> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::IS_USER_IN_WORKSPACE).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id, &user_id])
            .await
            .context("Failed to check if user is in workspace")?
            .is_some();
        tx.commit().await?;
        Ok(item)
    }

    async fn add_workspace_member(
        &self,
        workspace_id: &Uuid,
        member: &WorkspaceMember,
    ) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::ADD_WORKSPACE_MEMBER).await?;
        let now = chrono::Utc::now().timestamp_millis();
        tx.execute(
            &stmt,
            &[
                &workspace_id,
                &member.member_id,
                &Into::<i16>::into(member.member_type),
                &Into::<i16>::into(member.permissions),
                &now,
            ],
        )
        .await
        .context("Failed to add workspace member tx")?;
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(())
    }

    async fn create_workspace(
        &self,
        workspace: &Workspace,
        source_storage: &WorkspaceStorage,
        thumbnail_storage: &WorkspaceStorage,
    ) -> Result<Workspace> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let create_stmt = tx.prepare_cached(sql::CREATE_WORKSPACE).await?;
        let add_member_stmt = tx.prepare_cached(sql::ADD_WORKSPACE_MEMBER).await?;
        let row = tx
            .query_one(
                &create_stmt,
                &[
                    &workspace.id,
                    &workspace.name,
                    &workspace.description,
                    &workspace.annotations,
                    &workspace.updated_at,
                    &workspace.updater_id,
                    &source_storage.bucket,
                    &source_storage.endpoint,
                    &source_storage.region,
                    &source_storage.access_key_id,
                    &source_storage.secret_access_key,
                    &thumbnail_storage.bucket,
                    &thumbnail_storage.endpoint,
                    &thumbnail_storage.region,
                    &thumbnail_storage.access_key_id,
                    &thumbnail_storage.secret_access_key,
                ],
            )
            .await
            .context("Failed to create workspace")?;
        let now = chrono::Utc::now().timestamp_millis();
        if !workspace.creator_id.is_nil() {
            tx.execute(
                &add_member_stmt,
                &[
                    &workspace.id,
                    &workspace.creator_id,
                    &Into::<i16>::into(MemberType::User),
                    &Into::<i16>::into(WorkspacePermissions::Admin),
                    &now,
                ],
            )
            .await
            .context("Failed to add workspace member tx")?;
        }
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(map_workspace(row))
    }

    async fn delete_workspace(&self, id: &Uuid, deleter_id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::DELETE_WORKSPACE).await?;
        let now = chrono::Utc::now().timestamp_millis();
        tx.execute(&stmt, &[&id, &now, deleter_id])
            .await
            .context("Failed to delete workspace")?;
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(())
    }

    async fn get_workspace_member(
        &self,
        workspace_id: &Uuid,
        member_id: &Uuid,
    ) -> Result<Option<WorkspaceMember>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_WORKSPACE_MEMBER).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id, &member_id])
            .await
            .context("Failed to get workspace member")?
            .map(map_workspace_member);
        tx.commit().await?;
        Ok(item)
    }

    async fn get_group_member(
        &self,
        group_id: &Uuid,
        user_id: &Uuid,
    ) -> Result<Option<GroupMember>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_GROUP_MEMBER).await?;
        let item = tx
            .query_opt(&stmt, &[&group_id, &user_id])
            .await
            .context("Failed to get group member")?
            .map(map_group_member);
        tx.commit().await?;
        Ok(item)
    }

    async fn list_workspace_members(
        &self,
        workspace_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListWorkspaceMembersResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count = tx.prepare_cached(sql::COUNT_WORKSPACE_MEMBERS).await?;
        let full_count: i64 = tx
            .query_one(&count, &[&workspace_id])
            .await?
            .get("full_count");
        let list = tx.prepare_cached(sql::LIST_WORKSPACE_MEMBERS).await?;
        let items = tx
            .query(&list, &[&workspace_id, &((page - 1) * limit), &limit])
            .await
            .context("Failed to list workspace members")?
            .into_iter()
            .map(map_workspace_member)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(ListWorkspaceMembersResponse {
            items,
            page,
            limit,
            full_count,
            truncated: (full_count > page * limit),
        })
    }

    async fn list_workspaces(&self, page: i64, limit: i64) -> Result<ListWorkspacesResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_WORKSPACES).await?;
        let full_count: i64 = tx.query_one(&count_stmt, &[]).await?.get("full_count");
        let list_stmt = tx.prepare_cached(sql::LIST_WORKSPACES).await?;
        let items = tx
            .query(&list_stmt, &[&((page - 1) * limit), &limit])
            .await
            .context("Failed to list workspaces")?
            .into_iter()
            .map(map_workspace)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(ListWorkspacesResponse {
            full_count,
            page,
            limit,
            items,
            truncated: (full_count > page * limit),
        })
    }

    async fn get_workspace(&self, workspace_id: &Uuid) -> Result<Option<Workspace>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_WORKSPACE).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id])
            .await
            .context("Failed to get workspace")?
            .map(map_workspace);
        tx.commit().await?;
        Ok(item)
    }

    async fn get_workspace_by_name(&self, workspace_name: &str) -> Result<Option<Workspace>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_WORKSPACE_BY_NAME).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_name])
            .await
            .context("Failed to get workspace")?
            .map(map_workspace);
        tx.commit().await?;
        Ok(item)
    }

    async fn get_workspace_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<GetWorkspaceStorageResponse>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_WORKSPACE_STORAGE).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id])
            .await
            .context("Failed to get workspace storage")?
            .map(|row| GetWorkspaceStorageResponse {
                sources: map_workspace_sources_storage(row.clone()),
                thumbnails: map_workspace_thumbnail_storage(row),
            });
        tx.commit().await?;
        Ok(item)
    }

    async fn get_workspace_sources_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<WorkspaceStorage>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::GET_WORKSPACE_SOURCES_STORAGE)
            .await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id])
            .await
            .context("Failed to get workspace sources storage")?
            .map(map_workspace_sources_storage);
        tx.commit().await?;
        Ok(item)
    }

    async fn get_workspace_thumbnail_storage(
        &self,
        workspace_id: &Uuid,
    ) -> Result<Option<WorkspaceStorage>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::GET_WORKSPACE_THUMBNAIL_STORAGE)
            .await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id])
            .await
            .context("Failed to get workspace thumbnail storage")?
            .map(map_workspace_thumbnail_storage);
        tx.commit().await?;
        Ok(item)
    }

    async fn lookup_workspaces(&self, workspace_ids: &[Uuid]) -> Result<Vec<Workspace>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_WORKSPACES).await?;
        let items = tx
            .query(&stmt, &[&workspace_ids])
            .await
            .context("Failed to lookup workspaces")?
            .into_iter()
            .map(map_workspace)
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(items)
    }

    async fn list_user_workspace_ids(&self, user_id: &Uuid) -> Result<Vec<Uuid>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::LIST_USER_WORKSPACE_IDS).await?;
        let items = tx
            .query(&stmt, &[user_id])
            .await
            .context("Failed to lookup workspaces")?
            .into_iter()
            .map(|row| row.get("id"))
            .collect::<Vec<_>>();
        tx.commit().await?;
        Ok(items)
    }

    async fn remove_workspace_member(&self, workspace_id: &Uuid, member_id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::REMOVE_WORKSPACE_MEMBER).await?;
        tx.execute(&stmt, &[&workspace_id, &member_id])
            .await
            .context("Failed to remove workspace member")?;
        tx.commit().await?;
        Ok(())
    }

    async fn search_messages(
        &self,
        query: &str,
        page: i64,
        limit: i64,
        positional_awareness: bool,
    ) -> Result<SearchResults> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let offset = (page - 1) * limit;
        let stmt = if positional_awareness {
            tx.prepare_cached(sql::SEARCH_MESSAGES_UNSTRIPPED).await
        } else {
            tx.prepare_cached(sql::SEARCH_MESSAGES_STRIPPED).await
        }
        .context("Failed to prepare statement")?;
        let mut full_count: Option<i64> = None;
        let items = tx
            .query(&stmt, &[&query, &offset, &limit])
            .await?
            .into_iter()
            .map(|row| {
                let headline: String = row.get("headline");
                let rank: f64 = row.get("rank");
                full_count = row.get("full_count");
                SearchResultItem {
                    message: map_message(row),
                    headline,
                    rank,
                }
            })
            .collect();
        tx.commit().await?;
        Ok(SearchResults {
            items,
            full_count: full_count.unwrap_or(0),
        })
    }

    async fn list_threads(&self, page: i64, limit: i64) -> Result<ListThreadsResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_THREADS).await?;
        let full_count: i64 = tx.query_one(&count_stmt, &[]).await?.get("full_count");
        let list_stmt = tx.prepare_cached(sql::LIST_THREADS).await?;
        let items = tx
            .query(&list_stmt, &[&((page - 1) * limit), &limit])
            .await?
            .into_iter()
            .map(map_thread)
            .collect();
        tx.commit().await?;
        Ok(ListThreadsResponse {
            items,
            full_count,
            page,
            limit,
            truncated: (full_count > page * limit),
        })
    }

    async fn get_thread(&self, id: &Uuid) -> Result<Option<Thread>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::GET_THREAD).await?;
        let item = tx.query_opt(&stmt, &[&id]).await?.map(map_thread);
        tx.commit().await?;
        Ok(item)
    }

    async fn thread_exists(&self, id: &Uuid) -> Result<bool> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::THREAD_EXISTS).await?;
        let item = tx.query_opt(&stmt, &[&id]).await?.is_some();
        tx.commit().await?;
        Ok(item)
    }

    async fn list_thread_messages(
        &self,
        id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<ListThreadMessagesResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let count_stmt = tx.prepare_cached(sql::COUNT_THREAD_MESSAGES).await?;
        let full_count: i64 = tx.query_one(&count_stmt, &[&id]).await?.get("full_count");
        let list_stmt = tx.prepare_cached(sql::LIST_THREAD_MESSAGES).await?;
        let items = tx
            .query(&list_stmt, &[&id, &limit, &((page - 1) * limit)])
            .await?
            .into_iter()
            .map(map_message)
            .collect();
        tx.commit().await?;
        Ok(ListThreadMessagesResponse {
            items,
            full_count,
            page,
            limit,
            truncated: (full_count > page * limit),
        })
    }

    async fn create_thread(&self, thread: &Thread, members: &[MemberReference]) -> Result<()> {
        let mut conn = self.get().await?;
        let mut tx = conn.transaction().await?;
        let create_thread = tx.prepare_cached(sql::CREATE_THREAD).await?;
        let create_thread_member = tx.prepare_cached(sql::CREATE_THREAD_MEMBER).await?;
        self.do_insert_thread(&create_thread, &mut tx, thread)
            .await?;
        for member in members {
            self.do_insert_thread_member(&create_thread_member, &mut tx, &thread.id, member)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn delete_thread(&self, id: &Uuid, deleter_id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx.prepare_cached(sql::DELETE_THREAD).await?;
        tx.execute(
            &stmt,
            &[&id, &chrono::Utc::now().timestamp_millis(), deleter_id],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn search_messages_visible_to(
        &self,
        user_id: &Uuid,
        query: &str,
        page: i64,
        limit: i64,
        positional_awareness: bool,
    ) -> Result<SearchResults> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let offset = (page - 1) * limit;
        let stmt = if positional_awareness {
            tx.prepare_cached(sql::SEARCH_MESSAGES_VISIBLE_TO_UNSTRIPPED)
                .await
        } else {
            tx.prepare_cached(sql::SEARCH_MESSAGES_VISIBLE_TO_STRIPPED)
                .await
        }
        .context("Failed to prepare statement")?;
        let mut full_count: Option<i64> = None;
        let items = tx
            .query(&stmt, &[&user_id, &query, &offset, &limit])
            .await?
            .into_iter()
            .map(|row| {
                let headline: String = row.get("headline");
                let rank: f64 = row.get("rank");
                full_count = row.get("full_count");
                SearchResultItem {
                    message: map_message(row),
                    headline,
                    rank,
                }
            })
            .collect();
        tx.commit().await?;
        Ok(SearchResults {
            items,
            full_count: full_count.unwrap_or(0),
        })
    }

    async fn list_threads_visible_to(
        &self,
        user_id: &Uuid,
        page: i64,
        limit: i64,
    ) -> Result<Vec<Thread>> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::LIST_THREADS_VISIBLE_TO)
            .await
            .context("Failed to prepare statement")?;
        let items = tx
            .query(&stmt, &[&user_id, &((page - 1) * limit), &limit])
            .await?
            .into_iter()
            .map(map_thread)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    async fn create_thread_member(&self, thread_id: &Uuid, member: MemberReference) -> Result<()> {
        let mut conn = self.get().await?;
        let mut tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::CREATE_THREAD_MEMBER)
            .await
            .context("Failed to prepare statement")?;
        match self
            .do_insert_thread_member(&stmt, &mut tx, thread_id, &member)
            .await
        {
            Ok(_) => {}
            Err(e) => {
                tx.rollback()
                    .await
                    .with_context(|| format!("Failed to rollback transaction after {}", e))?;
                return Err(e);
            }
        }
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(())
    }

    async fn remove_thread_member(&self, thread_id: &Uuid, member_id: &Uuid) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::REMOVE_THREAD_MEMBER)
            .await
            .context("Failed to prepare statement")?;
        tx.execute(&stmt, &[&thread_id, &member_id]).await?;
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(())
    }

    async fn list_thread_members(
        &self,
        thread_id: &Uuid,
        page: i64,
        limit: i64,
        member_type: Option<MemberType>,
    ) -> Result<ListThreadMembersResponse> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let offset = (page - 1) * limit;
        let ty_val: i16;
        let (list, count, args): (Statement, Statement, Vec<&(dyn ToSql + Sync)>) =
            match member_type {
                Some(member_type) => {
                    ty_val = match member_type {
                        MemberType::User => USER_REF,
                        MemberType::Group => GROUP_REF,
                    };
                    (
                        tx.prepare_cached(sql::LIST_THREAD_MEMBERS_BY_TYPE).await?,
                        tx.prepare_cached(sql::COUNT_THREAD_MEMBERS_BY_TYPE).await?,
                        vec![&thread_id, &offset, &limit, &ty_val],
                    )
                }
                None => (
                    tx.prepare_cached(sql::LIST_THREAD_MEMBERS).await?,
                    tx.prepare_cached(sql::COUNT_THREAD_MEMBERS).await?,
                    vec![&thread_id, &offset, &limit],
                ),
            };
        let full_count = tx.query_one(&count, &args[..]).await?.get("full_count");
        let items = tx.query(&list, &args[..]).await.map(|rows| {
            rows.into_iter()
                .map(|row| {
                    let ty: i16 = row.get("type");
                    let id: Uuid = row.get("ref_id");
                    let joined_at: i64 = row.get("joined_at");
                    let reference = match ty {
                        USER_REF => MemberReference::User(id),
                        GROUP_REF => MemberReference::Group(id),
                        _ => panic!("Invalid member type in database"),
                    };
                    MemberReferenceItem {
                        reference,
                        joined_at,
                    }
                })
                .collect()
        })?;
        tx.commit().await?;
        let truncated = full_count > (page * limit);
        Ok(ListThreadMembersResponse {
            items,
            page,
            limit,
            full_count,
            truncated,
        })
    }

    async fn create_message(&self, message: &Message) -> Result<()> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::CREATE_MESSAGE)
            .await
            .context("Failed to prepare statement")?;
        tx.execute(
            &stmt,
            &[
                &message.id,
                &message.sender_id,
                &message.sender_display_name,
                &message.sender_avatar_url,
                &message.thread_id,
                &message.timestamp,
                &message.content,
                &message.reply_to,
                &message.response_meta.as_ref().map(|m| Json(m)),
            ],
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn is_thread_visible_to(&self, thread_id: &Uuid, user_id: &Uuid) -> Result<bool> {
        let mut conn = self.get().await?;
        let tx = conn.transaction().await?;
        let stmt = tx
            .prepare_cached(sql::IS_THREAD_VISIBLE_TO)
            .await
            .context("Failed to prepare statement")?;
        let item = tx
            .query_opt(&stmt, &[&thread_id, &user_id])
            .await?
            .is_some();
        tx.commit().await?;
        Ok(item)
    }
}
