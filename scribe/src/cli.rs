use crate::{
    args,
    client::{
        Agent, Client, CreateWorkspaceRequest, Group, GroupMember, ListUserWorkspacesParams,
        MemberType, PaginationParams, Workspace, WorkspaceMember, WorkspaceStorage,
    },
};
use anyhow::{Context, Result, anyhow};
use owo_colors::OwoColorize;
use synapse_iam_client::Client as IamClient;
use uuid::Uuid;

pub mod agent {
    use crate::{args, cli};
    use anyhow::Result;

    pub async fn entry(args: args::AgentCommands) -> Result<()> {
        match args {
            args::AgentCommands::Create(args) => cli::create_agent(args).await,
            args::AgentCommands::Delete(args) => cli::delete_agent(args).await,
            args::AgentCommands::Get(args) => cli::get_agent(args).await,
            args::AgentCommands::List(args) => cli::list_agents(args).await,
        }
    }
}

pub mod group {
    use crate::{args, cli};
    use anyhow::Result;

    pub mod members {
        use super::*;

        pub async fn entry(args: args::GroupMemberCommands) -> Result<()> {
            match args {
                args::GroupMemberCommands::Add(args) => cli::add_group_member(args).await,
                args::GroupMemberCommands::Remove(args) => cli::remove_group_member(args).await,
                args::GroupMemberCommands::List(args) => cli::list_group_members(args).await,
            }
        }
    }

    pub async fn entry(args: args::GroupCommands) -> Result<()> {
        match args {
            args::GroupCommands::Create(args) => cli::create_group(args).await,
            args::GroupCommands::Delete(args) => cli::delete_group(args).await,
            args::GroupCommands::Get(args) => cli::get_group(args).await,
            args::GroupCommands::List(args) => cli::list_groups(args).await,
            args::GroupCommands::Members(args) => members::entry(args).await,
            args::GroupCommands::Lookup(args) => cli::lookup_group(args).await,
        }
    }
}

pub mod thread {
    use crate::{args, cli};
    use anyhow::Result;

    pub mod members {
        use super::*;

        pub async fn entry(args: args::ThreadMemberCommands) -> Result<()> {
            match args {
                args::ThreadMemberCommands::Add(args) => cli::add_thread_member(args).await,
                args::ThreadMemberCommands::Remove(args) => cli::remove_thread_member(args).await,
                args::ThreadMemberCommands::List(args) => cli::list_thread_members(args).await,
            }
        }
    }

    pub async fn entry(args: args::ThreadCommands) -> Result<()> {
        match args {
            args::ThreadCommands::Get(args) => cli::get_thread(args).await,
            args::ThreadCommands::List(args) => cli::list_threads(args).await,
            args::ThreadCommands::Delete(args) => cli::delete_thread(args).await,
            args::ThreadCommands::Members(args) => members::entry(args).await,
        }
    }
}

pub mod workspace {
    use crate::{args, cli};
    use anyhow::Result;

    pub mod members {
        use super::*;
        pub async fn entry(args: args::WorkspaceMemberCommands) -> Result<()> {
            match args {
                args::WorkspaceMemberCommands::Add(args) => cli::add_workspace_member(args).await,
                args::WorkspaceMemberCommands::Remove(args) => {
                    cli::remove_workspace_member(args).await
                }
                args::WorkspaceMemberCommands::List(args) => {
                    cli::list_workspace_members(args).await
                }
            }
        }
    }

    pub async fn entry(args: args::WorkspaceCommands) -> Result<()> {
        match args {
            args::WorkspaceCommands::Get(args) => cli::get_workspace(args).await,
            args::WorkspaceCommands::List(args) => cli::list_workspaces(args).await,
            args::WorkspaceCommands::Create(args) => cli::create_workspace(args).await,
            args::WorkspaceCommands::Delete(args) => cli::delete_workspace(args).await,
            args::WorkspaceCommands::Members(args) => members::entry(args).await,
            args::WorkspaceCommands::Lookup(args) => cli::lookup_workspace(args).await,
        }
    }
}

