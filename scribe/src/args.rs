use clap::{Parser, Subcommand};
use serde_json::Value;
use uuid::Uuid;

use crate::client::{GroupRole, MemberType, WorkspacePermissions};

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    Server(ServerArgs),

    #[command(subcommand)]
    #[command(alias = "a")]
    #[command(alias = "agents")]
    Agent(AgentCommands),

    #[command(subcommand)]
    #[command(alias = "ws")]
    #[command(alias = "workspaces")]
    Workspace(WorkspaceCommands),

    #[command(subcommand)]
    #[command(alias = "g")]
    #[command(alias = "groups")]
    Group(GroupCommands),

    #[command(subcommand)]
    #[command(alias = "t")]
    #[command(alias = "threads")]
    Thread(ThreadCommands),
}

#[derive(Debug, Clone, Subcommand)]
pub enum ThreadCommands {
    #[command(alias = "del")]
    Delete(DeleteThread),

    #[command(alias = "inspect")]
    #[command(alias = "info")]
    Get(GetThread),

    #[command(alias = "ls")]
    List(ListThreads),

    #[command(alias = "mem")]
    #[command(alias = "member")]
    #[command(subcommand)]
    Members(ThreadMemberCommands),
}

#[derive(Debug, Clone, Subcommand)]
pub enum ThreadMemberCommands {
    Add(AddThreadMember),

    #[command(alias = "rm")]
    #[command(alias = "del")]
    Remove(RemoveThreadMember),

    #[command(alias = "ls")]
    List(ListThreadMembers),
}

#[derive(Debug, Clone, Subcommand)]
pub enum GroupCommands {
    Create(CreateGroup),

    #[command(alias = "del")]
    Delete(DeleteGroup),

    #[command(alias = "inspect")]
    #[command(alias = "info")]
    Get(GetGroup),

    #[command(alias = "ls")]
    List(ListGroups),

    #[command(alias = "mem")]
    #[command(alias = "member")]
    #[command(subcommand)]
    Members(GroupMemberCommands),

    #[command(alias = "l")]
    #[command(alias = "lu")]
    Lookup(LookupGroup),
}

#[derive(Debug, Clone, Subcommand)]
pub enum GroupMemberCommands {
    Add(AddGroupMember),

    #[command(alias = "rm")]
    #[command(alias = "del")]
    Remove(RemoveGroupMember),

    #[command(alias = "ls")]
    List(ListGroupMembers),
}

#[derive(Debug, Clone, Subcommand)]
pub enum AgentCommands {
    Get(GetAgent),

    Create(CreateAgent),

    #[command(alias = "rm")]
    #[command(alias = "del")]
    Delete(DeleteAgent),

    #[command(alias = "ls")]
    List(ListAgents),
}

#[derive(Debug, Clone, Subcommand)]
pub enum WorkspaceCommands {
    Create(CreateWorkspace),

    #[command(alias = "del")]
    Delete(DeleteWorkspace),

    #[command(alias = "ls")]
    List(ListWorkspaces),

    #[command(alias = "inspect")]
    #[command(alias = "info")]
    Get(GetWorkspace),

    #[command(alias = "mem")]
    #[command(alias = "member")]
    #[command(subcommand)]
    Members(WorkspaceMemberCommands),

    #[command(alias = "l")]
    #[command(alias = "lu")]
    Lookup(LookupWorkspace),
}

#[derive(Debug, Clone, Subcommand)]
pub enum WorkspaceMemberCommands {
    Add(AddWorkspaceMember),

    #[command(alias = "rm")]
    #[command(alias = "del")]
    Remove(RemoveWorkspaceMember),

    #[command(alias = "ls")]
    List(ListWorkspaceMembers),
}

#[derive(Parser, Debug, Clone)]
pub struct ServerArgs {
    #[arg(long, env = "NODE_ID", required = true)]
    pub node_id: String,

