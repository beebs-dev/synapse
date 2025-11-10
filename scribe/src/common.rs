use std::ops::Deref;
use std::sync::Arc;

use crate::db::{Database, postgres::PostgresDatabase};
use async_nats::ConnectOptions;
use tokio::join;

pub struct AppStateInner<T: Database + Clone + Sync + Send = PostgresDatabase> {
    pub db: T,
    pub nats: async_nats::Client,
    pub iam: synapse_iam_client::Client,
}

#[derive(Clone)]
pub struct AppState<T: Database + Clone + Sync + Send = PostgresDatabase> {
    inner: Arc<AppStateInner<T>>,
}

impl Deref for AppState {
    type Target = AppStateInner;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T: Database + Clone + Sync + Send> AppState<T> {
    pub async fn new(args: crate::args::ServerArgs) -> Self {
        let iam = synapse_iam_client::Client::new(&args.iam_endpoint);
        let (db, nats) = join!(
            async {
                T::init(&args.db)
                    .await
                    .expect("Failed to initialize database")
            },
            async {
                async_nats::connect_with_options(
                    &args.nats.nats_url,
                    ConnectOptions::new().user_and_password("app".into(), "devpass".into()),
                )
                .await
                .expect("Failed to connect to NATS")
            }
        );
        nats.publish("omtmsg.startup", b"omtmsg service started".to_vec().into())
            .await
            .expect("Failed to publish startup message");
        Self {
            inner: Arc::new(AppStateInner { db, nats, iam }),
        }
    }
}
