use super::{search, threads};
use crate::{
    client::{
        Agent, CreateWorkspaceRequest, DeleteThreadRequest, DeleteWorkspaceRequest, Group,
        GroupMember, GroupRole, WorkspacePermissions,
    },
    common::AppState,
    db::Database,
    internal,
};
use anyhow::{Context, Error, Result, anyhow};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use axum_keycloak_auth::{
    PassthroughMode, Url,
    instance::{KeycloakAuthInstance, KeycloakConfig},
    layer::KeycloakAuthLayer,
};
use owo_colors::OwoColorize;
use reqwest::StatusCode;
use std::{collections::HashMap, net::SocketAddr};
use synapse_common::{access_log, args::KeycloakArgs, cors, rbac::UserId, response};
use synapse_iam_client::UserRole;
use synapse_scribe::client::{ListUserGroupsParams, ListUserWorkspacesParams};
use tokio_util::sync::CancellationToken;
use tower::ServiceBuilder;
use uuid::Uuid;

pub async fn run_server(
    port: u16,
    app_state: AppState,
    kc: KeycloakArgs,
    cancel: CancellationToken,
) -> Result<()> {
    let keycloak_auth_instance = KeycloakAuthInstance::new(
        KeycloakConfig::builder()
            .server(Url::parse(&kc.endpoint).unwrap())
            .realm(kc.realm)
            .build(),
    );
    let keycloak_layer = KeycloakAuthLayer::<String>::builder()
        .instance(keycloak_auth_instance)
        .passthrough_mode(PassthroughMode::Block)
        .persist_raw_claims(true)
        .expected_audiences(vec![kc.client_id])
        .build();
    let workspace_members_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                workspace_members_only_mw,
            ));
    let workspace_admin_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                workspace_admin_only_mw,
            ));
    let group_members_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                group_members_only_mw,
            ));
    let group_admin_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                group_admin_only_mw,
            ));
    let system_admin_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                system_admin_only_mw,
            ));
    let thread_members_only =
        ServiceBuilder::new()
            .layer(keycloak_layer.clone())
            .layer(middleware::from_fn_with_state(
                app_state.clone(),
                thread_members_only_mw,
            ));
    let thread_router = Router::new()
        .route(
            "/threads/{id}",
            get(internal::threads::get_thread)
                .delete(delete_thread)
                .post(threads::send_message),
        )
        .route(
            "/threads/{id}/messages",
            get(internal::threads::list_messages),
        )
        .route(
            "/threads/{id}/members",
            get(internal::threads::list_thread_members),
        )
        .route(
            "/threads/{id}/members/{member_id}",
            post(internal::threads::add_thread_member)
                .delete(internal::threads::remove_thread_member),
        )
        .layer(thread_members_only)
        .with_state(app_state.clone());
    let workspace_router = Router::new()
        .route(
            "/workspaces/{workspace_id}",
            get(internal::workspaces::get_workspace),
        )
        .layer(workspace_members_only)
        .with_state(app_state.clone());
    let workspace_admin_router = Router::new()
        .route("/workspaces/{workspace_id}", delete(delete_workspace))
        .route(
            "/workspaces/{workspace_id}/members",
            get(internal::workspaces::list_workspace_members),
        )
        .route(
            "/workspaces/{workspace_id}/storage",
            get(internal::workspaces::get_workspace_storage),
        )
        .route(
            "/workspaces/{workspace_id}/members/{member_id}",
            get(internal::workspaces::is_user_in_workspace)
                .put(internal::workspaces::add_workspace_member)
                .delete(internal::workspaces::remove_workspace_member),
        )
        .layer(workspace_admin_only)
        .with_state(app_state.clone());
    let group_router = Router::new()
        .route("/groups/{group_id}", get(internal::groups::get_group))
        .route(
            "/groups/{group_id}/members",
            get(internal::groups::list_group_members),
        )
        .route(
            "/groups/{group_id}/members/{user_id}",
            put(add_group_member),
        )
        .layer(group_members_only)
        .with_state(app_state.clone());
    let group_admin_router = Router::new()
        .route("/groups/{group_id}", delete(internal::groups::delete_group))
        .route(
            "/groups/{group_id}/members/{user_id}",
            get(internal::groups::is_user_in_group).delete(internal::groups::remove_group_member),
        )
        .layer(group_admin_only)
        .with_state(app_state.clone());
    let normal_router = Router::new()
        .route("/search", post(search::search_messages))
        .route("/threads", get(threads::list_threads))
        .route("/workspaces", get(list_workspaces))
        .route("/groups", get(list_groups))
        .route("/workspaces/{workspace_id}", post(create_workspace))
        .route("/groups/{group_id}", post(create_group))
        .route(
            "/workspace_by_name/{workspace_name}",
            get(get_workspace_by_name),
        )
        .route("/group_by_name/{group_name}", get(get_group_by_name))
        .route("/lookup_group/{group_name}", get(lookup_group))
        .route("/lookup_workspace/{workspace_name}", get(lookup_workspace))
        .route(
            "/lookup_agent/{agent_name}",
            get(internal::agents::lookup_agent),
        )
        .route("/agents/{id}", get(internal::agents::get_agent))
        .route("/agents", get(internal::agents::list_agents))
        .layer(keycloak_layer)
        .with_state(app_state.clone());
    let admin_only_router = Router::new()
        .route(
            "/agents/{id}",
            put(create_agent).delete(internal::agents::delete_agent),
        )
        .layer(system_admin_only)
        .with_state(app_state);
    let unprotected_router = Router::new().route("/", get(|| async { StatusCode::BAD_GATEWAY }));
    let addr: SocketAddr = format!("0.0.0.0:{}", port)
        .parse()
        .expect("Invalid address");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!(
        "{}{}",
        "🚀 Starting public server • port=".green(),
        format!("{}", port).green().dimmed()
    );
    let start = std::time::Instant::now();
    let router = unprotected_router
        .merge(thread_router)
        .merge(normal_router)
        .merge(workspace_router)
        .merge(workspace_admin_router)
        .merge(group_router)
        .merge(group_admin_router)
        .merge(admin_only_router)
        .fallback(|| async { StatusCode::BAD_GATEWAY })
        .layer(middleware::from_fn(access_log::public))
        .layer(cors::dev());
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            cancel.cancelled().await;
        })
        .await
        .context("Failed to serve public router")?;
    println!(
        "{} {} {} {} {}",
        "🛑 Server on port".red(),
        format!("{}", port).red().dimmed(),
        "shut down gracefully".red(),
        "• uptime was".red(),
        humantime::format_duration(start.elapsed()).red().dimmed()
    );
    Ok(())
}

