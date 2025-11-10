use anyhow::Result;
use axum::extract::Path;
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use bytes::Bytes;
use owo_colors::OwoColorize;
use synapse_common::rbac::UserId;
use synapse_common::response;
use synapse_common::streams::subjects;
use synapse_common::types::{MemberReference, Message, Thread};
use uuid::Uuid;

use crate::common::AppState;
use crate::db::Database;

pub async fn send_message(
    State(state): State<AppState>,
    UserId(user_id): UserId,
    Path(thread_id): Path<Uuid>,
    Json(message): Json<Message>,
) -> impl IntoResponse {
    if message.thread_id != thread_id {
        return response::bad_request(anyhow::anyhow!(
            "thread_id in path does not match thread_id in message"
        ));
    }

    // Ensure the thread exists, creating it if necessary.
    match state.db.thread_exists(&thread_id).await {
        Ok(true) => match state.db.is_thread_visible_to(&thread_id, &user_id).await {
            Ok(true) => { /* proceed */ }
            Ok(false) => {
                return response::forbidden(anyhow::anyhow!(
                    "User does not have access to the thread"
                ));
            }
            Err(e) => {
                return response::error(e.context("Failed to check thread visibility"));
            }
        },
        Ok(false) => match create_thread(&state.db, user_id, thread_id).await {
            Ok(_) => {
                eprintln!("{}", format!("✅ Created thread {}", thread_id).green());
            }
            Err(e) => return response::error(e.context("Failed to create thread")),
        },
        Err(e) => {
            return response::error(e.context("Failed to check thread existence"));
        }
    };

    // Insert the message into the database.
    if let Err(e) = state.db.create_message(&message).await {
        return response::error(e.context("Failed to create message"));
    }

    // Publish the message to NATS.
    publish_message(message, state).await;

    StatusCode::OK.into_response()
}

async fn create_thread<T: Database>(db: &T, user_id: Uuid, thread_id: Uuid) -> Result<Thread> {
    let timestamp = chrono::Utc::now().timestamp_millis();
    let thread = Thread {
        id: thread_id,
        creator_id: user_id,
        created_at: timestamp,
        title: None,
        deleted_at: None,
    };
    db.create_thread(&thread, &[MemberReference::User(user_id)])
        .await?;
    Ok(thread)
}

async fn publish_message_inner(state: AppState, subject: String, payload: Bytes) {
    if let Err(e) = state.nats.publish(subject, payload).await {
        eprintln!(
            "{}",
            format!("❌ Failed to publish message to NATS: {e:?}").red()
        );
    }
}

async fn publish_message(message: Message, state: AppState) {
    let thread_id = message.thread_id;
    let message: Bytes = serde_json::to_string(&message).unwrap().into();
    tokio::spawn(publish_message_inner(
        state,
        subjects::chat::thread::agent::reply_request(&thread_id),
        message,
    ));
}
