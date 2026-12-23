use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::ids::EntityId;

/// External issue tracker or export provider supported by RouteLoom.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum TrackerProvider {
    Linear,
    #[default]
    Markdown,
}

/// Synchronization status of a tracked ticket linked to a RouteLoom entity.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[serde(rename_all = "snake_case")]
pub enum TrackerTicketStatus {
    #[default]
    Todo,
    InProgress,
    Done,
    Canceled,
}

/// Traceability link connecting a RouteLoom entity to an external backlog ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TrackerLink {
    pub id: String,
    pub entity_id: EntityId,
    pub provider: TrackerProvider,
    pub ticket_key: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
    #[serde(default)]
    pub layer: String,
    #[serde(default)]
    pub status: TrackerTicketStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Canonical container persisted in `.routeloom/tracker/links.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct TrackerLinksFile {
    #[serde(default)]
    pub links: Vec<TrackerLink>,
}