pub async fn create_agent(
    State(state): State<AppState>,
    UserId(caller_id): UserId,
    Path(id): Path<Uuid>,
    Json(mut agent): Json<Agent>,
) -> impl IntoResponse {
    let now = chrono::Utc::now().timestamp_millis();
    agent.creator_id = caller_id;
    agent.created_at = now;
    agent.updater_id = caller_id;
    agent.updated_at = now;
    internal::agents::create_agent(State(state), Path(id), Json(agent))
        .await
        .into_response()
}

pub async fn list_workspaces(
    State(state): State<AppState>,
    UserId(caller_id): UserId,
    Query(params): Query<ListUserWorkspacesParams>,
) -> impl IntoResponse {
    let page = params.pagination.page.unwrap_or(1);
    let limit = params.pagination.limit.unwrap_or(10).min(1000);
    match state.iam.user_has_role(&caller_id, UserRole::Admin).await {
        Ok(true) => match params.user_id {
            Some(user_id) => match state.db.list_user_workspaces(&user_id, page, limit).await {
                Ok(workspaces) => (StatusCode::OK, Json(workspaces)).into_response(),
                Err(e) => response::error(e.context("Failed to list user workspaces")),
            },
            None => match state.db.list_workspaces(page, limit).await {
                Ok(workspaces) => (StatusCode::OK, Json(workspaces)).into_response(),
                Err(e) => response::error(e.context("Failed to list workspaces")),
            },
        },
        Ok(false) => match state.db.list_user_workspaces(&caller_id, page, limit).await {
            Ok(workspaces) => (StatusCode::OK, Json(workspaces)).into_response(),
            Err(e) => response::error(e.context("Failed to list user workspaces")),
        },
        Err(e) => {
            return response::error(e.context("Failed to check user role"));
        }
    }
}

