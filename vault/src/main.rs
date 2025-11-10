use anyhow::{Context, Result};
use aws_config::Region;
use aws_sdk_s3::{
    Client as S3Client,
    config::{Builder, Credentials},
};
use clap::Parser;
use owo_colors::OwoColorize;
use synapse_common::{redis::init_redis, shutdown::shutdown_signal};
use tokio_util::sync::CancellationToken;
use synapse_common::metrics;
use crate::{app::App, args::Commands, persistence::Persistence};

pub mod app;
pub mod args;
pub mod cli;
pub mod persistence;
pub mod server;

#[tokio::main]
async fn main() -> Result<()> {
    synapse_common::install_rustls_provider();
    let cli = args::Cli::parse();
    match cli.command {
        Commands::Server(args) => run_servers(args).await,
        Commands::Upload(args) => cli::upload(args).await,
        Commands::Download(args) => cli::download(args).await,
    }
}

async fn run_servers(args: args::ServerArgs) -> Result<()> {
    metrics::maybe_spawn_metrics_server(args.node_id.clone());
    let fs = synapse_fs::client::Client::new(&args.fs_endpoint);
    let iam = synapse_iam_client::Client::new(&args.iam_endpoint);
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        cancel_clone.cancel();
    });
    let cancel_clone = cancel.clone();
    let cli_clone = args.clone();
    let redis = init_redis(&args.redis).await;
    let s3_creds = Credentials::new(
        args.s3_access_key_id.clone(),
        args.s3_secret_access_key.clone(),
        None,
        None,
        "cli",
    );
    let scribe = synapse_scribe::client::Client::new(&args.scribe_endpoint);
    let persistence = if let Some(bucket) = &args.persistence.persistence_bucket {
        let region = args
            .persistence
            .persistence_region
            .as_deref()
            .ok_or_else(|| {
                anyhow::anyhow!("Persistence region must be specified when bucket is set")
            })?;
        let endpoint = args
            .persistence
            .persistence_endpoint
            .as_deref()
            .ok_or_else(|| {
                anyhow::anyhow!("Persistence endpoint must be specified when bucket is set")
            })?;
        let access_key_id = args
            .persistence
            .persistence_access_key_id
            .as_deref()
            .ok_or_else(|| {
                anyhow::anyhow!("Persistence access key ID must be specified when bucket is set")
            })?;
        let secret_access_key = args
            .persistence
            .persistence_secret_access_key
            .as_deref()
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "Persistence secret access key must be specified when bucket is set"
                )
            })?;
        let s3_creds = Credentials::new(access_key_id, secret_access_key, None, None, "cli");
        let client = S3Client::from_conf(
            Builder::new()
                .credentials_provider(s3_creds.clone())
                .region(Region::new(region.to_string()))
                .endpoint_url(endpoint.to_string())
                .force_path_style(true)
                .behavior_version_latest()
                .build(),
        );
        Some(Persistence::new(bucket.to_string(), client))
    } else {
        None
    };
    let app_state = App::new(
        redis,
        fs,
        scribe,
        iam,
        s3_creds,
        persistence,
        args.chunk_size,
        cancel.clone(),
    );
    let app_state_clone = app_state.clone();
    eprintln!(
        "{} {} {}",
        "⚙️ Using chunk size of".green(),
        format!("{:.2}", (args.chunk_size as f64) / (1024.0 * 1024.0))
            .green()
            .dimmed(),
        "MiB for uploads/downloads".green(),
    );
    let mut internal_join = Box::pin(tokio::spawn(async move {
        server::internal::run_server(cancel_clone, cli_clone, app_state_clone).await
    }));
    let cancel_clone = cancel.clone();
    let args_clone = args.clone();
    let app_state_clone = app_state.clone();
    let mut pub_join = Box::pin(tokio::spawn(async move {
        server::public::run_server(cancel_clone, args_clone, app_state_clone).await
    }));
    tokio::select! {
        res = &mut internal_join => {
            cancel.cancel();
            pub_join
                .await
                .context("Failed to join public server task")?
                .context("Public server task failed")?;
            res.context("Internal server task failed")?.context("Failed to join internal server task")?;
        }
        res = &mut pub_join => {
            cancel.cancel();
            internal_join
                .await
                .context("Failed to join internal server task")?
                .context("Internal server task failed")?;
            res.context("Public server task failed")?.context("Failed to join public server task")?;
        }
    }
    app_state.tracker.close();
    app_state.tracker.wait().await;
    println!("{}", "🛑 All servers shut down gracefully.".red());
    Ok(())
}