pub async fn new_client(args: args::ServiceArgs) -> Result<Client> {
    let endpoint = args.endpoint.unwrap_or_else(|| {
        std::env::var("SCRIBE_ENDPOINT").unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
    });
    Ok(Client::new_with_jwt(
        &endpoint,
        synapse_iam::cli::from_auth(&args.auth).await?,
    ))
}

pub async fn get_group(args: args::GetGroup) -> Result<()> {
    let client = new_client(args.service).await?;
    let group = match Uuid::parse_str(&args.group) {
        Ok(id) => client.get_group(&id).await?,
        _ => client
            .get_group_by_name(&args.group)
            .await
            .context("Failed to get group by name")?,
    };
    match group {
        Some(group) => {
            println!("{}", serde_json::to_string_pretty(&group)?);
        }
        None => {
            println!(
                "{}",
                "⚠️  Group not found with the provided identifier.".yellow()
            );
        }
    }
    Ok(())
}

pub async fn list_group_members(args: args::ListGroupMembers) -> Result<()> {
    let client = new_client(args.service).await?;
    let group_id = match Uuid::parse_str(&args.group) {
        Ok(id) => id,
        _ => client
            .lookup_group(&args.group)
            .await
            .context("Failed to get group by name")?
            .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
    };
    let members = client
        .list_group_members(
            &group_id,
            Some(PaginationParams {
                page: Some(args.page),
                limit: args.limit,
            }),
        )
        .await
        .context("Failed to list group members")?;
    println!("{}", serde_json::to_string_pretty(&members)?);
    Ok(())
}

pub async fn list_groups(args: args::ListGroups) -> Result<()> {
    let client = new_client(args.service).await?;
    let groups = client
        .list_groups(Some(PaginationParams {
            page: Some(args.page),
            limit: args.limit,
        }))
        .await
        .context("Failed to list groups")?;
    println!("{}", serde_json::to_string_pretty(&groups)?);
    Ok(())
}

pub async fn create_group(args: args::CreateGroup) -> Result<()> {
    let service_args = args.service;
    let client = new_client(service_args)
        .await
        .context("Failed to create client")?;
    let group_id = match args.id {
        Some(id) => id,
        None => match client.lookup_group(&args.name).await {
            Ok(Some(group_id)) => {
                println!(
                    "{}",
                    "⚠️  Group with the provided name already exists, using existing group ID."
                        .yellow()
                );
                group_id
            }
            Ok(None) => {
                println!(
                    "{}",
                    "⚠️  No group with that name exists, creating a new group.".yellow()
                );
                Uuid::new_v4()
            }
            Err(e) => {
                anyhow::bail!("Failed to check existing group: {}", e);
            }
        },
    };
    let now = chrono::Utc::now().timestamp_millis();
    let group = Group {
        id: group_id,
        name: args.name.clone(),
        annotations: None,
        description: None,
        created_at: now,
        creator_id: Uuid::nil(),
    };
    let group = client
        .create_group(&group)
        .await
        .context("Failed to create group")?;
    println!("{}", serde_json::to_string_pretty(&group)?);
    Ok(())
}

pub async fn delete_group(args: args::DeleteGroup) -> Result<()> {
    let client = new_client(args.service).await?;
    let group_id = match Uuid::parse_str(&args.group) {
        Ok(id) => id,
        _ => client
            .lookup_group(&args.group)
            .await
            .context("Failed to get group by name")?
            .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
    };
    client
        .delete_group(&group_id, None)
        .await
        .context("Failed to delete group")?;
    println!("{}", "✅ Group deleted successfully.".green());
    Ok(())
}