pub async fn list_groups(
    State(state): State<AppState>,
    UserId(caller_id): UserId,
    Query(params): Query<ListUserGroupsParams>,
) -> impl IntoResponse {
    let page = params.pagination.page.unwrap_or(1);
    let limit = params.pagination.limit.unwrap_or(10).min(1000);
    match state.iam.user_has_role(&caller_id, UserRole::Admin).await {
        Ok(true) => match params.user_id {
            Some(user_id) => match state.db.list_user_groups(&user_id, page, limit).await {
                Ok(groups) => (StatusCode::OK, Json(groups)).into_response(),
                Err(e) => response::error(e.context("Failed to list user groups")).into_response(),
            },
            None => match state.db.list_groups(page, limit).await {
                Ok(groups) => (StatusCode::OK, Json(groups)).into_response(),
                Err(e) => response::error(e.context("Failed to list groups")).into_response(),
            },
        },
        Ok(false) => match state.db.list_user_groups(&caller_id, page, limit).await {
            Ok(groups) => (StatusCode::OK, Json(groups)).into_response(),
            Err(e) => response::error(e.context("Failed to list user groups")).into_response(),
        },
        Err(e) => {
            return response::error(e.context("Failed to check user role")).into_response();
        }
    }
}

pub async fn add_group_member(
    State(state): State<AppState>,
    UserId(caller_id): UserId,
    Path((group_id, user_id)): Path<(Uuid, Uuid)>,
    Json(member): Json<GroupMember>,
) -> impl IntoResponse {
    if user_id != member.user_id {
        return response::bad_request(anyhow!("User ID in path does not match body"));
    }
    // Ensure against privilege escalation.
    match state.db.get_group_member(&group_id, &caller_id).await {
        Ok(Some(caller_member)) => {
            if caller_member.role < member.role {
                match state.iam.user_has_role(&caller_id, UserRole::Admin).await {
                    Ok(true) => { /* proceed */ }
                    Ok(false) => {
                        eprintln!(
                            "{}",
                            format!(
                                "⚠️ User {} attempted privilege escalation by adding user {} to group {} with higher role {:?} than their own {:?}",
                                caller_id, member.user_id, group_id, member.role, caller_member.role
                            )
                            .yellow()
                        );
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    Err(e) => {
                        return response::error(e.context("Failed to check user role"));
                    }
                }
            }
        }
        Ok(None) => {
            eprintln!(
                "{}",
                format!(
                    "⚠️ User {} is not a member of group {}, cannot add members",
                    caller_id, group_id
                )
                .yellow()
            );
            return response::forbidden(anyhow!("Caller is not a member of the group"));
        }
        Err(e) => {
            return response::error(e.context("Failed to get caller's group membership"));
        }
    }
    internal::groups::add_group_member(State(state), Path((group_id, user_id)), Json(member))
        .await
        .into_response()
}

pub async fn delete_workspace(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
) -> impl IntoResponse {
    internal::workspaces::delete_workspace(
        State(state),
        Path(workspace_id),
        Json(Some(DeleteWorkspaceRequest {
            deleter_id: Some(user_id),
        })),
    )
    .await
}

pub async fn delete_thread(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(thread_id): Path<Uuid>,
) -> impl IntoResponse {
    let thread = match state.db.get_thread(&thread_id).await {
        Ok(Some(thread)) => thread,
        Ok(None) => return response::not_found(anyhow!("Thread not found")),
        Err(e) => return response::error(e.context("Failed to get thread")),
    };
    if thread.deleted_at.is_some() {
        return response::not_found(anyhow!("Thread already deleted"));
    }
    if thread.creator_id != user_id {
        match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => { /* proceed */ }
            Ok(false) => {
                eprintln!(
                    "{}",
                    format!(
                        "⚠️ User {} is not the creator of thread {}, cannot delete",
                        user_id, thread_id
                    )
                    .yellow()
                );
                return response::not_found(anyhow!("Thread not found")); // Hide existence
            }
            Err(e) => {
                return response::error(e.context("Failed to check user role"));
            }
        }
    }
    internal::threads::delete_thread(
        State(state),
        Path(thread_id),
        Json(Some(DeleteThreadRequest {
            deleter_id: Some(user_id),
        })),
    )
    .await
    .into_response()
}

