use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Thread {
    #[serde(with = "uuid::serde::compact")]
    pub id: Uuid,

    #[serde(with = "uuid::serde::compact")]
    pub creator_id: Uuid,

    pub created_at: i64,

    pub title: Option<String>,

    pub deleted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Function {
    pub arguments: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,

    pub function: Function,

    #[serde(rename = "type")]
    pub type_: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseMeta {
    pub role: String,

    pub finish_reason: String,

    pub refusal: Option<String>,

    pub tool_calls: Vec<ToolCall>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    #[serde(with = "uuid::serde::compact")]
    pub id: Uuid,

    #[serde(with = "uuid::serde::compact")]
    pub thread_id: Uuid,

    #[serde(with = "uuid::serde::compact")]
    pub sender_id: Uuid,

    pub sender_display_name: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender_avatar_url: Option<String>,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<Uuid>,

    pub content: String,

    pub timestamp: i64,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_meta: Option<ResponseMeta>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "id")]
pub enum MemberReference {
    #[serde(rename = "user")]
    User(Uuid),

    #[serde(rename = "group")]
    Group(Uuid),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MemberReferenceItem {
    pub reference: MemberReference,
    pub joined_at: i64,
}