pub async fn add_group_member(args: args::AddGroupMember) -> Result<()> {
    let client = new_client(args.service.clone()).await?;
    let group_id = match Uuid::parse_str(&args.group) {
        Ok(id) => id,
        _ => client
            .lookup_group(&args.group)
            .await
            .context("Failed to get group by name")?
            .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
    };
    let user_id = match Uuid::parse_str(&args.member) {
        Ok(id) => id,
        _ => {
            let endpoint = args.service.endpoint.unwrap_or_else(|| {
                std::env::var("IAM_ENDPOINT")
                    .unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
            });
            match IamClient::new_with_jwt(
                &endpoint,
                if let Some(jwt) = &client.jwt {
                    jwt.lock().await.clone().into()
                } else {
                    None
                },
            )
            .lookup_user(&args.member)
            .await
            {
                Ok(Some(user_id)) => user_id,
                Ok(None) => {
                    anyhow::bail!("User not found with the provided username");
                }
                Err(e) => {
                    anyhow::bail!("Failed to lookup user by username: {}", e);
                }
            }
        }
    };
    client
        .add_group_member(
            &group_id,
            &GroupMember {
                joined_at: chrono::Utc::now().timestamp_millis(),
                user_id,
                role: args.role,
            },
        )
        .await
        .context("Failed to add group member")?;
    println!("{}", "✅ Group member added successfully.".green());
    Ok(())
}

pub async fn remove_group_member(args: args::RemoveGroupMember) -> Result<()> {
    let client = new_client(args.service.clone()).await?;
    let group_id = match Uuid::parse_str(&args.group) {
        Ok(id) => id,
        _ => client
            .lookup_group(&args.group)
            .await
            .context("Failed to get group by name")?
            .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
    };
    let user_id = match Uuid::parse_str(&args.member) {
        Ok(id) => id,
        _ => {
            let endpoint = args.service.endpoint.unwrap_or_else(|| {
                std::env::var("IAM_ENDPOINT")
                    .unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
            });
            IamClient::new_with_jwt(
                &endpoint,
                if let Some(jwt) = &client.jwt {
                    jwt.lock().await.clone().into()
                } else {
                    None
                },
            )
            .lookup_user(&args.member)
            .await
            .context("Failed to get user by username")?
            .ok_or_else(|| anyhow!("User not found with the provided username"))?
        }
    };
    client
        .remove_group_member(&group_id, &user_id)
        .await
        .context("Failed to remove group member")?;
    println!("{}", "✅ Group member removed successfully.".green());
    Ok(())
}

pub async fn get_workspace(args: args::GetWorkspace) -> Result<()> {
    let client = new_client(args.service).await?;
    let workspace = match Uuid::parse_str(&args.workspace) {
        Ok(id) => client.get_workspace(&id).await?,
        _ => client
            .get_workspace_by_name(&args.workspace)
            .await
            .context("Failed to lookup workspace")?,
    };
    match workspace {
        Some(workspace) => {
            println!("{}", serde_json::to_string_pretty(&workspace)?);
        }
        None => {
            println!(
                "{}",
                "⚠️  Workspace not found with the provided identifier.".yellow()
            );
        }
    }
    Ok(())
}

pub async fn list_workspace_members(args: args::ListWorkspaceMembers) -> Result<()> {
    let client = new_client(args.service).await?;
    let workspace_id = match Uuid::parse_str(&args.workspace) {
        Ok(id) => id,
        _ => client
            .lookup_workspace(&args.workspace)
            .await
            .context("Failed to lookup workspace")?
            .ok_or_else(|| anyhow!("Workspace not found with the provided name"))?,
    };
    let members = client
        .list_workspace_members(
            &workspace_id,
            Some(PaginationParams {
                page: Some(args.page),
                limit: args.limit,
            }),
        )
        .await
        .context("Failed to list workspace members")?;
    println!("{}", serde_json::to_string_pretty(&members)?);
    Ok(())
}

pub async fn list_workspaces(args: args::ListWorkspaces) -> Result<()> {
    let client = new_client(args.service.clone()).await?;
    let user_id = match &args.user {
        Some(user) => match Uuid::parse_str(&user) {
            Ok(id) => Some(id),
            _ => match synapse_iam::cli::new_client(args.service.auth.clone())
                .await
                .context("Failed to create IAM client")?
                .lookup_user(&user)
                .await
            {
                Ok(user_id) => user_id,
                Err(e) => {
                    anyhow::bail!("Failed to lookup user by username: {}", e);
                }
            },
        },
        None => None,
    };
    let workspaces = client
        .list_workspaces(Some(ListUserWorkspacesParams {
            pagination: PaginationParams {
                page: Some(args.page),
                limit: args.limit,
            },
            user_id: user_id,
        }))
        .await
        .context("Failed to list workspaces")?;
    println!("{}", serde_json::to_string_pretty(&workspaces)?);
    Ok(())
}

