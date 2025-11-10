use anyhow::{Context, Result};
use uuid::Uuid;

use crate::client::{Directory, Entity, File, LsResponse, Payload};

mod sql {
    pub const HEAD: &'static str = include_str!("sql/head.sql");
    pub const INIT: &'static str = include_str!("sql/init.sql");
    pub const LOOKUP: &'static str = include_str!("sql/lookup.sql");
    pub const LOOKUP_BY_WORKSPACE: &'static str = include_str!("sql/lookup_by_workspace.sql");
    pub const MARK_DISPATCHED: &'static str = include_str!("sql/mark_dispatched.sql");
    pub const LOOKUP_MULTI: &'static str = include_str!("sql/lookup_multi.sql");
    pub const LOOKUP_MULTI_BY_WORKSPACE: &'static str =
        include_str!("sql/lookup_multi_by_workspace.sql");
    pub const LS: &'static str = include_str!("sql/ls.sql");
    pub const MKDIR: &'static str = include_str!("sql/mkdir.sql");
    pub const MV: &'static str = include_str!("sql/mv.sql");
    pub const RM: &'static str = include_str!("sql/rm.sql");
    pub const TOUCH: &'static str = include_str!("sql/touch.sql");
    pub const COUNT: &'static str = include_str!("sql/count.sql");
}

fn map_entity(row: tokio_postgres::Row) -> Entity {
    Entity {
        meta: crate::client::EntityMeta {
            name: row.get("name"),
            parent: row.get("parent"),
            created_at: row.get("created_at"),
            creator_id: row.get("creator_id"),
            updated_at: row.get("updated_at"),
            updater_id: row.get("updater_id"),
            workspace_id: row.get("workspace_id"),
        },
        payload: match row.get::<_, i16>("entity_type") {
            0 => Payload::File(File {
                size: row.get("file_size"),
                hash: row.get("file_hash"),
            }),
            1 => Payload::Directory(Directory {}),
            _ => unreachable!(),
        },
        annotations: row.get("annotations"),
    }
}

#[derive(Clone)]
pub struct Touch {
    pub entity: Entity,
    pub dispatched_at: Option<i64>,
}

fn map_touch(row: tokio_postgres::Row) -> Touch {
    let dispatched_at = row.get("dispatched_at");
    Touch {
        entity: map_entity(row),
        dispatched_at,
    }
}

#[derive(Clone)]
pub struct Database {
    pool: deadpool_postgres::Pool,
}

impl Database {
    pub async fn init(pool: deadpool_postgres::Pool) -> Result<Self> {
        let db = Self { pool };
        let client = db.get().await?;
        let stmts = sql::INIT.split(';');
        for stmt in stmts {
            let stmt = stmt.trim();
            if stmt.is_empty() {
                continue;
            }
            if let Err(e) = client.simple_query(stmt).await {
                panic!("Failed to execute statement '{}': {}", stmt, e);
            }
        }
        let _ = client
            .prepare(sql::TOUCH)
            .await
            .context("Failed to prepare TOUCH statement")?;
        let _ = client
            .prepare(sql::HEAD)
            .await
            .context("Failed to prepare HEAD statement")?;
        let _ = client
            .prepare(sql::LOOKUP)
            .await
            .context("Failed to prepare LOOKUP statement")?;
        let _ = client
            .prepare(sql::LOOKUP_BY_WORKSPACE)
            .await
            .context("Failed to prepare LOOKUP_BY_WORKSPACE statement")?;
        let _ = client
            .prepare(sql::LOOKUP_MULTI)
            .await
            .context("Failed to prepare LOOKUP_MULTI statement")?;
        let _ = client
            .prepare(sql::LOOKUP_MULTI_BY_WORKSPACE)
            .await
            .context("Failed to prepare LOOKUP_MULTI_BY_WORKSPACE statement")?;
        let _ = client
            .prepare(sql::LS)
            .await
            .context("Failed to prepare LS statement")?;
        let _ = client
            .prepare(sql::RM)
            .await
            .context("Failed to prepare RM statement")?;
        let _ = client
            .prepare(sql::MKDIR)
            .await
            .context("Failed to prepare MKDIR statement")?;
        let _ = client
            .prepare(sql::MV)
            .await
            .context("Failed to prepare MV statement")?;
        let _ = client
            .prepare(sql::COUNT)
            .await
            .context("Failed to prepare COUNT statement")?;
        let _ = client
            .prepare(sql::MARK_DISPATCHED)
            .await
            .context("Failed to prepare MARK_DISPATCHED statement")?;
        Ok(db)
    }