pub async fn get_workspace_by_name(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_name): Path<String>,
) -> impl IntoResponse {
    match state.db.get_workspace_by_name(&workspace_name).await {
        Ok(Some(workspace)) => match state.db.is_user_in_workspace(&workspace.id, &user_id).await {
            Ok(true) => (StatusCode::OK, Json(workspace)).into_response(),
            Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                Ok(true) => (StatusCode::OK, Json(workspace)).into_response(),
                Ok(false) => {
                    eprintln!(
                        "{}",
                        format!(
                            "⚠️ User {} attempted to access workspace {} by name but is not a member",
                            user_id, workspace_name
                        )
                        .yellow()
                    );
                    (StatusCode::UNAUTHORIZED, ()).into_response()
                }
                Err(e) => {
                    return response::error(e.context("Failed to check user role"));
                }
            },
            Err(e) => response::error(e.context("Failed to check if user is in workspace")),
        },
        Ok(None) => response::not_found(anyhow!("Workspace not found")),
        Err(e) => response::error(e.context("Failed to get workspace by name")),
    }
}

pub async fn lookup_workspace(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(group_name): Path<String>,
) -> impl IntoResponse {
    match state.db.lookup_workspace(&group_name).await {
        Ok(Some(workspace_id)) => {
            match state.db.is_user_in_workspace(&workspace_id, &user_id).await {
                Ok(true) => (StatusCode::OK, workspace_id.as_bytes().to_vec()).into_response(),
                Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                    Ok(true) => (StatusCode::OK, workspace_id.as_bytes().to_vec()).into_response(),
                    Ok(false) => {
                        eprintln!(
                            "{}",
                            format!(
                                "⚠️ User {} attempted to lookup workspace {} but is not a member",
                                user_id, group_name
                            )
                            .yellow()
                        );
                        (StatusCode::UNAUTHORIZED, ()).into_response()
                    }
                    Err(e) => {
                        return response::error(e.context("Failed to check user role"));
                    }
                },
                Err(e) => response::error(e.context("Failed to check if user is in workspace")),
            }
        }
        Ok(None) => response::not_found(anyhow!("Workspace not found")),
        Err(e) => response::error(e.context("Failed to lookup workspace")),
    }
}

pub async fn lookup_group(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(group_name): Path<String>,
) -> impl IntoResponse {
    match state.db.lookup_group(&group_name).await {
        Ok(Some(group_id)) => match state.db.is_user_in_group(&group_id, &user_id).await {
            Ok(true) => (StatusCode::OK, group_id.as_bytes().to_vec()).into_response(),
            Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                Ok(true) => (StatusCode::OK, group_id.as_bytes().to_vec()).into_response(),
                Ok(false) => {
                    eprintln!(
                        "{}",
                        format!(
                            "⚠️ User {} attempted to lookup group {} but is not a member",
                            user_id, group_name
                        )
                        .yellow()
                    );
                    (StatusCode::UNAUTHORIZED, ()).into_response()
                }
                Err(e) => {
                    return response::error(e.context("Failed to check user role"));
                }
            },
            Err(e) => response::error(e.context("Failed to check if user is in group")),
        },
        Ok(None) => response::not_found(anyhow!("Group not found")),
        Err(e) => response::error(e.context("Failed to lookup group")),
    }
}