pub async fn create_workspace(args: args::CreateWorkspace) -> Result<()> {
    let service_args = args.service;
    let client = new_client(service_args)
        .await
        .context("Failed to create client")?;
    let workspace_id = match args.id {
        Some(id) => id,
        None => match client.lookup_workspace(&args.name).await {
            Ok(Some(id)) => id,
            Ok(None) => Uuid::new_v4(),
            Err(e) => {
                anyhow::bail!("Failed to check existing workspace: {}", e);
            }
        },
    };
    let now = chrono::Utc::now().timestamp_millis();
    let workspace = Workspace {
        id: workspace_id,
        name: args.name.clone(),
        annotations: None,
        description: None,
        created_at: now,
        creator_id: Uuid::nil(),
        updated_at: now,
        updater_id: Uuid::nil(),
    };
    let source_storage = WorkspaceStorage {
        bucket: args.source_bucket,
        access_key_id: args
            .source_access_key_id
            .as_deref()
            .unwrap_or_else(|| {
                args.access_key_id
                    .as_deref()
                    .expect("Either SOURCE_ACCESS_KEY_ID or SERVICE_ACCESS_KEY_ID must be provided")
            })
            .to_string(),
        secret_access_key: args
            .source_secret_access_key
            .as_deref()
            .unwrap_or_else(|| {
                args.secret_access_key.as_deref().expect(
                    "Either SOURCE_SECRET_ACCESS_KEY or SERVICE_SECRET_ACCESS_KEY must be provided",
                )
            })
            .to_string(),
        region: args.source_region.or_else(|| args.s3_region.clone()),
        endpoint: args.source_endpoint.or_else(|| args.s3_endpoint.clone()),
    };
    let thumbnail_storage = WorkspaceStorage {
        bucket: args.thumbnail_bucket,
        access_key_id: args
            .thumbnail_access_key_id
            .as_deref()
            .unwrap_or_else(|| {
                args.access_key_id
                    .as_deref()
                    .expect("Either THUMBNAIL_ACCESS_KEY_ID or SERVICE_ACCESS_KEY_ID must be provided")
            })
            .to_string(),
        secret_access_key: args
            .thumbnail_secret_access_key
            .as_deref()
            .unwrap_or_else(|| {
                args.secret_access_key.as_deref().expect(
                    "Either THUMBNAIL_SECRET_ACCESS_KEY or SERVICE_SECRET_ACCESS_KEY must be provided",
                )
            })
            .to_string(),
        region: args.thumbnail_region.or(args.s3_region),
        endpoint: args.thumbnail_endpoint.or_else(|| args.s3_endpoint.clone()),
    };
    let workspace = client
        .create_workspace(&CreateWorkspaceRequest {
            workspace,
            source_storage,
            thumbnail_storage,
        })
        .await
        .context("Failed to create workspace")?;
    println!("{}", serde_json::to_string_pretty(&workspace)?);
    Ok(())
}

pub async fn lookup_workspace(args: args::LookupWorkspace) -> Result<()> {
    let client = new_client(args.service).await?;
    match client.lookup_workspace(&args.workspace).await? {
        Some(workspace_id) => {
            println!("{}", workspace_id);
            Ok(())
        }
        None => Err(anyhow!("Workspace not found with the provided name")),
    }
}

pub async fn lookup_group(args: args::LookupGroup) -> Result<()> {
    let client = new_client(args.service).await?;
    match client.lookup_group(&args.group).await? {
        Some(group_id) => {
            println!("{}", group_id);
            Ok(())
        }
        None => Err(anyhow!("Group not found with the provided name")),
    }
}