    #[arg(long, env = "PUBLIC_PORT", default_value_t = 3000)]
    pub public_port: u16,

    #[arg(long, env = "INTERNAL_PORT", default_value_t = 80)]
    pub internal_port: u16,

    #[arg(long, env = "IAM_ENDPOINT", required = true)]
    pub iam_endpoint: String,

    #[command(flatten)]
    pub db: synapse_common::args::DatabaseArgs,

    #[command(flatten)]
    pub redis: synapse_common::args::RedisArgs,

    #[command(flatten)]
    pub keycloak: synapse_common::args::KeycloakArgs,

    #[command(flatten)]
    pub nats: synapse_common::args::NatsArgs,
}

#[derive(Parser, Debug, Clone)]
pub struct LookupWorkspace {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub workspace: String,
}

#[derive(Parser, Debug, Clone)]
pub struct LookupGroup {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub group: String,
}

#[derive(Parser, Debug, Clone)]
pub struct CreateAgent {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "AGENT_ID")]
    pub id: Option<Uuid>,

    #[arg(long, env = "AGENT_NAME")]
    pub name: String,

    #[arg(long, env = "AGENT_ENDPOINT")]
    pub endpoint: String,

    #[arg(long, env = "AGENT_DESCRIPTION")]
    pub description: Option<String>,

    #[arg(long, env = "AGENT_ANNOTATIONS_JSON")]
    pub annotations_json: Option<String>,
}

#[derive(Parser, Debug, Clone)]
pub struct DeleteAgent {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub agent: String,
}

#[derive(Parser, Debug, Clone)]
pub struct GetAgent {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub agent: String,
}

#[derive(Parser, Debug, Clone)]
pub struct ListAgents {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT", default_value_t = 100)]
    pub limit: i64,
}

#[derive(Parser, Debug, Clone)]
pub struct CreateWorkspace {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "WORKSPACE_ID")]
    pub id: Option<Uuid>,

    #[arg(long, env = "WORKSPACE_NAME", required = true)]
    pub name: String,

    #[arg(long, env = "SOURCE_BUCKET", required = true)]
    pub source_bucket: String,

    #[arg(long, env = "SOURCE_ACCESS_KEY_ID")]
    pub source_access_key_id: Option<String>,

    #[arg(long, env = "SOURCE_SECRET_ACCESS_KEY")]
    pub source_secret_access_key: Option<String>,

    #[arg(long, env = "SOURCE_ENDPOINT")]
    pub source_region: Option<String>,

    #[arg(long, env = "SOURCE_ENDPOINT")]
    pub source_endpoint: Option<String>,

    #[arg(long, env = "THUMBNAIL_BUCKET", required = true)]
    pub thumbnail_bucket: String,

    #[arg(long, env = "THUMBNAIL_ACCESS_KEY_ID")]
    pub thumbnail_access_key_id: Option<String>,

    #[arg(long, env = "THUMBNAIL_SECRET_ACCESS_KEY")]
    pub thumbnail_secret_access_key: Option<String>,

    #[arg(long, env = "THUMBNAIL_REGION")]
    pub thumbnail_region: Option<String>,

    #[arg(long, env = "THUMBNAIL_ENDPOINT")]
    pub thumbnail_endpoint: Option<String>,

    #[arg(long, env = "S3_ENDPOINT")]
    pub s3_endpoint: Option<String>,

    #[arg(long, env = "S3_REGION")]
    pub s3_region: Option<String>,

    #[arg(long, env = "ACCESS_KEY_ID")]
    pub access_key_id: Option<String>,

    #[arg(long, env = "SECRET_ACCESS_KEY")]
    pub secret_access_key: Option<String>,
}

#[derive(Parser, Debug, Clone)]
pub struct GetWorkspace {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub workspace: String,
}

#[derive(Parser, Debug, Clone)]
pub struct ListWorkspaceMembers {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,

    pub workspace: String,
}

