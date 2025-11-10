use bytes::Bytes;
use owo_colors::OwoColorize;
use uuid::Uuid;

use crate::common::AppState;

pub fn invalidate_thread_members(state: AppState, thread_id: Uuid) {
    eprintln!(
        "{}",
        format!(
            "🔄 Invalidating thread members cache for thread {}",
            thread_id
        )
        .yellow()
    );
    tokio::spawn(async move {
        if let Err(e) = state
            .nats
            .publish(
                synapse_common::streams::subjects::router::thread::members_invalidated(thread_id),
                Bytes::new(),
            )
            .await
        {
            eprintln!(
                "{}",
                format!("❌ Error publishing thread members invalidation: {e:?}").red()
            );
        }
    });
}