pub async fn delete_workspace(args: args::DeleteWorkspace) -> Result<()> {
    let client = new_client(args.service).await?;
    let workspace_id = match Uuid::parse_str(&args.workspace) {
        Ok(id) => id,
        _ => client
            .lookup_workspace(&args.workspace)
            .await
            .context("Failed to lookup workspace")?
            .ok_or_else(|| anyhow!("Workspace not found with the provided id/name"))?,
    };
    client
        .delete_workspace(&workspace_id, None)
        .await
        .context("Failed to delete workspace")?;
    println!("{}", "✅ Workspace deleted successfully.".green());
    Ok(())
}

pub async fn add_workspace_member(args: args::AddWorkspaceMember) -> Result<()> {
    let client = new_client(args.service.clone()).await?;
    let workspace_id = match Uuid::parse_str(&args.workspace) {
        Ok(id) => id,
        _ => client
            .lookup_workspace(&args.workspace)
            .await
            .context("Failed to lookup workspace")?
            .ok_or_else(|| anyhow!("Workspace not found with the provided name"))?,
    };
    let member_id = match Uuid::parse_str(&args.member) {
        Ok(id) => id,
        _ => {
            let endpoint = args.service.endpoint.unwrap_or_else(|| {
                std::env::var("IAM_ENDPOINT")
                    .unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
            });
            match args.member_type {
                MemberType::User => IamClient::new_with_jwt(
                    &endpoint,
                    if let Some(jwt) = &client.jwt {
                        jwt.lock().await.clone().into()
                    } else {
                        None
                    },
                )
                .lookup_user(&args.member)
                .await
                .context("Failed to get user by username")?
                .ok_or_else(|| anyhow!("User not found with the provided username"))?,
                MemberType::Group => client
                    .lookup_group(&args.member)
                    .await
                    .context("Failed to get group by name")?
                    .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
            }
        }
    };
    client
        .add_workspace_member(
            &workspace_id,
            &WorkspaceMember {
                member_id,
                member_type: args.member_type,
                joined_at: chrono::Utc::now().timestamp_millis(),
                permissions: args.permissions,
            },
        )
        .await
        .context("Failed to add workspace member")?;
    println!("{}", "✅ Member added to workspace successfully.".green());
    Ok(())
}

pub async fn remove_workspace_member(args: args::RemoveWorkspaceMember) -> Result<()> {
    let client = new_client(args.service.clone()).await?;
    let workspace_id = match Uuid::parse_str(&args.workspace) {
        Ok(id) => id,
        _ => client
            .lookup_workspace(&args.workspace)
            .await
            .context("Failed to lookup workspace")?
            .ok_or_else(|| anyhow!("Workspace not found with the provided name"))?,
    };
    let member_id = match Uuid::parse_str(&args.member) {
        Ok(id) => id,
        _ => {
            let endpoint = args.service.endpoint.unwrap_or_else(|| {
                std::env::var("IAM_ENDPOINT")
                    .unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
            });
            match args.member_type {
                MemberType::User => IamClient::new_with_jwt(
                    &endpoint,
                    if let Some(jwt) = &client.jwt {
                        jwt.lock().await.clone().into()
                    } else {
                        None
                    },
                )
                .lookup_user(&args.member)
                .await
                .context("Failed to get user by username")?
                .ok_or_else(|| anyhow!("User not found with the provided username"))?,
                MemberType::Group => client
                    .lookup_group(&args.member)
                    .await
                    .context("Failed to get group by name")?
                    .ok_or_else(|| anyhow!("Group not found with the provided name"))?,
            }
        }
    };
    client
        .remove_workspace_member(&workspace_id, &member_id)
        .await
        .context("Failed to remove workspace member")?;
    println!(
        "{}",
        "✅ Member removed from workspace successfully.".green()
    );
    Ok(())
}

pub async fn get_thread(args: args::GetThread) -> Result<()> {
    let client = new_client(args.service).await?;
    match client.get_thread(&args.id).await? {
        Some(thread) => {
            println!("{}", serde_json::to_string_pretty(&thread)?);
            Ok(())
        }
        None => {
            println!(
                "{}",
                "⚠️  Thread not found with the provided identifier.".yellow()
            );
            Ok(())
        }
    }
}

