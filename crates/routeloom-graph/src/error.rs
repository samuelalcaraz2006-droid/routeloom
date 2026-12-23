use routeloom_model::{DecisionId, EntityId};
use thiserror::Error;

/// Errors returned by graph queries and context pack assembly.
#[derive(Debug, Error)]
pub enum GraphError {
    #[error("entity `{0}` not found in graph")]
    EntityNotFound(EntityId),

    #[error("decision `{0}` not found in graph")]
    DecisionNotFound(DecisionId),

    #[error("failed to serialize context payload: {0}")]
    Serialization(String),
}
