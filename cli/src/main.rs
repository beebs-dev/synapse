use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Commands {
    #[command(flatten)]
    Iam(synapse_iam::args::IamCommands),

    #[command(subcommand)]
    #[command(alias = "filesystem")]
    Fs(FsCommands),

    #[command(subcommand)]
    #[command(alias = "a")]
    #[command(alias = "agents")]
    Agent(synapse_scribe::args::AgentCommands),

    #[command(subcommand)]
    #[command(alias = "g")]
    #[command(alias = "groups")]
    Group(synapse_scribe::args::GroupCommands),

    #[command(subcommand)]
    #[command(alias = "ws")]
    #[command(alias = "workspaces")]
    Workspace(synapse_scribe::args::WorkspaceCommands),

    #[command(subcommand)]
    #[command(alias = "t")]
    #[command(alias = "threads")]
    Thread(synapse_scribe::args::ThreadCommands),

    #[command(subcommand)]
    #[command(alias = "c")]
    #[command(alias = "cfg")]
    Config(ConfigCommands),
}

#[derive(Debug, Clone, Subcommand)]
pub enum ConfigCommands {
    UseWorkspace(UseWorkspaceArgs),
    DefaultWorkspace,
}

#[derive(Debug, Clone, clap::Args)]
pub struct UseWorkspaceArgs {
    #[clap(flatten)]
    pub service: synapse_scribe::args::ServiceArgs,

    pub workspace: String,
}

#[derive(Debug, Clone, Subcommand)]
pub enum FsCommands {
    #[command(flatten)]
    Base(synapse_fs::args::FsCommands),

    #[command(alias = "ul")]
    #[command(alias = "up")]
    Upload(synapse_vault::args::UploadArgs),

    #[command(alias = "dl")]
    #[command(alias = "down")]
    Download(synapse_vault::args::DownloadArgs),
}

#[tokio::main]
async fn main() -> Result<()> {
    match Cli::parse().command {
        Commands::Iam(args) => synapse_iam::cli::entry(args).await,
        Commands::Fs(args) => match args {
            FsCommands::Base(args) => synapse_fs::cli::entry(args).await,
            FsCommands::Upload(args) => synapse_vault::cli::upload(args).await,
            FsCommands::Download(args) => synapse_vault::cli::download(args).await,
        },
        Commands::Agent(args) => synapse_scribe::cli::agent::entry(args).await,
        Commands::Workspace(args) => synapse_scribe::cli::workspace::entry(args).await,
        Commands::Group(args) => synapse_scribe::cli::group::entry(args).await,
        Commands::Thread(args) => synapse_scribe::cli::thread::entry(args).await,
        Commands::Config(args) => match args {
            ConfigCommands::UseWorkspace(args) => cli::use_workspace(args).await,
            ConfigCommands::DefaultWorkspace => cli::default_workspace().await,
        },
    }
}

mod cli {
    use super::*;
    use anyhow::{Context, anyhow};
    use synapse_common::cli::{load_config, write_config};
    use uuid::Uuid;

    pub async fn use_workspace(args: UseWorkspaceArgs) -> Result<()> {
        let workspace = match Uuid::parse_str(&args.workspace) {
            Ok(id) => id,
            _ => match synapse_scribe::cli::new_client(args.service)
                .await
                .context("Failed to create client")?
                .lookup_workspace(&args.workspace)
                .await
                .context("Failed to lookup workspace")?
            {
                Some(id) => id,
                None => {
                    return Err(anyhow!("Workspace not found with the provided name"));
                }
            },
        };
        let mut config = load_config()
            .await
            .context("Failed to load config")?
            .unwrap_or_default();
        config.default_workspace_id = Some(workspace);
        write_config(None, &config).await?;
        println!("Default workspace set to {}", workspace);
        Ok(())
    }

    pub async fn default_workspace() -> Result<()> {
        match load_config().await.context("Failed to load config")? {
            Some(config) => {
                if let Some(workspace_id) = config.default_workspace_id {
                    println!("{}", workspace_id);
                    Ok(())
                } else {
                    Err(anyhow!("No default workspace set"))
                }
            }
            None => {
                println!("No config found");
                Ok(())
            }
        }
    }
}
