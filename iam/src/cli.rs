use anyhow::{Context, Result};
use owo_colors::OwoColorize;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;

use crate::args;
use synapse_iam_client::{Client, JwtLike};

pub const DEFAULT_ENDPOINT: &str = "https://api.chatomt.ai";

pub fn secret_path() -> Option<std::path::PathBuf> {
    std::env::home_dir().map(|p| p.join(".chatomt/secret"))
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BasicAuth {
    pub username: Option<String>,
    pub password: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Auth {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jwt: Option<JwtLike>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub jwt_obtained_at: Option<u64>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub basic_auth: Option<BasicAuth>,
}

async fn write_token_to_file(auth: &Auth) -> Result<()> {
    let secret_path = secret_path().ok_or_else(|| {
        anyhow::anyhow!("Could not determine home directory to store secret file")
    })?;
    let contents =
        serde_json::to_string_pretty(&auth).context("Failed to serialize Auth to JSON")?;
    if let Some(parent) = secret_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    tokio::fs::write(&secret_path, contents)
        .await
        .context("Failed to write secret file")?;
    Ok(())
}

pub async fn login(args: args::LoginArgs) -> Result<()> {
    let endpoint = args.endpoint.unwrap_or_else(|| {
        std::env::var("IAM_ENDPOINT").unwrap_or(synapse_common::DEFAULT_ENDPOINT.to_string())
    });
    let creds = Client::new(&endpoint)
        .login(&args.username, &args.password)
        .await?;
    if args.print {
        // Print the token and exit without saving
        println!("{}", serde_json::to_string_pretty(&creds)?);
        return Ok(());
    }
    let auth = Auth {
        jwt: Some(creds.jwt),
        jwt_obtained_at: Some(chrono::Utc::now().timestamp_millis() as u64),
        basic_auth: None,
    };
    write_token_to_file(&auth).await?;
    println!(
        "{}{}{}",
        "🎉 Successfully logged in as '".green(),
        args.username.green().dimmed(),
        "'".green(),
    );
    Ok(())
}

pub async fn new_client(args: args::Auth) -> Result<Client> {
    Ok(Client::new_with_jwt(
        args.iam_endpoint.as_deref().unwrap_or(DEFAULT_ENDPOINT),
        from_auth(&args).await?,
    ))
}

pub async fn from_auth(args: &args::Auth) -> Result<Option<JwtLike>> {
    if let Some(token) = &args.access_token {
        return Ok(Some(JwtLike {
            access_token: token.clone(),
            ..Default::default()
        }));
    }
    if let Some(basic) = &args.basic_auth {
        if let (Some(u), Some(p)) = (
            basic.basic_auth_username.as_deref(),
            basic.basic_auth_password.as_deref(),
        ) {
            return Ok(Some(
                Client::new(args.iam_endpoint.as_deref().unwrap_or(DEFAULT_ENDPOINT))
                    .login(u, p)
                    .await
                    .context("Failed to login to IAM")?
                    .jwt,
            ));
        }
    }
    try_load_token(args.iam_endpoint.as_deref()).await
}

use std::time::{Duration, SystemTime};

#[derive(Clone)]
pub struct TokenTimers {
    pub obtained_at: SystemTime,
    pub access_expires_at: SystemTime,
    pub refresh_expires_at: Option<SystemTime>,
}

/// Build timers from the token endpoint response fields.
/// If you also decode `exp` from the JWT, prefer that for `access_expires_at`.
pub fn timers_from_response(jwt: &JwtLike, obtained_at: SystemTime) -> TokenTimers {
    let access_ttl = Duration::from_secs(jwt.expires_in.unwrap_or(0));
    let refresh_ttl = jwt.refresh_expires_in.map(Duration::from_secs);

    TokenTimers {
        obtained_at,
        access_expires_at: obtained_at + access_ttl,
        refresh_expires_at: refresh_ttl.map(|d| obtained_at + d),
    }
}

/// Should we refresh the *access* token now?
/// `early` is your safety window (e.g., 30–60s) or a fraction of TTL.
pub fn should_refresh_access(now: SystemTime, timers: &TokenTimers, early: Duration) -> bool {
    now + early >= timers.access_expires_at
}

/// Is the *refresh* token no longer usable?
pub fn is_refresh_expired(now: SystemTime, timers: &TokenTimers, skew: Duration) -> bool {
    match timers.refresh_expires_at {
        Some(deadline) => now + skew >= deadline,
        None => true, // no info => play it safe
    }
}

pub async fn try_load_token(endpoint: Option<&str>) -> Result<Option<JwtLike>> {
    let secret_path = match secret_path() {
        Some(p) => p,
        None => return Ok(None),
    };
    let file = match tokio::fs::File::open(secret_path).await {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(anyhow::anyhow!(
                "Failed to open .chatomt/secret file: {}",
                e
            ));
        }
    };
    let mut reader = tokio::io::BufReader::new(file);
    let mut contents = String::new();
    reader
        .read_to_string(&mut contents)
        .await
        .context("Failed to read .chatomt/secret")?;
    let auth =
        serde_json::from_str::<Auth>(&contents).context("Failed to parse secret file as Auth")?;
    if let Some(token) = auth.jwt {
        if let (Some(obtained_at), Some(refresh_token)) =
            (auth.jwt_obtained_at, token.refresh_token.as_deref())
        {
            let timers = timers_from_response(
                &token,
                SystemTime::UNIX_EPOCH + Duration::from_millis(obtained_at),
            );
            let now = SystemTime::now();
            if should_refresh_access(now, &timers, Duration::from_secs(120)) {
                //println!("{}", "🔄 Refreshing access token...".blue());
                let creds = Client::new(endpoint.unwrap_or(DEFAULT_ENDPOINT))
                    .refresh(refresh_token)
                    .await
                    .context("Failed to refresh token")?;
                write_token_to_file(&Auth {
                    jwt: Some(creds.jwt.clone()),
                    jwt_obtained_at: Some(chrono::Utc::now().timestamp_millis() as u64),
                    basic_auth: None,
                })
                .await?;
                //println!("{}", "✅ Access token refreshed.".green());
                return Ok(Some(creds.jwt));
            }
        } else {
            println!(
                "{}",
                "⚠️ No refresh token available, please login again.".yellow()
            );
            return Ok(None);
        }
        //println!("{}", "✅ Loaded access token from file.".green());
        return Ok(Some(token));
    }
    if let Some(basic_auth) = auth.basic_auth {
        match (basic_auth.username, basic_auth.password) {
            (Some(u), Some(p)) => {
                return Ok(Some(
                    Client::new(endpoint.unwrap_or(DEFAULT_ENDPOINT))
                        .login(&u, &p)
                        .await
                        .context("Failed to login to IAM")?
                        .jwt,
                ));
            }
            _ => {}
        };
    }
    Ok(None)
}

pub mod user {
    use super::*;

    pub async fn create(args: args::CreateUserArgs) -> Result<()> {
        panic!("TODO");
    }

    pub async fn delete(args: args::DeleteUserArgs) -> Result<()> {
        panic!("TODO");
    }

    pub async fn list(args: args::ListUsersArgs) -> Result<()> {
        panic!("TODO");
    }

    pub async fn get(args: args::GetUserArgs) -> Result<()> {
        panic!("TODO");
    }

    pub async fn lookup(args: args::LookupUserArgs) -> Result<()> {
        panic!("TODO");
    }

    pub async fn entry(args: args::UserCommands) -> Result<()> {
        match args {
            args::UserCommands::Create(args) => create(args).await,
            args::UserCommands::Delete(args) => delete(args).await,
            args::UserCommands::List(args) => list(args).await,
            args::UserCommands::Get(args) => get(args).await,
            args::UserCommands::Lookup(args) => lookup(args).await,
        }
    }
}

pub async fn entry(args: args::IamCommands) -> Result<()> {
    match args {
        args::IamCommands::Login(args) => login(args).await,
        args::IamCommands::User(args) => user::entry(args).await,
    }
}
