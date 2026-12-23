use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use ulid::Ulid;

use crate::error::ModelError;

const ENTITY_PREFIXES: &[&str] = &["dec", "surf", "prop", "pers", "scen", "rm", "obj", "ast"];

fn is_valid_lowercase_crockford_ulid(s: &str) -> bool {
    if s.len() != 26 {
        return false;
    }
    if !s.bytes().all(|b| {
        b.is_ascii_digit()
            || matches!(b, b'a'..=b'h' | b'j'..=b'k' | b'm'..=b'n' | b'p'..=b't' | b'v'..=b'z')
    }) {
        return false;
    }
    Ulid::from_string(&s.to_ascii_uppercase()).is_ok()
}

fn validate_prefixed_ulid(value: &str, expected_prefixes: &[&str]) -> Result<(), ModelError> {
    let Some((prefix, raw_ulid)) = value.split_once('_') else {
        return Err(ModelError::InvalidId {
            value: value.to_owned(),
            reason: "expected `<prefix>_<ulid>` format",
        });
    };

    if !expected_prefixes.contains(&prefix) {
        return Err(ModelError::InvalidId {
            value: value.to_owned(),
            reason: "unexpected identifier prefix",
        });
    }

    if !is_valid_lowercase_crockford_ulid(raw_ulid) {
        return Err(ModelError::InvalidId {
            value: value.to_owned(),
            reason: "expected 26 lowercase Crockford Base32 ULID characters",
        });
    }

    Ok(())
}

fn generate_prefixed_ulid(prefix: &str) -> String {
    format!("{prefix}_{}", Ulid::new().to_string().to_ascii_lowercase())
}

macro_rules! define_prefixed_id {
    ($name:ident, $prefix:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
            JsonSchema,
            TS,
        )]
        #[serde(try_from = "String", into = "String")]
        #[ts(type = "string")]
        pub struct $name(#[schemars(with = "String")] String);

        impl $name {
            /// Prefix used by this identifier type.
            pub const PREFIX: &'static str = $prefix;

            /// Generates a new unique identifier using a fresh ULID.
            #[must_use]
            pub fn generate() -> Self {
                Self(generate_prefixed_ulid(Self::PREFIX))
            }

            /// Returns the identifier as a string slice.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = ModelError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                validate_prefixed_ulid(&value, &[Self::PREFIX])?;
                Ok(Self(value))
            }
        }

        impl FromStr for $name {
            type Err = ModelError;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::try_from(s.to_owned())
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

define_prefixed_id!(
    ProjectId,
    "proj",
    "Immutable identifier for a RouteLoom project (`proj_<ulid>`)."
);
define_prefixed_id!(
    DecisionId,
    "dec",
    "Immutable identifier for a Decision (`dec_<ulid>`)."
);
define_prefixed_id!(
    SurfaceId,
    "surf",
    "Immutable identifier for a Surface (`surf_<ulid>`)."
);
define_prefixed_id!(
    ProposalId,
    "prop",
    "Immutable identifier for an AI Proposal (`prop_<ulid>`)."
);
define_prefixed_id!(
    PersonaId,
    "pers",
    "Immutable identifier for a Persona (`pers_<ulid>`)."
);
define_prefixed_id!(
    ScenarioId,
    "scen",
    "Immutable identifier for a Scenario (`scen_<ulid>`)."
);
define_prefixed_id!(
    RuleId,
    "rm",
    "Immutable identifier for a `BusinessRule` (`rm_<ulid>`)."
);
define_prefixed_id!(
    ObjectId,
    "obj",
    "Immutable identifier for a `DomainObject` (`obj_<ulid>`)."
);

/// Generic immutable identifier accepting any RouteLoom entity prefix.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(try_from = "String", into = "String")]
#[ts(type = "string")]
pub struct EntityId(#[schemars(with = "String")] String);

impl EntityId {
    /// Returns the entity identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the prefix before the first underscore (`dec`, `surf`, `prop`, etc.).
    #[must_use]
    pub fn prefix(&self) -> &str {
        self.0
            .split_once('_')
            .map_or(self.0.as_str(), |(prefix, _)| prefix)
    }
}

impl TryFrom<String> for EntityId {
    type Error = ModelError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_prefixed_ulid(&value, ENTITY_PREFIXES)?;
        Ok(Self(value))
    }
}

impl FromStr for EntityId {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_owned())
    }
}

impl From<EntityId> for String {
    fn from(value: EntityId) -> Self {
        value.0
    }
}

impl From<DecisionId> for EntityId {
    fn from(value: DecisionId) -> Self {
        Self(value.0)
    }
}

impl From<SurfaceId> for EntityId {
    fn from(value: SurfaceId) -> Self {
        Self(value.0)
    }
}

impl From<ProposalId> for EntityId {
    fn from(value: ProposalId) -> Self {
        Self(value.0)
    }
}

impl From<PersonaId> for EntityId {
    fn from(value: PersonaId) -> Self {
        Self(value.0)
    }
}

impl From<ScenarioId> for EntityId {
    fn from(value: ScenarioId) -> Self {
        Self(value.0)
    }
}

impl From<RuleId> for EntityId {
    fn from(value: RuleId) -> Self {
        Self(value.0)
    }
}

impl From<ObjectId> for EntityId {
    fn from(value: ObjectId) -> Self {
        Self(value.0)
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Strictly validated repository-relative path (never absolute, never escaping via `..`).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema, TS,
)]
#[serde(try_from = "String", into = "String")]
#[ts(type = "string")]
pub struct RelativePath(#[schemars(with = "String")] String);

impl RelativePath {
    /// Returns the normalized forward-slash relative path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn validate_raw(value: &str) -> Result<(), ModelError> {
        if value.is_empty() {
            return Err(ModelError::InvalidRelativePath {
                value: value.to_owned(),
                reason: "path cannot be empty",
            });
        }
        if value.contains('\0') {
            return Err(ModelError::InvalidRelativePath {
                value: value.to_owned(),
                reason: "path cannot contain NUL bytes",
            });
        }
        if value.starts_with('/') || value.starts_with('\\') {
            return Err(ModelError::InvalidRelativePath {
                value: value.to_owned(),
                reason: "path must be relative, not absolute",
            });
        }
        let bytes = value.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return Err(ModelError::InvalidRelativePath {
                value: value.to_owned(),
                reason: "path cannot contain a Windows drive prefix",
            });
        }
        if value.split(['/', '\\']).any(|segment| segment == "..") {
            return Err(ModelError::InvalidRelativePath {
                value: value.to_owned(),
                reason: "path cannot traverse parent directories (`..`)",
            });
        }
        Ok(())
    }
}

impl TryFrom<String> for RelativePath {
    type Error = ModelError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::validate_raw(&value)?;
        Ok(Self(value.replace('\\', "/")))
    }
}

impl FromStr for RelativePath {
    type Err = ModelError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_from(s.to_owned())
    }
}

impl From<RelativePath> for String {
    fn from(value: RelativePath) -> Self {
        value.0
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
