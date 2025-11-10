use clap::{Parser, Subcommand};
use serde_json::Value;
use uuid::Uuid;

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    Server(ServerArgs),

    #[command(flatten)]
    Fs(FsCommands),
}

#[derive(Subcommand, Debug, Clone)]
pub enum FsCommands {
    Ls(LsArgs),
    Mv(MvArgs),
    Rm(RmArgs),
    MkDir(MkDirArgs),
}

#[derive(Parser, Debug, Clone)]
pub struct ClientArgs {
    /// Service endpoint (public or internal)
    #[arg(long, short = 'e', env = "SYNAPSE_ENDPOINT")]
    pub endpoint: Option<String>,

    #[clap(flatten)]
    pub auth: synapse_iam::args::Auth,
}

/// Command line arguments for the proxy
#[derive(Parser, Debug, Clone)]
pub struct ServerArgs {
    #[arg(long, env = "INTERNAL_PORT", default_value_t = 80)]
    pub internal_port: u16,

    #[arg(long, env = "PUBLIC_PORT", default_value_t = 80)]
    pub public_port: u16,

    #[arg(long, env = "NODE_ID", required = true)]
    pub node_id: String,

    #[arg(long, env = "SCRIBE_ENDPOINT", required = true)]
    pub scribe_endpoint: String,

    #[arg(long, env = "IAM_ENDPOINT", required = true)]
    pub iam_endpoint: String,

    #[command(flatten)]
    pub db: synapse_common::args::DatabaseArgs,

    #[command(flatten)]
    pub kc: synapse_common::args::KeycloakArgs,

    #[command(flatten)]
    pub redis: synapse_common::args::RedisArgs,

    #[arg(long, env = "AUDIT_PRIVATE_KEY", required = true)]
    pub audit_private_key: String,
}

/// Command line arguments for the proxy
#[derive(Parser, Debug, Clone)]
pub struct LsArgs {
    #[command(flatten)]
    pub client: ClientArgs,

    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    #[arg(default_value = "/")]
    pub path: String,

    #[arg(long, default_value_t = 1)]
    pub page: i64,

    #[arg(long, default_value_t = 100)]
    pub limit: i64,
}

/// Command line arguments for the proxy
#[derive(Parser, Debug, Clone)]
pub struct MvArgs {
    #[command(flatten)]
    pub client: ClientArgs,

    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    pub source: String,

    pub destination: String,
}

/// Command line arguments for the proxy
#[derive(Parser, Debug, Clone)]
pub struct RmArgs {
    #[command(flatten)]
    pub client: ClientArgs,

    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    #[arg(long, short = 'r', env = "RECURSIVE", default_value_t = false)]
    pub recursive: bool,

    pub path: String,
}

/// Command line arguments for the proxy
#[derive(Parser, Debug, Clone)]
pub struct MkDirArgs {
    #[command(flatten)]
    pub client: ClientArgs,

    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    #[arg(long, short = 'a', env = "ANNOTATIONS")]
    pub annotations: Option<Value>,

    pub path: String,
}
