use thiserror::Error;

/// Errors returned while validating or hashing RouteLoom domain models.
#[derive(Debug, Error)]
pub enum ModelError {
    #[error("invalid identifier `{value}`: {reason}")]
    InvalidId { value: String, reason: &'static str },

    #[error("invalid rev_hash `{0}`: expected 8 lowercase hexadecimal characters")]
    InvalidRevHash(String),

    #[error("invalid relative path `{value}`: {reason}")]
    InvalidRelativePath { value: String, reason: &'static str },

    #[error("off_app surface `{0}` must define a channel")]
    MissingOffAppChannel(String),

    #[error("invalid persona: {0}")]
    InvalidPersona(String),

    #[error("invalid scenario: {0}")]
    InvalidScenario(String),

    #[error("invalid business rule: {0}")]
    InvalidRule(String),

    #[error("invalid domain object: {0}")]
    InvalidObject(String),

    #[error("non-finite coordinate for canvas node `{0}`")]
    NonFiniteCoordinate(String),

    #[error("invalid canvas note: {0}")]
    InvalidCanvasNote(String),

    #[error("serialization failed: {0}")]
    Serialization(String),
}