pub async fn list_threads(args: args::ListThreads) -> Result<()> {
    let client = new_client(args.service).await?;
    let threads = client
        .list_threads(Some(PaginationParams {
            page: Some(args.page),
            limit: args.limit,
        }))
        .await
        .context("Failed to list threads")?;
    println!("{}", serde_json::to_string_pretty(&threads)?);
    Ok(())
}

pub async fn list_thread_members(args: args::ListThreadMembers) -> Result<()> {
    let client = new_client(args.service).await?;
    let members = client
        .list_thread_members(
            &args.id,
            Some(PaginationParams {
                page: Some(args.page),
                limit: args.limit,
            }),
        )
        .await
        .context("Failed to list thread members")?;
    println!("{}", serde_json::to_string_pretty(&members)?);
    Ok(())
}

pub async fn delete_thread(args: args::DeleteThread) -> Result<()> {
    let client = new_client(args.service).await?;
    client
        .delete_thread(&args.id)
        .await
        .context("Failed to delete thread")?;
    println!("{}", "✅ Thread deleted successfully.".green());
    Ok(())
}

pub async fn add_thread_member(args: args::AddThreadMember) -> Result<()> {
    let client = new_client(args.service).await?;
    client
        .add_thread_member(&args.thread_id, &args.user_id)
        .await
        .context("Failed to add thread member")?;
    println!("{}", "✅ Member added to thread successfully.".green());
    Ok(())
}

pub async fn remove_thread_member(args: args::RemoveThreadMember) -> Result<()> {
    let client = new_client(args.service).await?;
    client
        .remove_thread_member(&args.thread_id, &args.user_id)
        .await
        .context("Failed to remove thread member")?;
    println!("{}", "✅ Member removed from thread successfully.".green());
    Ok(())
}

pub async fn get_agent(args: args::GetAgent) -> Result<()> {
    let client = new_client(args.service).await?;
    let agent_id = match Uuid::parse_str(&args.agent) {
        Ok(id) => id,
        _ => match client
            .lookup_agent(&args.agent)
            .await
            .context("Failed to lookup agent")?
        {
            Some(agent_id) => agent_id,
            None => {
                anyhow::bail!("Agent not found with the provided name");
            }
        },
    };
    let agent = client.get_agent(&agent_id).await?;
    match agent {
        Some(agent) => {
            println!("{}", serde_json::to_string_pretty(&agent)?);
        }
        None => {
            println!(
                "{}",
                "⚠️  Agent not found with the provided identifier.".yellow()
            );
        }
    }
    Ok(())
}

pub async fn create_agent(args: args::CreateAgent) -> Result<()> {
    let client = new_client(args.service).await?;
    let now = chrono::Utc::now().timestamp_millis();
    let agent = client
        .create_agent(&Agent {
            id: args.id.unwrap_or_else(Uuid::new_v4),
            name: args.name,
            endpoint: args.endpoint,
            annotations: match args.annotations_json {
                Some(json_str) => Some(
                    serde_json::from_str(&json_str).context("Failed to parse annotations JSON")?,
                ),
                None => None,
            },
            description: args.description,
            created_at: now,
            creator_id: Uuid::nil(),
            updated_at: now,
            updater_id: Uuid::nil(),
        })
        .await?;
    println!("{}", serde_json::to_string_pretty(&agent)?);
    Ok(())
}

pub async fn delete_agent(args: args::DeleteAgent) -> Result<()> {
    let client = new_client(args.service).await?;
    let agent_id = match Uuid::parse_str(&args.agent) {
        Ok(id) => id,
        _ => match client
            .lookup_agent(&args.agent)
            .await
            .context("Failed to lookup agent")?
        {
            Some(agent_id) => agent_id,
            None => {
                anyhow::bail!("Agent not found with the provided name");
            }
        },
    };
    client.delete_agent(&agent_id).await?;
    Ok(())
}

pub async fn list_agents(args: args::ListAgents) -> Result<()> {
    let client = new_client(args.service).await?;
    let agents = client
        .list_agents(Some(PaginationParams {
            page: Some(args.page),
            limit: Some(args.limit),
        }))
        .await?;
    println!("{}", serde_json::to_string_pretty(&agents)?);
    Ok(())
}
