use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::ModelError;
use crate::hash::{compute_rev_hash, RevHash};
use crate::ids::{EntityId, ObjectId, PersonaId};

/// Attribute declared on a [`DomainObject`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema, TS)]
pub struct ObjectField {
    pub name: String,
    pub field_type: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub notes: String,
}

/// Row-Level Security CRUD permissions granted to a Persona on a [`DomainObject`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
#[allow(clippy::struct_excessive_bools)]
pub struct RlsPermissions {
    #[serde(default)]
    pub read: bool,
    #[serde(default)]
    pub create: bool,
    #[serde(default)]
    pub update: bool,
    #[serde(default)]
    pub delete: bool,
}

impl RlsPermissions {
    /// Returns `true` if any CRUD operation is allowed.
    #[must_use]
    pub const fn has_any(self) -> bool {
        self.read || self.create || self.update || self.delete
    }

    /// Returns `true` if destructive or mutating rights (`update` or `delete`) are granted.
    #[must_use]
    pub const fn can_mutate_existing(self) -> bool {
        self.update || self.delete
    }
}

/// Summary of a raw SQL RLS policy discovered by static migration replay.
///
/// Scalar/primitive-array fields precede struct/table fields for TOML safety.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct SqlPolicySummary {
    pub name: String,
    #[serde(default)]
    pub sql_roles: Vec<String>,
    #[serde(default)]
    pub app_roles: Vec<String>,
    pub commands: RlsPermissions,
}

/// Canonical data entity owned by the product along with its RLS matrix and endpoints.
///
/// Scalar fields and primitive arrays (`endpoints`) precede array-of-tables (`fields`,
/// `raw_policies`) and map tables (`rls_matrix`, `validated_refs`) so TOML serialization
/// never triggers `ValueAfterTable`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct DomainObject {
    pub id: ObjectId,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub table_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rls_enabled: Option<bool>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub rev_hash: RevHash,
    #[serde(default)]
    pub endpoints: Vec<String>,
    #[serde(default)]
    pub fields: Vec<ObjectField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub raw_policies: Vec<SqlPolicySummary>,
    #[serde(default)]
    pub rls_matrix: BTreeMap<PersonaId, RlsPermissions>,
    #[serde(default)]
    pub validated_refs: BTreeMap<EntityId, RevHash>,
}

#[derive(Serialize)]
struct DomainObjectSemanticView<'a> {
    name: &'a str,
    description: &'a str,
    fields: &'a [ObjectField],
    endpoints: Vec<&'a str>,
    rls_matrix: &'a BTreeMap<PersonaId, RlsPermissions>,
}

impl DomainObject {
    /// Computes the semantic `rev_hash` over authoritative object fields only.
    ///
    /// `endpoints` are sorted for order-independent hashing. `id`, `validated_refs`, and
    /// timestamps are excluded.
    pub fn compute_semantic_hash(&self) -> Result<RevHash, ModelError> {
        let mut sorted_endpoints: Vec<&str> = self.endpoints.iter().map(String::as_str).collect();
        sorted_endpoints.sort_unstable();
        sorted_endpoints.dedup();
        let view = DomainObjectSemanticView {
            name: &self.name,
            description: &self.description,
            fields: &self.fields,
            endpoints: sorted_endpoints,
            rls_matrix: &self.rls_matrix,
        };
        compute_rev_hash(&view)
    }

    /// Recomputes and stores `self.rev_hash` in place.
    pub fn refresh_rev_hash(&mut self) -> Result<&RevHash, ModelError> {
        self.rev_hash = self.compute_semantic_hash()?;
        Ok(&self.rev_hash)
    }

    /// Normalizes text fields and canonically sorts/deduplicates `endpoints`.
    pub fn normalize(&mut self) {
        self.name = self.name.trim().to_owned();
        self.description = self.description.trim().to_owned();
        for field in &mut self.fields {
            field.name = field.name.trim().to_owned();
            field.field_type = field.field_type.trim().to_owned();
            field.notes = field.notes.trim().to_owned();
        }
        self.endpoints = self
            .endpoints
            .iter()
            .map(|e| e.trim().to_owned())
            .filter(|e| !e.is_empty())
            .collect();
        self.endpoints.sort();
        self.endpoints.dedup();
    }

    /// Validates required domain object invariants.
    pub fn validate(&self) -> Result<(), ModelError> {
        if self.name.trim().is_empty() {
            return Err(ModelError::InvalidObject(format!(
                "domain object `{}` name cannot be empty",
                self.id
            )));
        }
        Ok(())
    }
}
