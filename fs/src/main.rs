use anyhow::{Context, Result, anyhow};
use base64::Engine;
use clap::Parser;
use owo_colors::OwoColorize;
use rslock::LockManager;
use tokio_util::sync::CancellationToken;
use synapse_common::metrics;

mod app;
mod args;
mod cli;
mod client;
mod db;
mod server;

#[tokio::main]
async fn main() -> Result<()> {
    synapse_common::install_rustls_provider();
    match args::Cli::parse().command {
        args::Commands::Server(args) => run_servers(args).await,
        args::Commands::Fs(args) => cli::entry(args).await,
    }
}

async fn run_servers(args: args::ServerArgs) -> Result<()> {
    metrics::maybe_spawn_metrics_server(args.node_id.clone());
    let database =
        db::Database::init(synapse_common::postgres::create_pool(args.db.postgres).await)
            .await
            .context("Failed to initialize database")?;
    let redis = synapse_common::redis::init_redis(&args.redis).await;
    let node_id = args.node_id.clone();
    let node_id_clone = node_id.clone();
    let clients: Vec<redis::Client> = vec![args.redis.url()]
        .into_iter()
        .map(|u| redis::Client::open(u).unwrap())
        .collect();
    let lock_manager = LockManager::from_clients(clients);
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let scribe = synapse_scribe::client::Client::new(&args.scribe_endpoint);
    let iam = synapse_iam_client::Client::new(&args.iam_endpoint);
    let app_state = app::AppState::new(database, lock_manager, redis, scribe, iam);
    let app_state_clone = app_state.clone();
    let mut internal_join = Box::pin(tokio::spawn(async move {
        server::internal::run_server(
            args.internal_port,
            node_id_clone,
            app_state_clone,
            cancel_clone,
        )
        .await
    }));
    let cancel_clone = cancel.clone();
    let kc = args.kc.clone();
    let mut public_join = Box::pin(tokio::spawn(async move {
        server::public::run_server(args.public_port, node_id, app_state, cancel_clone, kc).await
    }));
    let mut joins = vec![];
    let mut errs = vec![];
    tokio::select! {
        _ = synapse_common::shutdown::shutdown_signal() => {
            println!("{}", "🛑 Shutdown signal received, terminating servers...".red());
            cancel.cancel();
            joins.push(internal_join);
            joins.push(public_join);
        }
        res = &mut internal_join => {
            cancel.cancel();
            match res.context("Internal server task failed") {
                Ok(Err(e)) => errs.push(e.context("Internal server failed")),
                Err(e) => errs.push(e.context("Failed to join internal server task")),
                _ => {}
            }
            joins.push(public_join);
        }
        res = &mut public_join => {
            cancel.cancel();
            match res.context("Public server task failed") {
                Ok(Err(e)) => errs.push(e.context("Public server failed")),
                Err(e) => errs.push(e.context("Failed to join public server task")),
                _ => {}
            }
            joins.push(internal_join);
        }
    }
    for join in joins {
        match join.await.context("Server task join failed") {
            Ok(Err(e)) => errs.push(e),
            Err(e) => errs.push(e),
            _ => {}
        }
    }
    if !errs.is_empty() {
        for err in errs {
            eprintln!(
                "{} {}",
                "❌ Error:".red(),
                format!("{:?}", err).red().dimmed()
            );
        }
        return Err(anyhow!("One or more servers failed"));
    }
    println!("{}", "🛑 All servers shut down gracefully.".red());
    Ok(())
}
