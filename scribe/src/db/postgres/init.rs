use anyhow::{Context, Result};
use deadpool_postgres::Pool;
use synapse_common::args::PostgresArgs;
use synapse_common::postgres::create_pool;

use super::sql;
use crate::db::postgres::adapter::PostgresDatabase;

pub async fn init_postgres(args: PostgresArgs) -> PostgresDatabase {
    create_db(create_pool(args).await).await
}

async fn create_db(pool: Pool) -> PostgresDatabase {
    let mut conn = pool
        .get()
        .await
        .expect("Failed to get Postgres connection from pool");
    create_tables(&conn).await;
    if prepare_statements(&mut conn).await.is_err() {
        conn.simple_query("DISCARD ALL").await.expect("discard all");
        prepare_statements(&mut conn)
            .await
            .expect("Failed to prepare statements");
    }
    PostgresDatabase { pool }
}

async fn prepare_statements(conn: &mut deadpool_postgres::Client) -> Result<()> {
    let _get_thread = conn
        .prepare(sql::GET_THREAD)
        .await
        .context("failed to prepare get_thread")?;
    let _list_thread_messages = conn
        .prepare(sql::LIST_THREAD_MESSAGES)
        .await
        .context("failed to prepare list_thread_messages")?;
    let _create_thread = conn
        .prepare(sql::CREATE_THREAD)
        .await
        .context("failed to prepare create_thread")?;
    let _create_thread_member = conn
        .prepare(sql::CREATE_THREAD_MEMBER)
        .await
        .context("failed to prepare create_thread_member")?;
    let _remove_thread_member = conn
        .prepare(sql::REMOVE_THREAD_MEMBER)
        .await
        .context("failed to prepare remove_thread_member")?;
    let _delete_thread = conn
        .prepare(sql::DELETE_THREAD)
        .await
        .context("failed to prepare delete_thread")?;
    let _list_thread_members = conn
        .prepare(sql::LIST_THREAD_MEMBERS)
        .await
        .context("failed to prepare list_thread_members")?;
    let _list_threads = conn
        .prepare(sql::LIST_THREADS)
        .await
        .context("failed to prepare list_threads")?;
    let _search_messages_stripped = conn
        .prepare(sql::SEARCH_MESSAGES_STRIPPED)
        .await
        .context("failed to prepare search_messages_stripped")?;
    let _search_messages_unstripped = conn
        .prepare(sql::SEARCH_MESSAGES_UNSTRIPPED)
        .await
        .context("failed to prepare search_messages_unstripped")?;
    let _search_messages_visible_to_stripped = conn
        .prepare(sql::SEARCH_MESSAGES_VISIBLE_TO_STRIPPED)
        .await
        .context("failed to prepare search_messages_visible_to_stripped")?;
    let _search_messages_visible_to_unstripped = conn
        .prepare(sql::SEARCH_MESSAGES_VISIBLE_TO_UNSTRIPPED)
        .await
        .context("failed to prepare search_messages_visible_to_unstripped");
    let _list_threads_visible_to = conn
        .prepare(sql::LIST_THREADS_VISIBLE_TO)
        .await
        .context("failed to prepare list_threads_visible_to")?;
    let _create_message = conn
        .prepare(sql::CREATE_MESSAGE)
        .await
        .context("failed to prepare create_message")?;
    let _is_thread_visible_to = conn
        .prepare(sql::IS_THREAD_VISIBLE_TO)
        .await
        .context("failed to prepare is_thread_visible_to")?;
    let _ = conn
        .prepare(sql::ADD_WORKSPACE_MEMBER)
        .await
        .context("Failed to prepare ADD_WORKSPACE_MEMBER statement")?;
    let _ = conn
        .prepare(sql::CREATE_WORKSPACE)
        .await
        .context("Failed to prepare CREATE_WORKSPACE statement")?;
    let _ = conn
        .prepare(sql::DELETE_WORKSPACE)
        .await
        .context("Failed to prepare DELETE_WORKSPACE statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE)
        .await
        .context("Failed to prepare GET_WORKSPACE statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE_BY_NAME)
        .await
        .context("Failed to prepare GET_WORKSPACE_BY_NAME statement")?;
    let _ = conn
        .prepare(sql::LOOKUP_WORKSPACES)
        .await
        .context("Failed to prepare LOOKUP_WORKSPACES statement")?;
    let _ = conn
        .prepare(sql::LIST_WORKSPACE_MEMBERS)
        .await
        .context("Failed to prepare LIST_WORKSPACE_MEMBERS statement")?;
    let _ = conn
        .prepare(sql::LIST_WORKSPACES)
        .await
        .context("Failed to prepare LIST_WORKSPACES statement")?;
    let _ = conn
        .prepare(sql::REMOVE_WORKSPACE_MEMBER)
        .await
        .context("Failed to prepare REMOVE_WORKSPACE_MEMBER statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE_STORAGE)
        .await
        .context("Failed to prepare GET_WORKSPACE_STORAGE statement")?;
    let _ = conn
        .prepare(sql::IS_USER_IN_WORKSPACE)
        .await
        .context("Failed to prepare IS_USER_IN_WORKSPACE statement")?;
    let _ = conn
        .prepare(sql::ADD_GROUP_MEMBER)
        .await
        .context("Failed to prepare ADD_GROUP_MEMBER statement")?;
    let _ = conn
        .prepare(sql::REMOVE_GROUP_MEMBER)
        .await
        .context("Failed to prepare REMOVE_GROUP_MEMBER statement")?;
    let _ = conn
        .prepare(sql::CREATE_GROUP)
        .await
        .context("Failed to prepare CREATE_GROUP statement")?;
    let _ = conn
        .prepare(sql::DELETE_GROUP)
        .await
        .context("Failed to prepare DELETE_GROUP statement")?;
    let _ = conn
        .prepare(sql::LIST_GROUPS)
        .await
        .context("Failed to prepare LIST_GROUPS statement")?;
    let _ = conn
        .prepare(sql::GET_GROUP_BY_NAME)
        .await
        .context("Failed to prepare GET_GROUP_BY_NAME statement")?;
    let _ = conn
        .prepare(sql::LIST_GROUP_MEMBERS)
        .await
        .context("Failed to prepare LIST_GROUP_MEMBERS statement")?;
    let _ = conn
        .prepare(sql::IS_USER_IN_GROUP)
        .await
        .context("Failed to prepare IS_USER_IN_GROUP statement")?;
    let _ = conn
        .prepare(sql::GET_GROUP_MEMBER)
        .await
        .context("Failed to prepare GET_GROUP_MEMBER statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE_MEMBER)
        .await
        .context("Failed to prepare GET_WORKSPACE_MEMBER statement")?;
    let _ = conn
        .prepare(sql::LOOKUP_GROUP)
        .await
        .context("Failed to prepare LOOKUP_GROUP statement")?;
    let _ = conn
        .prepare(sql::LOOKUP_WORKSPACE)
        .await
        .context("Failed to prepare LOOKUP_WORKSPACE statement")?;
    let _ = conn
        .prepare(sql::LIST_USER_GROUPS)
        .await
        .context("Failed to prepare LIST_USER_GROUPS statement")?;
    let _ = conn
        .prepare(sql::LIST_USER_WORKSPACES)
        .await
        .context("Failed to prepare LIST_USER_WORKSPACES statement")?;
    let _ = conn
        .prepare(sql::LIST_USER_WORKSPACE_IDS)
        .await
        .context("Failed to prepare LIST_USER_WORKSPACE_IDS statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE_THUMBNAIL_STORAGE)
        .await
        .context("Failed to prepare GET_WORKSPACE_THUMBNAIL_STORAGE statement")?;
    let _ = conn
        .prepare(sql::GET_WORKSPACE_SOURCES_STORAGE)
        .await
        .context("Failed to prepare GET_WORKSPACE_SOURCES_STORAGE statement")?;
    let _ = conn
        .prepare(sql::CREATE_AGENT)
        .await
        .context("Failed to prepare CREATE_AGENT statement")?;
    let _ = conn
        .prepare(sql::GET_AGENT)
        .await
        .context("Failed to prepare GET_AGENT statement")?;
    let _ = conn
        .prepare(sql::DELETE_AGENT)
        .await
        .context("Failed to prepare DELETE_AGENT statement")?;
    let _ = conn
        .prepare(sql::LIST_AGENTS)
        .await
        .context("Failed to prepare LIST_AGENTS statement")?;
    let _ = conn
        .prepare(sql::LOOKUP_AGENT)
        .await
        .context("Failed to prepare LOOKUP_AGENT statement")?;
    let _ = conn
        .prepare(sql::COUNT_AGENTS)
        .await
        .context("Failed to prepare COUNT_AGENTS statement")?;
    let _ = conn
        .prepare(sql::COUNT_GROUPS)
        .await
        .context("Failed to prepare COUNT_GROUPS statement")?;
    let _ = conn
        .prepare(sql::COUNT_WORKSPACES)
        .await
        .context("Failed to prepare COUNT_WORKSPACES statement")?;
    let _ = conn
        .prepare(sql::COUNT_THREADS)
        .await
        .context("Failed to prepare COUNT_THREADS statement")?;
    let _ = conn
        .prepare(sql::COUNT_THREAD_MESSAGES)
        .await
        .context("Failed to prepare COUNT_THREAD_MESSAGES statement")?;
    let _ = conn
        .prepare(sql::COUNT_GROUP_MEMBERS)
        .await
        .context("Failed to prepare COUNT_GROUP_MEMBERS statement")?;
    let _ = conn
        .prepare(sql::COUNT_THREAD_MEMBERS)
        .await
        .context("Failed to prepare COUNT_THREAD_MEMBERS statement")?;
    let _ = conn
        .prepare(sql::COUNT_THREAD_MEMBERS_BY_TYPE)
        .await
        .context("Failed to prepare COUNT_THREAD_MEMBERS_BY_TYPE statement")?;
    let _ = conn
        .prepare(sql::COUNT_WORKSPACE_MEMBERS)
        .await
        .context("Failed to prepare COUNT_WORKSPACE_MEMBERS statement")?;
    Ok(())
}

async fn create_tables(conn: &deadpool_postgres::Client) {
    let stmts = sql::CREATE_TABLES.split(';');
    for stmt in stmts {
        let stmt = stmt.trim();
        if stmt.is_empty() {
            continue;
        }
        if let Err(e) = conn.simple_query(stmt).await {
            panic!("Failed to execute statement '{}': {}", stmt, e);
        }
    }
}
