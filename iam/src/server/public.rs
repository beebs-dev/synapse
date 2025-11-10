use std::time::Duration;

use anyhow::{Context, Result};
use axum::{Router, middleware, routing::post};
use http::{
    Method,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use owo_colors::OwoColorize;
use synapse_common::{access_log, cors};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::{app::App, server::internal};

pub async fn run_server(cancel: CancellationToken, port: u16, app_state: App) -> Result<()> {
    let app = Router::new()
        .route("/user/login", post(internal::login))
        .route("/user/refresh", post(internal::refresh))
        .route("/user/signout", post(internal::sign_out))
        .with_state(app_state)
        .layer(middleware::from_fn(access_log::public))
        .layer(cors::dev());
    let addr = format!("0.0.0.0:{}", port);
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| {
            eprintln!(
                "{}",
                format!("❌ Failed to bind server to {}: {}", addr, e).red()
            );
            e
        })
        .context("Failed to bind server")?;
    println!(
        "{}{}",
        "🚀 Starting public iam server • port=".green(),
        format!("{}", port).green().dimmed()
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            cancel.cancelled().await;
        })
        .await
        .context("Failed to start server")?;
    println!("{}", format!("🛑 Public server stopped gracefully.").red());
    Ok(())
}