#[derive(Parser, Debug, Clone)]
pub struct ListWorkspaces {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'u', env = "WORKSPACE_USER")]
    pub user: Option<String>,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,
}

#[derive(Parser, Debug, Clone)]
pub struct DeleteWorkspace {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub workspace: String,
}

#[derive(Parser, Debug, Clone)]
pub struct AddWorkspaceMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "WORKSPACE")]
    pub workspace: String,

    #[arg(long, env = "MEMBER")]
    pub member: String,

    #[arg(long, env = "MEMBER_TYPE")]
    pub member_type: MemberType,

    #[arg(long, env = "PERMISSIONS", default_value = "rw")]
    pub permissions: WorkspacePermissions,
}

#[derive(Parser, Debug, Clone)]
pub struct RemoveWorkspaceMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "WORKSPACE")]
    pub workspace: String,

    #[arg(long, env = "MEMBER")]
    pub member: String,

    #[arg(long, env = "MEMBER_TYPE")]
    pub member_type: MemberType,
}

#[derive(Parser, Debug, Clone)]
pub struct GetThread {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub id: Uuid,
}

#[derive(Parser, Debug, Clone)]
pub struct ListThreads {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,
}

#[derive(Parser, Debug, Clone)]
pub struct ListThreadMembers {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,

    pub id: Uuid,
}

#[derive(Parser, Debug, Clone)]
pub struct DeleteThread {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub id: Uuid,
}

#[derive(Parser, Debug, Clone)]
pub struct AddThreadMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "THREAD_ID", required = true)]
    pub thread_id: Uuid,

    #[arg(long, env = "USER_ID", required = true)]
    pub user_id: Uuid,
}

#[derive(Parser, Debug, Clone)]
pub struct RemoveThreadMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "THREAD_ID", required = true)]
    pub thread_id: Uuid,

    #[arg(long, env = "USER_ID", required = true)]
    pub user_id: Uuid,
}

#[derive(Parser, Debug, Clone)]
pub struct ServiceArgs {
    #[arg(long, short = 'e', env = "SYNAPSE_ENDPOINT")]
    pub endpoint: Option<String>,

    #[clap(flatten)]
    pub auth: synapse_iam::args::Auth,
}

#[derive(Parser, Debug, Clone)]
pub struct GetGroup {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub group: String,
}

#[derive(Parser, Debug, Clone)]
pub struct ListGroupMembers {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,

    pub group: String,
}

#[derive(Parser, Debug, Clone)]
pub struct ListGroups {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, short = 'p', env = "PAGE", default_value_t = 1)]
    pub page: i64,

    #[arg(long, short = 'l', env = "LIMIT")]
    pub limit: Option<i64>,
}

#[derive(Parser, Debug, Clone)]
pub struct DeleteGroup {
    #[clap(flatten)]
    pub service: ServiceArgs,

    pub group: String,
}

#[derive(Parser, Debug, Clone)]
pub struct AddGroupMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "GROUP")]
    pub group: String,

    #[arg(long, env = "MEMBER")]
    pub member: String,

    #[arg(long, env = "ROLE", default_value_t = GroupRole::User)]
    pub role: GroupRole,
}

#[derive(Parser, Debug, Clone)]
pub struct RemoveGroupMember {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "GROUP")]
    pub group: String,

    #[arg(long, env = "MEMBER")]
    pub member: String,
}

#[derive(Parser, Debug, Clone)]
pub struct CreateGroup {
    #[clap(flatten)]
    pub service: ServiceArgs,

    #[arg(long, env = "GROUP_ID")]
    pub id: Option<Uuid>,

    #[arg(long, env = "GROUP_NAME")]
    pub name: String,

    #[arg(long, env = "DESCRIPTION")]
    pub description: Option<String>,

    #[arg(long, env = "CREATED_BY")]
    pub created_by: Option<Uuid>,

    #[arg(long, env = "ANNOTATIONS")]
    pub annotations: Option<Value>,
}
