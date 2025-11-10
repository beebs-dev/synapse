use ed25519_dalek::SigningKey;
use rslock::LockManager;
use std::ops::Deref;

use crate::db::Database;

pub struct AppStateInner {
    pub db: Database,
    pub scribe: synapse_scribe::client::Client,
    pub iam: synapse_iam_client::Client,
    pub lock_manager: LockManager,
    pub redis: deadpool_redis::Pool,
}

#[derive(Clone)]
pub struct AppState {
    inner: std::sync::Arc<AppStateInner>,
}

impl Deref for AppState {
    type Target = AppStateInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl AppState {
    pub fn new(
        db: Database,
        lock_manager: LockManager,
        redis: deadpool_redis::Pool,
        scribe: synapse_scribe::client::Client,
        iam: synapse_iam_client::Client,
    ) -> Self {
        Self {
            inner: std::sync::Arc::new(AppStateInner {
                db,
                lock_manager,
                redis,
                scribe,
                iam,
            }),
        }
    }
}
