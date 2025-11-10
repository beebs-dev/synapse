use clap::{Parser, Subcommand};
use uuid::Uuid;

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Subcommand)]
pub enum Commands {
    /// Run the search service HTTP server
    Server(ServerArgs),

    #[command(flatten)]
    Iam(IamCommands),
}

#[derive(Debug, Clone, Subcommand)]
pub enum IamCommands {
    Login(LoginArgs),

    #[command(subcommand)]
    User(UserCommands),
}

#[derive(Debug, Clone, Subcommand)]
pub enum UserCommands {
    Create(CreateUserArgs),
    Delete(DeleteUserArgs),
    List(ListUsersArgs),
    Get(GetUserArgs),
    Lookup(LookupUserArgs),
}

#[derive(Parser, Debug, Clone)]
pub struct ServiceArgs {
    #[arg(long, short = 'e', env = "SYNAPSE_ENDPOINT")]
    pub endpoint: Option<String>,

    #[clap(flatten)]
    pub auth: Auth,
}

#[derive(Parser, Debug, Clone)]
pub struct BasicAuth {
    /// Basic auth username
    #[arg(long, env = "SYNAPSE_AUTH_USERNAME")]
    pub basic_auth_username: Option<String>,

    /// Basic auth password
    #[arg(long, env = "SYNAPSE_AUTH_PASSWORD")]
    pub basic_auth_password: Option<String>,
}

#[derive(Parser, Debug, Clone)]
pub struct Auth {
    #[arg(long, env = "SYNAPSE_IAM_ENDPOINT")]
    pub iam_endpoint: Option<String>,

    #[arg(long, short = 't', env = "SYNAPSE_ACCESS_TOKEN")]
    pub access_token: Option<String>,

    #[clap(flatten)]
    pub basic_auth: Option<BasicAuth>,
}

#[derive(Debug, Clone, clap::Args)]
pub struct ServerArgs {
    #[arg(long, env = "NODE_ID", required = true)]
    pub node_id: String,

    #[command(flatten)]
    pub kc: synapse_common::args::KeycloakArgs,

    #[arg(long, env = "INTERNAL_PORT", required = true)]
    pub internal_port: u16,

    #[arg(long, env = "PUBLIC_PORT", required = true)]
    pub public_port: u16,
}

#[derive(Debug, Clone, clap::Args)]
pub struct LoginArgs {
    #[arg(long, short = 'u', env = "USERNAME", required = true)]
    pub username: String,

    #[arg(long, short = 'p', env = "PASSWORD", required = true)]
    pub password: String,

    #[arg(long, env = "PRINT", default_value_t = false)]
    pub print: bool,

    #[arg(long, short = 'e', env = "SYNAPSE_ENDPOINT")]
    pub endpoint: Option<String>,
}

#[derive(Debug, Clone, clap::Args)]
pub struct CreateUserArgs {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "USER_ID", alias = "id")]
    pub user_id: Option<Uuid>,

    #[arg(long, env = "USERNAME")]
    pub username: String,

    #[arg(long, env = "EMAIL")]
    pub email: String,

    #[arg(long, env = "FIRST_NAME")]
    pub first_name: Option<String>,

    #[arg(long, env = "LAST_NAME")]
    pub last_name: Option<String>,
}

#[derive(Debug, Clone, clap::Args)]
pub struct DeleteUserArgs {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "USER_ID", alias = "id")]
    pub user_id: Option<Uuid>,

    #[arg(long, short = 'u', env = "USERNAME", alias = "name")]
    pub username: Option<String>,
}

#[derive(Debug, Clone, clap::Args)]
pub struct ListUsersArgs {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value = "1")]
    pub page: usize,

    #[arg(long, short = 'l', env = "LIMIT", default_value = "10")]
    pub limit: usize,
}

#[derive(Debug, Clone, clap::Args)]
pub struct GetUserArgs {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "USER_ID", alias = "id")]
    pub user_id: Option<Uuid>,

    #[arg(long, short = 'u', env = "USERNAME", alias = "name")]
    pub username: Option<String>,
}

#[derive(Debug, Clone, clap::Args)]
pub struct LookupUserArgs {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub user: String,
}
