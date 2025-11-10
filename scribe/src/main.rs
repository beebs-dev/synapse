use anyhow::{Context, Result};
use clap::Parser;
use common::AppState;
use owo_colors::OwoColorize;
use synapse_common::{metrics, shutdown::shutdown_signal};
use tokio_util::sync::CancellationToken;

mod args;
mod cli;
mod client;
mod common;
mod db;
mod internal;
mod public;

#[tokio::main]
async fn main() -> Result<()> {
    synapse_common::install_rustls_provider();
    let cli = args::Cli::parse();
    match cli.command {
        args::Commands::Server(args) => run_servers(args).await,
        args::Commands::Workspace(args) => cli::workspace::entry(args).await,
        args::Commands::Thread(args) => cli::thread::entry(args).await,
        args::Commands::Group(args) => cli::group::entry(args).await,
        args::Commands::Agent(args) => cli::agent::entry(args).await,
    }
}

async fn run_servers(args: args::ServerArgs) -> Result<()> {
    metrics::maybe_spawn_metrics_server(args.node_id.clone());
    let public_port = args.public_port;
    let internal_port = args.internal_port;
    let kc = args.keycloak.clone();
    let app_state = AppState::new(args).await;
    let app_state_clone = app_state.clone();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    tokio::spawn(async move {
        shutdown_signal().await;
        cancel_clone.cancel();
    });
    let cancel_clone = cancel.clone();
    let mut pub_join = Box::pin(tokio::spawn(async move {
        public::server::run_server(public_port, app_state, kc, cancel_clone).await
    }));
    let cancel_clone = cancel.clone();
    let mut internal_join = Box::pin(tokio::spawn(async move {
        internal::server::run_server(internal_port, app_state_clone, cancel_clone).await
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
    println!("{}", "🛑 All servers shut down gracefully.".red());
    Ok(())
}