    async fn get(&self) -> Result<deadpool_postgres::Client> {
        Ok(self
            .pool
            .get()
            .await
            .context("Failed to get database client")?)
    }

    pub async fn touch(
        &self,
        workspace_id: &Uuid,
        path: &str,
        file_hash: &str,
        file_size: i64,
        annotations: Option<&serde_json::Value>,
        creator_id: &Uuid,
    ) -> Result<Touch> {
        let (parent, name) = path_parts(path);
        let parent_parts = parent.split('/').collect::<Vec<&str>>();
        let mut parent_paths = Vec::with_capacity(parent_parts.len());
        for i in 0..parent_parts.len() {
            let path = parent_parts[..=i].join("/");
            if path.is_empty() || path == "/" {
                continue;
            }
            parent_paths.push(path);
        }
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::TOUCH).await?;
        let mkdir_stmt = tx.prepare_cached(sql::MKDIR).await?;
        let timestamp = chrono::Utc::now().timestamp_millis();
        let row = tx
            .query_one(
                &stmt,
                &[
                    &workspace_id,
                    &parent,
                    &name,
                    &timestamp,
                    &creator_id,
                    &annotations,
                    &file_size,
                    &file_hash,
                ],
            )
            .await
            .context("Failed to execute TOUCH")?;
        for path in parent_paths {
            let (parent, name) = path_parts(&path);
            tx.execute(
                &mkdir_stmt,
                &[
                    &workspace_id,
                    &parent,
                    &name,
                    &timestamp,
                    &creator_id,
                    &annotations,
                ],
            )
            .await
            .context("Failed to execute MKDIR")?;
        }
        tx.commit().await.context("Failed to commit transaction")?;
        Ok(map_touch(row))
    }

    pub async fn head(&self, workspace_id: &Uuid, path: &str) -> Result<Option<Entity>> {
        let (parent, name) = path_parts(path);
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::HEAD).await?;
        let item = tx
            .query_opt(&stmt, &[&workspace_id, &parent, &name])
            .await
            .context("Failed to execute HEAD")?
            .map(map_entity);
        tx.commit().await?;
        Ok(item)
    }

    pub async fn count(&self, workspace_id: &Uuid, path: &str) -> Result<i64> {
        let path = if path.chars().next() == Some('/') {
            &path[1..]
        } else {
            path
        };
        let path = if path.chars().last() == Some('/') {
            &path[..path.len() - 1]
        } else {
            path
        };
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::COUNT).await?;
        let item = tx
            .query_one(&stmt, &[&workspace_id, &path])
            .await
            .context("Failed to execute COUNT")?
            .get("full_count");
        tx.commit().await?;
        Ok(item)
    }

    pub async fn ls(
        &self,
        workspace_id: &Uuid,
        path: &str,
        page: i64,
        limit: i64,
    ) -> Result<LsResponse> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::LS).await?;
        let mut chars = path.chars();
        let path = if chars.next() == Some('/') {
            &path[1..]
        } else {
            path
        };
        let path = if chars.last() == Some('/') {
            &path[..path.len() - 1]
        } else {
            path
        };
        let mut full_count = 0;
        let entities = tx
            .query(
                &stmt,
                &[&workspace_id, &path, &((page - 1) * limit), &limit],
            )
            .await
            .context("Failed to execute LS")?
            .into_iter()
            .map(|row| {
                full_count = row.get("full_count");
                map_entity(row)
            })
            .collect();
        tx.commit().await?;
        Ok(LsResponse {
            entities,
            full_count,
            page,
            limit,
            truncated: (full_count > page * limit),
        })
    }

    pub async fn mark_dispatched(&self, workspace_id: &Uuid, file_hash: &str) -> Result<()> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let now = chrono::Utc::now().timestamp_millis();
        let stmt = tx.prepare_cached(sql::MARK_DISPATCHED).await?;
        tx.execute(&stmt, &[&now, workspace_id, &file_hash])
            .await
            .context("Failed to execute MARK_DISPATCHED")?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn lookup(&self, file_hash: &str) -> Result<Vec<Entity>> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP).await?;
        let items = tx
            .query(&stmt, &[&file_hash])
            .await
            .context("Failed to execute LOOKUP")?
            .into_iter()
            .map(map_entity)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    pub async fn lookup_by_workspace(
        &self,
        workspace_id: &Uuid,
        file_hash: &str,
    ) -> Result<Vec<Entity>> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_BY_WORKSPACE).await?;
        let items = tx
            .query(&stmt, &[&workspace_id, &file_hash])
            .await
            .context("Failed to execute LOOKUP")?
            .into_iter()
            .map(map_entity)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    pub async fn lookup_multi(&self, file_hashes: &[String]) -> Result<Vec<Entity>> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_MULTI_BY_WORKSPACE).await?;
        let items = tx
            .query(&stmt, &[&file_hashes])
            .await
            .context("Failed to execute LOOKUP")?
            .into_iter()
            .map(map_entity)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    pub async fn lookup_multi_by_workspace(
        &self,
        workspace_id: &Uuid,
        file_hashes: &[String],
    ) -> Result<Vec<Entity>> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::LOOKUP_MULTI_BY_WORKSPACE).await?;
        let items = tx
            .query(&stmt, &[&workspace_id, &file_hashes])
            .await
            .context("Failed to execute LOOKUP_MULTI_BY_WORKSPACE")?
            .into_iter()
            .map(map_entity)
            .collect();
        tx.commit().await?;
        Ok(items)
    }

    pub async fn rm(
        &self,
        workspace_id: &Uuid,
        path: &str,
        recursive: bool,
        updater_id: &Uuid,
    ) -> Result<()> {
        let (parent, name) = path_parts(path);
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::RM).await?;
        tx.execute(
            &stmt,
            &[workspace_id, &parent, &name, &recursive, updater_id],
        )
        .await
        .context("Failed to execute RM")?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn mkdir(
        &self,
        workspace_id: &Uuid,
        path: &str,
        creator_id: &Uuid,
        annotations: Option<&serde_json::Value>,
    ) -> Result<()> {
        let (parent, name) = path_parts(path);
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::MKDIR).await?;
        let timestamp = chrono::Utc::now().timestamp_millis();
        tx.execute(
            &stmt,
            &[
                &workspace_id,
                &parent,
                &name,
                &timestamp,
                &creator_id,
                &annotations,
            ],
        )
        .await
        .context("Failed to execute MKDIR")?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn mv(
        &self,
        workspace_id: &Uuid,
        source: &str,
        destination: &str,
        updater_id: &Uuid,
    ) -> Result<()> {
        let mut client = self.get().await?;
        let tx = client.transaction().await?;
        let stmt = tx.prepare_cached(sql::MV).await?;
        tx.execute(&stmt, &[&workspace_id, &source, &destination, &updater_id])
            .await
            .context("Failed to execute MV")?;
        tx.commit().await?;
        Ok(())
    }
}

fn path_parts(path: &str) -> (&str, &str) {
    let path = if path.starts_with('/') {
        &path[1..]
    } else {
        path
    };
    match path.rfind('/') {
        Some(idx) => (&path[..idx], &path[idx + 1..]),
        None => ("", path),
    }
}
