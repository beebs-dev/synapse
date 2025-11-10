use clap::{Parser, Subcommand};
use uuid::Uuid;

#[derive(Parser, Debug, Clone)]
#[command(author, version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    Upload(UploadArgs),
    Download(DownloadArgs),
    Server(ServerArgs),
}

#[derive(Parser, Debug, Clone)]
pub struct ClientArgs {
    /// Service endpoint (public or internal)
    #[arg(long, short = 'e', env = "SYNAPSE_ENDPOINT")]
    pub endpoint: Option<String>,

    #[clap(flatten)]
    pub auth: synapse_iam::args::Auth,
}

#[derive(Parser, Debug, Clone)]
pub struct UploadArgs {
    #[clap(flatten)]
    pub client: ClientArgs,

    /// Group ID for the operation
    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    /// Path to the file on local filesystem
    #[arg(long, short = 'i', env = "INPUT_PATH", required = true)]
    pub input_path: String,

    /// Destination path on cloud filesystem
    #[arg(long, short = 'o', env = "OUTPUT_PATH", required = true)]
    pub output_path: String,

    /// Annotations to attach to the uploaded file as "key1=value1,key2=value2"
    #[arg(long, env = "ANNOTATIONS", use_value_delimiter = true)]
    pub annotations: Vec<String>,

    /// Annotations to attach to the uploaded file as JSON string
    #[arg(long, env = "ANNOTATIONS_JSON")]
    pub annotations_json: Option<String>,

    #[arg(long, env = "CLEAR_CACHE", default_value_t = false)]
    pub clear_cache: bool,

    #[arg(long, env = "FORCE_UPLOAD", default_value_t = false)]
    pub force_upload: bool,

    #[arg(long, env = "FORCE_DISPATCH", default_value_t = false)]
    pub force_dispatch: bool,
}

#[derive(Parser, Debug, Clone)]
pub struct DownloadArgs {
    #[clap(flatten)]
    pub client: ClientArgs,

    /// Group ID for the operation
    #[arg(long, short = 'w', env = "WORKSPACE_ID")]
    pub workspace_id: Option<Uuid>,

    /// Path to the file on cloud filesystem
    pub input_path: String,

    /// Local output path. Defaults to ${PWD}/<filename>
    pub output_path: Option<String>,
}

#[derive(Parser, Debug, Clone)]
pub struct ChunkPersistenceArgs {
    /// S3 bucket name
    #[arg(long, env = "PERSISTENCE_BUCKET", required = false)]
    pub persistence_bucket: Option<String>,

    /// S3 region
    #[arg(long, env = "PERSISTENCE_REGION", required = false)]
    pub persistence_region: Option<String>,

    /// S3 endpoint
    #[arg(long, env = "PERSISTENCE_ENDPOINT", required = false)]
    pub persistence_endpoint: Option<String>,

    /// S3 access key ID
    #[arg(long, env = "PERSISTENCE_ACCESS_KEY_ID", required = false)]
    pub persistence_access_key_id: Option<String>,

    /// S3 secret access key
    #[arg(long, env = "PERSISTENCE_SECRET_ACCESS_KEY", required = false)]
    pub persistence_secret_access_key: Option<String>,
}

#[derive(Parser, Debug, Clone)]
pub struct ServerArgs {
    #[command(flatten)]
    pub persistence: ChunkPersistenceArgs,

    #[command(flatten)]
    pub redis: synapse_common::args::RedisArgs,

    #[command(flatten)]
    pub kc: synapse_common::args::KeycloakArgs,

    #[arg(long, env = "FS_ENDPOINT", required = true)]
    pub fs_endpoint: String,

    #[arg(long, env = "SCRIBE_ENDPOINT", required = true)]
    pub scribe_endpoint: String,

    #[arg(long, env = "INTERNAL_PORT", default_value_t = 80)]
    pub internal_port: u16,

    #[arg(long, env = "PUBLIC_PORT", default_value_t = 3000)]
    pub public_port: u16,

    #[arg(long, default_value_t = 10485760)] // 10MB
    pub chunk_size: usize,

    #[arg(long, env = "S3_ACCESS_KEY_ID", required = true)]
    pub s3_access_key_id: String,

    #[arg(long, env = "S3_SECRET_ACCESS_KEY", required = true)]
    pub s3_secret_access_key: String,

    #[arg(long, env = "NODE_ID", required = true)]
    pub node_id: String,

    #[arg(long, env = "IAM_ENDPOINT", required = true)]
    pub iam_endpoint: String,
}
