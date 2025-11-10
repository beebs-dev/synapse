use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// A stream for events/messages sent to specific threads. Messages published to
/// this stream are routed to USER_DL by the router microservice.
pub const CHAT_MESSAGES: &str = "CHAT_MESSAGES";

/// A downlink stream for user-specific messages (DMs, group messages, etc.)
/// The sock microservice reads from this stream to deliver messages to connected users.
pub const USER_DL: &str = "USER_DL";

/// A stream that queues a reply from an agent and republishes to the CHAT_MESSAGES stream.
pub const AGENT_REPLY_REQUESTS: &str = "AGENT_REPLY_REQUESTS";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DedupeEnvelope {
    pub message_id: Uuid,
    pub payload: Value,
}

pub mod subjects {
    use std::fmt::Display;

    pub fn fs_events<T>(file_hash: T) -> String
    where
        T: Display,
    {
        format!("fs.events.{}", file_hash)
    }

    pub mod user {
        use std::fmt::Display;

        pub fn dl<T>(user_id: T) -> String
        where
            T: Display,
        {
            format!("user.{}.dl", user_id)
        }

        pub fn ack<T>(user_id: T, message_id: T) -> String
        where
            T: Display,
        {
            format!("user.{}.ack.{}", user_id, message_id)
        }
    }

    pub mod router {
        pub mod thread {
            use std::fmt::Display;

            pub fn members_invalidated<T>(thread_id: T) -> String
            where
                T: Display,
            {
                format!("router.thread.{}.members_invalidated", thread_id)
            }
        }
    }

    pub mod chat {
        pub mod thread {
            use std::fmt::Display;

            pub fn msg<T>(thread_id: T) -> String
            where
                T: Display,
            {
                format!("chat.thread.{}.msg", thread_id)
            }

            pub fn events<T>(thread_id: T) -> String
            where
                T: Display,
            {
                format!("chat.thread.{}.events", thread_id)
            }

            pub mod agent {
                use std::fmt::Display;

                pub fn reply_request<T>(thread_id: T) -> String
                where
                    T: Display,
                {
                    format!("chat.thread.{}.agent.reply_request", thread_id)
                }

                pub fn events<T>(thread_id: T) -> String
                where
                    T: Display,
                {
                    format!("chat.thread.{}.agent.events", thread_id)
                }
            }
        }
    }
}