pub async fn get_group_by_name(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(group_name): Path<String>,
) -> impl IntoResponse {
    match state.db.get_group_by_name(&group_name).await {
        Ok(Some(group)) => match state.db.is_user_in_group(&group.id, &user_id).await {
            Ok(true) => (StatusCode::OK, Json(group)).into_response(),
            Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                Ok(true) => (StatusCode::OK, Json(group)).into_response(),
                Ok(false) => {
                    eprintln!(
                        "{}",
                        format!(
                            "⚠️ User {} attempted to access group {} by name but is not a member",
                            user_id, group_name
                        )
                        .yellow()
                    );
                    (StatusCode::UNAUTHORIZED, ()).into_response()
                }
                Err(e) => {
                    return response::error(e.context("Failed to check user role"));
                }
            },
            Err(e) => response::error(e.context("Failed to check if user is in group")),
        },
        Ok(None) => response::not_found(anyhow!("Group not found")),
        Err(e) => response::error(e.context("Failed to get group by name")),
    }
}

pub async fn create_group(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(group_id): Path<Uuid>,
    Json(mut group): Json<Group>,
) -> impl IntoResponse {
    if group_id != group.id {
        return response::bad_request(anyhow!("Group ID in path does not match body"));
    }
    match state.db.get_group(&group_id).await {
        Ok(Some(_)) => {
            match state.db.get_group_member(&group_id, &user_id).await {
                Ok(Some(member)) if member.role == GroupRole::Admin => { /* proceed */ }
                Err(e) => {
                    return response::error(e.context("Failed to check existing group membership"));
                }
                _ => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                    Ok(true) => { /* proceed */ }
                    Ok(false) => {
                        // User is not a member, cannot create duplicate group
                        return response::forbidden(anyhow!("User is not a member of the group"));
                    }
                    Err(e) => {
                        return response::error(e.context("Failed to check user role"));
                    }
                },
            }
        }
        Ok(None) => { /* proceed */ }
        Err(e) => {
            return response::error(e.context("Failed to check existing group"));
        }
    }
    internal::groups::create_group(
        State(state),
        Path(group_id),
        Json({
            group.creator_id = user_id.clone();
            group.created_at = chrono::Utc::now().timestamp_millis();
            group
        }),
    )
    .await
    .into_response()
}

pub async fn create_workspace(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(workspace_id): Path<Uuid>,
    Json(mut req): Json<CreateWorkspaceRequest>,
) -> impl IntoResponse {
    if workspace_id != req.workspace.id {
        return response::bad_request(anyhow!("Workspace ID in path does not match body"));
    }
    match state.db.get_workspace(&workspace_id).await {
        Ok(Some(_)) => {
            match state.db.get_workspace_member(&workspace_id, &user_id).await {
                Ok(Some(member)) if member.permissions == WorkspacePermissions::Admin => {
                    /* proceed */
                }
                Err(e) => {
                    return response::error(
                        e.context("Failed to check existing workspace membership"),
                    );
                }
                _ => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                    Ok(true) => { /* proceed */ }
                    Ok(false) => {
                        // User is not a member, cannot create duplicate workspace
                        return response::forbidden(anyhow!(
                            "User is not a member of the workspace"
                        ));
                    }
                    Err(e) => {
                        return response::error(e.context("Failed to check user role"));
                    }
                },
            }
        }
        Ok(None) => { /* proceed */ }
        Err(e) => {
            return response::error(e.context("Failed to check existing workspace"));
        }
    }
    let now = chrono::Utc::now().timestamp_millis();
    req.workspace.creator_id = user_id.clone();
    req.workspace.updater_id = user_id.clone();
    req.workspace.created_at = now;
    req.workspace.updated_at = now;
    internal::workspaces::create_workspace(State(state), Path(workspace_id), Json(req))
        .await
        .into_response()
}

async fn workspace_members_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<HashMap<String, String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(ws_str) = params.get("workspace_id") else {
        return response::bad_request(anyhow::anyhow!("Missing workspace_id"));
    };
    let Ok(workspace_id) = Uuid::parse_str(ws_str) else {
        return response::bad_request(anyhow::anyhow!("Invalid workspace_id"));
    };
    match state.db.is_user_in_workspace(&workspace_id, &user_id).await {
        Ok(true) => next.run(req).await,
        Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => next.run(req).await,
            Ok(false) => {
                response::forbidden(anyhow::anyhow!("User is not a member of the workspace"))
            }
            Err(e) => response::error(e.context("Failed to check user role")),
        },
        Err(e) => response::error(e.context("Failed to check workspace membership")),
    }
}

