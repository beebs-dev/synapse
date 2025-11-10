use anyhow::{Result, anyhow};
use synapse_common::cli::default_workspace_id;
use synapse_scribe::client::PaginationParams;
use uuid::Uuid;

use crate::{args, client};

pub async fn entry(args: args::FsCommands) -> Result<()> {
    match args {
        args::FsCommands::Ls(args) => ls(args).await,
        args::FsCommands::Mv(args) => mv(args).await,
        args::FsCommands::Rm(args) => rm(args).await,
        args::FsCommands::MkDir(args) => mkdir(args).await,
    }
}

pub async fn new_client(args: args::ClientArgs) -> Result<client::Client> {
    let endpoint = args.endpoint.unwrap_or_else(|| {
        std::env::var("FS_ENDPOINT").unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
    });
    Ok(client::Client::new_with_jwt(
        &endpoint,
        synapse_iam::cli::from_auth(&args.auth).await?,
    ))
}

pub async fn determine_workspace_id(passed: &Option<Uuid>) -> Result<Uuid> {
    if let Some(gid) = passed {
        Ok(*gid)
    } else {
        default_workspace_id().await
    }
}

pub async fn ls(args: args::LsArgs) -> Result<()> {
    let workspace_id = determine_workspace_id(&args.workspace_id).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &new_client(args.client)
                .await?
                .ls(
                    &workspace_id,
                    args.path,
                    Some(PaginationParams {
                        page: Some(args.page),
                        limit: Some(args.limit),
                    })
                )
                .await?,
        )?
    );
    Ok(())
}

pub async fn rm(args: args::RmArgs) -> Result<()> {
    let workspace_id = determine_workspace_id(&args.workspace_id).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &new_client(args.client)
                .await?
                .rm(&workspace_id, args.path, args.recursive, None)
                .await?,
        )?
    );
    Ok(())
}

pub async fn mv(args: args::MvArgs) -> Result<()> {
    let workspace_id = determine_workspace_id(&args.workspace_id).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &new_client(args.client)
                .await?
                .mv(&workspace_id, args.source, args.destination, None)
                .await?,
        )?
    );
    Ok(())
}

pub async fn mkdir(args: args::MkDirArgs) -> Result<()> {
    let workspace_id = determine_workspace_id(&args.workspace_id).await?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &new_client(args.client)
                .await?
                .mkdir(&workspace_id, args.path, args.annotations, None)
                .await?,
        )?
    );
    Ok(())
}