async fn workspace_admin_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<HashMap<String, String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let Some(ws_str) = params.get("workspace_id") else {
        return response::bad_request(anyhow::anyhow!("Missing workspace_id"));
    };
    let Ok(workspace_id) = Uuid::parse_str(ws_str) else {
        return response::bad_request(anyhow::anyhow!("Invalid workspace_id"));
    };
    match state.db.get_workspace_member(&workspace_id, &user_id).await {
        Ok(Some(member)) if member.permissions == WorkspacePermissions::Admin => {
            next.run(req).await
        }
        Err(e) => response::error(e.context("Failed to get workspace member")),
        _ => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => next.run(req).await,
            Ok(false) => response::forbidden(anyhow::anyhow!("Insufficient permissions")),
            Err(e) => response::error(e.context("Failed to check user role")),
        },
    }
}

async fn group_admin_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<Vec<String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let group_id_str = match params.first() {
        Some(id) => id,
        None => {
            return response::bad_request(anyhow::anyhow!("Missing group_id"));
        }
    };
    let group_id = match Uuid::parse_str(group_id_str) {
        Ok(id) => id,
        Err(e) => {
            return response::bad_request(Error::from(e).context("Failed to parse group_id"));
        }
    };
    match state.db.get_group_member(&group_id, &user_id).await {
        Ok(Some(member)) if member.role == GroupRole::Admin => next.run(req).await,
        Err(e) => response::error(e.context("Failed to get group member")),
        _ => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => next.run(req).await,
            Ok(false) => response::forbidden(anyhow::anyhow!("Insufficient permissions")),
            Err(e) => response::error(e.context("Failed to check user role")),
        },
    }
}

async fn system_admin_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    match state.iam.user_has_role(&user_id, UserRole::Admin).await {
        Ok(true) => next.run(req).await,
        Ok(false) => response::forbidden(anyhow::anyhow!("Insufficient permissions")),
        Err(e) => response::error(e.context("Failed to check user role")),
    }
}

async fn group_members_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<Vec<String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let group_id_str = match params.first() {
        Some(id) => id,
        None => {
            return response::bad_request(anyhow::anyhow!("Missing group_id"));
        }
    };
    let group_id = match Uuid::parse_str(group_id_str) {
        Ok(id) => id,
        Err(e) => {
            return response::bad_request(Error::from(e).context("Failed to parse group_id"));
        }
    };
    match state.db.get_group(&group_id).await {
        Ok(Some(_)) => { /* proceed */ }
        Ok(None) => return next.run(req).await,
        Err(e) => return response::error(e.context("Failed to get group")),
    }
    match state.db.is_user_in_group(&group_id, &user_id).await {
        Ok(true) => next.run(req).await,
        Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
            Ok(true) => next.run(req).await,
            Ok(false) => response::forbidden(anyhow::anyhow!("User is not a member of the group")),
            Err(e) => response::error(e.context("Failed to check user role")),
        },
        Err(e) => response::error(e.context("Failed to check group membership")),
    }
}

async fn thread_members_only_mw(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(params): Path<Vec<String>>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let thread_id_str = match params.first() {
        Some(id) => id,
        None => {
            return response::bad_request(anyhow!("missing thread_id in path"));
        }
    };
    let thread_id = match Uuid::parse_str(thread_id_str) {
        Ok(id) => id,
        Err(e) => {
            return response::bad_request(Error::from(e).context("Failed to parse thread_id"));
        }
    };
    match state.db.get_thread(&thread_id).await {
        Ok(Some(_)) => match state.db.is_thread_visible_to(&thread_id, &user_id).await {
            Ok(true) => next.run(req).await,
            Ok(false) => match state.iam.user_has_role(&user_id, UserRole::Admin).await {
                Ok(true) => next.run(req).await,
                Ok(false) => {
                    response::forbidden(anyhow::anyhow!("User is not a member of the thread"))
                }
                Err(e) => response::error(e.context("Failed to check user role")),
            },
            Err(e) => response::error(e.context("Failed to check thread membership")),
        },
        Ok(None) => next.run(req).await,
        Err(e) => response::error(e.context("Failed to get thread")),
    }
}
