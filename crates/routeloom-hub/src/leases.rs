//! Ephemeral in-memory semantic lease registry, merge-order planner,
//! and `blake3` hash-chained provenance log.
//!
//! No source code is ever stored: only short-lived coordination metadata
//! (`agent_id`, `repo_id`, scope identifiers, optional `pr_number`, and
//! optional `contract_hash`).

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ulid::Ulid;

/// Maximum number of provenance events retained in memory.
pub const MAX_PROVENANCE_EVENTS: usize = 1000;

/// Maximum number of recent `409 Conflict` collision records retained for inspection.
pub const MAX_RECENT_COLLISIONS: usize = 200;

/// Maximum TTL accepted for a semantic lease (`7 days`).
pub const MAX_TTL_SECONDS: u64 = 7 * 24 * 3600;

/// Maximum number of scopes allowed in a single lease request.
pub const MAX_SCOPES_PER_LEASE: usize = 128;

/// Maximum byte length of a single scope identifier.
pub const MAX_SCOPE_LEN: usize = 512;

/// Maximum byte length of short metadata fields (`agent_id`, `repo_id`, `contract_hash`).
pub const MAX_METADATA_LEN: usize = 128;

/// Genesis hash used as `prev_hash` for the first provenance event.
pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Injectable clock returning the current UTC timestamp (used for deterministic tests).
pub type ClockFn = Arc<dyn Fn() -> DateTime<Utc> + Send + Sync>;

/// Errors returned when validating or acquiring a semantic lease.
#[derive(Debug, Error)]
pub enum LeaseError {
    #[error("invalid lease request: {0}")]
    InvalidRequest(String),

    #[error("scope collision with {count} active lease(s)", count = conflicts.len())]
    Conflict {
        conflicts: Vec<LeaseConflict>,
        provenance_hash: String,
        event_seq: u64,
    },

    #[error("lease not found or already expired: {0}")]
    NotFound(String),

    #[error("hub internal lock error")]
    LockPoisoned,
}

/// Request payload for `POST /hub/leases`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateLeaseRequest {
    pub agent_id: String,
    pub repo_id: String,
    pub scopes: Vec<String>,
    pub ttl_seconds: u64,
    #[serde(default)]
    pub pr_number: Option<u64>,
    #[serde(default)]
    pub contract_hash: Option<String>,
}

/// An active ephemeral semantic lease stored in RAM only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub lease_id: String,
    pub agent_id: String,
    pub repo_id: String,
    pub scopes: Vec<String>,
    pub ttl_seconds: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_number: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_hash: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// Details of an active lease that collided with a requested lease.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaseConflict {
    pub lease_id: String,
    pub agent_id: String,
    pub repo_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_number: Option<u64>,
    pub overlapping_scopes: Vec<String>,
    pub existing_scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
}

/// Response returned on successful `POST /hub/leases` (`201 Created`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaseCreatedResponse {
    pub lease: Lease,
    pub provenance_hash: String,
    pub event_seq: u64,
}

/// Response returned on `DELETE /hub/leases/{lease_id}` (`200 OK`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaseReleasedResponse {
    pub deleted: bool,
    pub lease_id: String,
    pub provenance_hash: String,
    pub event_seq: u64,
}

/// Pairwise overlap entry inside the collision matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollisionMatrixEntry {
    pub lease_a: String,
    pub lease_b: String,
    pub agent_a: String,
    pub agent_b: String,
    pub repo_id: String,
    pub overlapping_scopes: Vec<String>,
}

/// Historical `409 Conflict` event kept in a bounded ephemeral ring buffer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentCollision {
    pub timestamp: DateTime<Utc>,
    pub repo_id: String,
    pub requesting_agent: String,
    pub requested_scopes: Vec<String>,
    pub conflicting_lease_ids: Vec<String>,
    pub conflicting_agents: Vec<String>,
    pub overlapping_scopes: Vec<String>,
    pub provenance_hash: String,
}

/// Response returned on `GET /hub/leases`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeasesListResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    pub active_leases: Vec<Lease>,
    pub collision_matrix: Vec<CollisionMatrixEntry>,
    pub recent_collisions: Vec<RecentCollision>,
}

/// One PR entry in the topological merge-order recommendation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeOrderEntry {
    pub rank: usize,
    pub pr_number: u64,
    pub repo_id: String,
    pub agent_ids: Vec<String>,
    pub lease_ids: Vec<String>,
    pub scopes: Vec<String>,
    pub expires_at: DateTime<Utc>,
    pub overlap_count: usize,
    pub depends_on_prs: Vec<u64>,
    pub rationale: String,
}

/// Response returned on `GET /hub/merge-order`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeOrderResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    pub order: Vec<MergeOrderEntry>,
    pub unassigned_leases: Vec<Lease>,
    pub total_prs: usize,
}

/// Event kind stored in the append-only provenance chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvenanceEventType {
    LeaseAcquired,
    LeaseReleased,
    LeaseExpired,
    LeaseCollision,
}

impl ProvenanceEventType {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LeaseAcquired => "lease_acquired",
            Self::LeaseReleased => "lease_released",
            Self::LeaseExpired => "lease_expired",
            Self::LeaseCollision => "lease_collision",
        }
    }
}

/// Immutable hash-chained event in the in-memory provenance log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceEvent {
    pub seq: u64,
    pub timestamp: DateTime<Utc>,
    pub event_type: ProvenanceEventType,
    pub repo_id: String,
    pub agent_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_number: Option<u64>,
    pub scopes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contract_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    pub prev_hash: String,
    pub event_hash: String,
}

/// Response returned on `GET /hub/provenance`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo_id: Option<String>,
    pub anchor_hash: String,
    pub head_hash: String,
    pub max_events: usize,
    pub total_events: usize,
    pub evicted_events: u64,
    pub chain_valid: bool,
    pub events: Vec<ProvenanceEvent>,
}

/// Health response returned on `GET /hub/health`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub mode: String,
    pub active_leases: usize,
}

#[derive(Debug)]
struct RegistryInner {
    leases: BTreeMap<String, Lease>,
    provenance: VecDeque<ProvenanceEvent>,
    recent_collisions: VecDeque<RecentCollision>,
    anchor_hash: String,
    head_hash: String,
    next_seq: u64,
    evicted_events: u64,
}

impl Default for RegistryInner {
    fn default() -> Self {
        Self {
            leases: BTreeMap::new(),
            provenance: VecDeque::new(),
            recent_collisions: VecDeque::new(),
            anchor_hash: GENESIS_HASH.to_owned(),
            head_hash: GENESIS_HASH.to_owned(),
            next_seq: 1,
            evicted_events: 0,
        }
    }
}

/// Thread-safe ephemeral state backing all `routeloom-hub` HTTP routes.
#[derive(Clone)]
pub struct HubState {
    inner: Arc<Mutex<RegistryInner>>,
    clock: ClockFn,
}

impl Default for HubState {
    fn default() -> Self {
        Self::new()
    }
}

impl HubState {
    /// Creates a new empty ephemeral hub using the system UTC clock.
    #[must_use]
    pub fn new() -> Self {
        Self::with_clock(Arc::new(Utc::now))
    }

    /// Creates a new empty ephemeral hub with an injected clock (ideal for tests).
    #[must_use]
    pub fn with_clock(clock: ClockFn) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RegistryInner::default())),
            clock,
        }
    }

    /// Returns the health snapshot after purging any expired leases.
    pub fn health(&self) -> Result<HealthResponse, LeaseError> {
        let now = (self.clock)();
        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);
        Ok(HealthResponse {
            status: "ok".to_owned(),
            mode: "ephemeral-no-source".to_owned(),
            active_leases: inner.leases.len(),
        })
    }

    /// Validates and attempts to acquire a semantic lease.
    pub fn acquire_lease(
        &self,
        req: &CreateLeaseRequest,
    ) -> Result<LeaseCreatedResponse, LeaseError> {
        let validated = validate_create_request(req)?;
        let now = (self.clock)();
        let ttl_i64 = i64::try_from(validated.ttl_seconds).map_err(|_| {
            LeaseError::InvalidRequest("ttl_seconds exceeds supported range".to_owned())
        })?;
        let expires_at = now + Duration::seconds(ttl_i64);

        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);

        let conflicts = find_conflicts(&inner.leases, &validated.repo_id, &validated.scopes);
        if !conflicts.is_empty() {
            let conflicting_ids: Vec<String> =
                conflicts.iter().map(|c| c.lease_id.clone()).collect();
            let conflicting_agents: Vec<String> = conflicts
                .iter()
                .map(|c| c.agent_id.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let overlapping_union: Vec<String> = conflicts
                .iter()
                .flat_map(|c| c.overlapping_scopes.iter().cloned())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let details = format!(
                "conflict with lease(s) [{}] on scope(s) [{}]",
                conflicting_ids.join(", "),
                overlapping_union.join(", ")
            );
            let event = append_provenance(
                &mut inner,
                now,
                ProvenanceEventType::LeaseCollision,
                &validated.repo_id,
                &validated.agent_id,
                None,
                validated.pr_number,
                validated.scopes.clone(),
                validated.contract_hash.clone(),
                Some(details),
            );
            push_recent_collision(
                &mut inner,
                RecentCollision {
                    timestamp: now,
                    repo_id: validated.repo_id,
                    requesting_agent: validated.agent_id,
                    requested_scopes: validated.scopes,
                    conflicting_lease_ids: conflicting_ids,
                    conflicting_agents,
                    overlapping_scopes: overlapping_union,
                    provenance_hash: event.event_hash.clone(),
                },
            );
            return Err(LeaseError::Conflict {
                conflicts,
                provenance_hash: event.event_hash,
                event_seq: event.seq,
            });
        }

        let lease_id = format!("lease_{}", Ulid::new().to_string().to_lowercase());
        let lease = Lease {
            lease_id: lease_id.clone(),
            agent_id: validated.agent_id,
            repo_id: validated.repo_id,
            scopes: validated.scopes,
            ttl_seconds: validated.ttl_seconds,
            pr_number: validated.pr_number,
            contract_hash: validated.contract_hash,
            created_at: now,
            expires_at,
        };
        inner.leases.insert(lease_id.clone(), lease.clone());

        let event = append_provenance(
            &mut inner,
            now,
            ProvenanceEventType::LeaseAcquired,
            &lease.repo_id,
            &lease.agent_id,
            Some(lease_id),
            lease.pr_number,
            lease.scopes.clone(),
            lease.contract_hash.clone(),
            Some(format!("ttl={}s", lease.ttl_seconds)),
        );

        Ok(LeaseCreatedResponse {
            lease,
            provenance_hash: event.event_hash,
            event_seq: event.seq,
        })
    }

    /// Lists active non-expired leases and their pairwise collision matrix.
    pub fn list_leases(&self, repo_id: Option<&str>) -> Result<LeasesListResponse, LeaseError> {
        let now = (self.clock)();
        let repo_filter = normalize_optional_filter(repo_id);
        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);

        let mut active_leases: Vec<Lease> = inner
            .leases
            .values()
            .filter(|lease| repo_filter.is_none_or(|r| lease.repo_id == r))
            .cloned()
            .collect();
        active_leases.sort_by(|a, b| {
            a.repo_id
                .cmp(&b.repo_id)
                .then_with(|| a.expires_at.cmp(&b.expires_at))
                .then_with(|| a.lease_id.cmp(&b.lease_id))
        });

        let collision_matrix = build_collision_matrix(&active_leases);
        let recent_collisions: Vec<RecentCollision> = inner
            .recent_collisions
            .iter()
            .filter(|c| repo_filter.is_none_or(|r| c.repo_id == r))
            .cloned()
            .collect();

        Ok(LeasesListResponse {
            repo_id: repo_filter.map(str::to_owned),
            active_leases,
            collision_matrix,
            recent_collisions,
        })
    }

    /// Releases an active lease by ID.
    pub fn release_lease(&self, lease_id: &str) -> Result<LeaseReleasedResponse, LeaseError> {
        let now = (self.clock)();
        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);

        let lease = inner
            .leases
            .remove(lease_id)
            .ok_or_else(|| LeaseError::NotFound(lease_id.to_owned()))?;
        let event = append_provenance(
            &mut inner,
            now,
            ProvenanceEventType::LeaseReleased,
            &lease.repo_id,
            &lease.agent_id,
            Some(lease.lease_id.clone()),
            lease.pr_number,
            lease.scopes,
            lease.contract_hash,
            Some("released by caller".to_owned()),
        );

        Ok(LeaseReleasedResponse {
            deleted: true,
            lease_id: lease.lease_id,
            provenance_hash: event.event_hash,
            event_seq: event.seq,
        })
    }

    /// Computes a deterministic topological merge-order recommendation across active PR leases.
    pub fn merge_order(&self, repo_id: Option<&str>) -> Result<MergeOrderResponse, LeaseError> {
        let now = (self.clock)();
        let repo_filter = normalize_optional_filter(repo_id);
        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);

        let active: Vec<Lease> = inner
            .leases
            .values()
            .filter(|lease| repo_filter.is_none_or(|r| lease.repo_id == r))
            .cloned()
            .collect();

        let (order, unassigned_leases) = compute_merge_order(&active);
        let total_prs = order.len();

        Ok(MergeOrderResponse {
            repo_id: repo_filter.map(str::to_owned),
            order,
            unassigned_leases,
            total_prs,
        })
    }

    /// Returns the append-only hash-chained provenance log (optionally filtered by `repo_id`).
    pub fn provenance(&self, repo_id: Option<&str>) -> Result<ProvenanceResponse, LeaseError> {
        let now = (self.clock)();
        let repo_filter = normalize_optional_filter(repo_id);
        let mut inner = self.inner.lock().map_err(|_| LeaseError::LockPoisoned)?;
        purge_expired(&mut inner, now);

        let all_events: Vec<ProvenanceEvent> = inner.provenance.iter().cloned().collect();
        let chain_valid = verify_provenance_chain(&all_events, &inner.anchor_hash);
        let events = match repo_filter {
            Some(repo) => all_events
                .into_iter()
                .filter(|ev| ev.repo_id == repo)
                .collect(),
            None => all_events,
        };

        Ok(ProvenanceResponse {
            repo_id: repo_filter.map(str::to_owned),
            anchor_hash: inner.anchor_hash.clone(),
            head_hash: inner.head_hash.clone(),
            max_events: MAX_PROVENANCE_EVENTS,
            total_events: inner.provenance.len(),
            evicted_events: inner.evicted_events,
            chain_valid,
            events,
        })
    }
}

struct ValidatedLeaseRequest {
    agent_id: String,
    repo_id: String,
    scopes: Vec<String>,
    ttl_seconds: u64,
    pr_number: Option<u64>,
    contract_hash: Option<String>,
}

fn validate_create_request(req: &CreateLeaseRequest) -> Result<ValidatedLeaseRequest, LeaseError> {
    let agent_id = validate_short_field("agent_id", &req.agent_id)?;
    let repo_id = validate_short_field("repo_id", &req.repo_id)?;
    if req.ttl_seconds == 0 {
        return Err(LeaseError::InvalidRequest(
            "ttl_seconds must be greater than 0".to_owned(),
        ));
    }
    if req.ttl_seconds > MAX_TTL_SECONDS {
        return Err(LeaseError::InvalidRequest(format!(
            "ttl_seconds must not exceed {MAX_TTL_SECONDS}"
        )));
    }
    if req.scopes.is_empty() {
        return Err(LeaseError::InvalidRequest(
            "scopes must contain at least one scope".to_owned(),
        ));
    }
    if req.scopes.len() > MAX_SCOPES_PER_LEASE {
        return Err(LeaseError::InvalidRequest(format!(
            "scopes must not exceed {MAX_SCOPES_PER_LEASE} entries"
        )));
    }

    let mut normalized_scopes = BTreeSet::new();
    for raw in &req.scopes {
        let scope = normalize_scope(raw);
        if scope.is_empty() {
            return Err(LeaseError::InvalidRequest(
                "scopes must not contain empty entries".to_owned(),
            ));
        }
        if scope.len() > MAX_SCOPE_LEN {
            return Err(LeaseError::InvalidRequest(format!(
                "scope exceeds max length of {MAX_SCOPE_LEN} bytes"
            )));
        }
        if scope.contains('\n') || scope.contains('\r') {
            return Err(LeaseError::InvalidRequest(
                "scopes must be single-line identifiers (no source code)".to_owned(),
            ));
        }
        normalized_scopes.insert(scope);
    }

    let contract_hash = match &req.contract_hash {
        Some(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(validate_short_field("contract_hash", trimmed)?)
            }
        }
        None => None,
    };

    Ok(ValidatedLeaseRequest {
        agent_id,
        repo_id,
        scopes: normalized_scopes.into_iter().collect(),
        ttl_seconds: req.ttl_seconds,
        pr_number: req.pr_number,
        contract_hash,
    })
}

fn validate_short_field(name: &str, value: &str) -> Result<String, LeaseError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(LeaseError::InvalidRequest(format!(
            "{name} must not be empty"
        )));
    }
    if trimmed.len() > MAX_METADATA_LEN {
        return Err(LeaseError::InvalidRequest(format!(
            "{name} exceeds max length of {MAX_METADATA_LEN} bytes"
        )));
    }
    if trimmed.contains('\n') || trimmed.contains('\r') {
        return Err(LeaseError::InvalidRequest(format!(
            "{name} must be a single-line identifier"
        )));
    }
    Ok(trimmed.to_owned())
}

fn normalize_optional_filter(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

/// Normalizes a semantic scope identifier (trims whitespace, `./` prefix, and trailing `/`).
#[must_use]
pub fn normalize_scope(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    while let Some(stripped) = s.strip_prefix("./") {
        s = stripped.to_owned();
    }
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

/// Returns `true` if two semantic scopes overlap (exact, wildcard `/**` / `/*`,
/// or segment-boundary prefix containment on `/` or `:`).
#[must_use]
pub fn scopes_overlap(a_raw: &str, b_raw: &str) -> bool {
    let a = normalize_scope(a_raw);
    let b = normalize_scope(b_raw);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b || a == "*" || a == "**" || b == "*" || b == "**" {
        return true;
    }
    scope_covers(&a, &b) || scope_covers(&b, &a)
}

fn scope_covers(pattern: &str, target: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix("/**") {
        return prefix.is_empty()
            || target == prefix
            || target
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'));
    }
    if let Some(prefix) = pattern.strip_suffix("/*") {
        return target
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'));
    }
    if let Some(prefix) = pattern.strip_suffix(":*") {
        return target == prefix
            || target
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with(':'));
    }
    target
        .strip_prefix(pattern)
        .is_some_and(|rest| rest.starts_with('/') || rest.starts_with(':'))
}

fn overlapping_scopes_between(a: &[String], b: &[String]) -> Vec<String> {
    let mut overlaps = BTreeSet::new();
    for left in a {
        for right in b {
            if scopes_overlap(left, right) {
                overlaps.insert(left.clone());
                overlaps.insert(right.clone());
            }
        }
    }
    overlaps.into_iter().collect()
}

fn find_conflicts(
    active: &BTreeMap<String, Lease>,
    repo_id: &str,
    requested_scopes: &[String],
) -> Vec<LeaseConflict> {
    let mut conflicts = Vec::new();
    for lease in active.values() {
        if lease.repo_id != repo_id {
            continue;
        }
        let overlaps = overlapping_scopes_between(requested_scopes, &lease.scopes);
        if !overlaps.is_empty() {
            conflicts.push(LeaseConflict {
                lease_id: lease.lease_id.clone(),
                agent_id: lease.agent_id.clone(),
                repo_id: lease.repo_id.clone(),
                pr_number: lease.pr_number,
                overlapping_scopes: overlaps,
                existing_scopes: lease.scopes.clone(),
                expires_at: lease.expires_at,
            });
        }
    }
    conflicts
}

fn build_collision_matrix(leases: &[Lease]) -> Vec<CollisionMatrixEntry> {
    let mut entries = Vec::new();
    for (i, a) in leases.iter().enumerate() {
        for b in leases.iter().skip(i + 1) {
            if a.repo_id != b.repo_id {
                continue;
            }
            let overlaps = overlapping_scopes_between(&a.scopes, &b.scopes);
            if !overlaps.is_empty() {
                entries.push(CollisionMatrixEntry {
                    lease_a: a.lease_id.clone(),
                    lease_b: b.lease_id.clone(),
                    agent_a: a.agent_id.clone(),
                    agent_b: b.agent_id.clone(),
                    repo_id: a.repo_id.clone(),
                    overlapping_scopes: overlaps,
                });
            }
        }
    }
    entries
}

fn purge_expired(inner: &mut RegistryInner, now: DateTime<Utc>) {
    let expired_ids: Vec<String> = inner
        .leases
        .iter()
        .filter(|(_, lease)| lease.expires_at <= now)
        .map(|(id, _)| id.clone())
        .collect();
    for id in expired_ids {
        if let Some(lease) = inner.leases.remove(&id) {
            let _ = append_provenance(
                inner,
                now,
                ProvenanceEventType::LeaseExpired,
                &lease.repo_id,
                &lease.agent_id,
                Some(lease.lease_id),
                lease.pr_number,
                lease.scopes,
                lease.contract_hash,
                Some("ttl expired".to_owned()),
            );
        }
    }
}

fn push_recent_collision(inner: &mut RegistryInner, record: RecentCollision) {
    if inner.recent_collisions.len() >= MAX_RECENT_COLLISIONS {
        inner.recent_collisions.pop_front();
    }
    inner.recent_collisions.push_back(record);
}

#[allow(clippy::too_many_arguments)]
fn append_provenance(
    inner: &mut RegistryInner,
    timestamp: DateTime<Utc>,
    event_type: ProvenanceEventType,
    repo_id: &str,
    agent_id: &str,
    lease_id: Option<String>,
    pr_number: Option<u64>,
    scopes: Vec<String>,
    contract_hash: Option<String>,
    details: Option<String>,
) -> ProvenanceEvent {
    let seq = inner.next_seq;
    inner.next_seq += 1;
    let prev_hash = inner.head_hash.clone();
    let event_hash = compute_event_hash(
        seq,
        timestamp,
        event_type,
        repo_id,
        agent_id,
        lease_id.as_deref(),
        pr_number,
        &scopes,
        contract_hash.as_deref(),
        details.as_deref(),
        &prev_hash,
    );
    let event = ProvenanceEvent {
        seq,
        timestamp,
        event_type,
        repo_id: repo_id.to_owned(),
        agent_id: agent_id.to_owned(),
        lease_id,
        pr_number,
        scopes,
        contract_hash,
        details,
        prev_hash,
        event_hash: event_hash.clone(),
    };

    if inner.provenance.len() >= MAX_PROVENANCE_EVENTS {
        if let Some(evicted) = inner.provenance.pop_front() {
            inner.anchor_hash = evicted.event_hash;
            inner.evicted_events += 1;
        }
    }
    inner.head_hash = event_hash;
    inner.provenance.push_back(event.clone());
    event
}

fn update_len_prefixed(hasher: &mut blake3::Hasher, value: &str) {
    hasher.update(&(value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
}

fn update_opt_str(hasher: &mut blake3::Hasher, value: Option<&str>) {
    match value {
        Some(v) => {
            hasher.update(&[1]);
            update_len_prefixed(hasher, v);
        }
        None => {
            hasher.update(&[0]);
        }
    }
}

/// Computes the deterministic `blake3` hex digest for a provenance event.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn compute_event_hash(
    seq: u64,
    timestamp: DateTime<Utc>,
    event_type: ProvenanceEventType,
    repo_id: &str,
    agent_id: &str,
    lease_id: Option<&str>,
    pr_number: Option<u64>,
    scopes: &[String],
    contract_hash: Option<&str>,
    details: Option<&str>,
    prev_hash: &str,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"routeloom-hub-provenance-v1");
    hasher.update(&seq.to_le_bytes());
    update_len_prefixed(&mut hasher, &timestamp.to_rfc3339());
    update_len_prefixed(&mut hasher, event_type.as_str());
    update_len_prefixed(&mut hasher, repo_id);
    update_len_prefixed(&mut hasher, agent_id);
    update_opt_str(&mut hasher, lease_id);
    match pr_number {
        Some(pr) => {
            hasher.update(&[1]);
            hasher.update(&pr.to_le_bytes());
        }
        None => {
            hasher.update(&[0]);
        }
    }
    hasher.update(&(scopes.len() as u64).to_le_bytes());
    for scope in scopes {
        update_len_prefixed(&mut hasher, scope);
    }
    update_opt_str(&mut hasher, contract_hash);
    update_opt_str(&mut hasher, details);
    update_len_prefixed(&mut hasher, prev_hash);
    hasher.finalize().to_hex().to_string()
}

/// Verifies that every event links to the previous hash starting from `expected_anchor`
/// and matches its recomputed `blake3` digest.
#[must_use]
pub fn verify_provenance_chain(events: &[ProvenanceEvent], expected_anchor: &str) -> bool {
    let mut prev = expected_anchor;
    for ev in events {
        if ev.prev_hash != prev {
            return false;
        }
        let recomputed = compute_event_hash(
            ev.seq,
            ev.timestamp,
            ev.event_type,
            &ev.repo_id,
            &ev.agent_id,
            ev.lease_id.as_deref(),
            ev.pr_number,
            &ev.scopes,
            ev.contract_hash.as_deref(),
            ev.details.as_deref(),
            &ev.prev_hash,
        );
        if ev.event_hash != recomputed {
            return false;
        }
        prev = &ev.event_hash;
    }
    true
}

struct PrGroup {
    repo_id: String,
    pr_number: u64,
    agent_ids: BTreeSet<String>,
    lease_ids: Vec<String>,
    scopes: BTreeSet<String>,
    expires_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
}

fn scope_parent_prefix(scope: &str) -> Option<&str> {
    if let Some((parent, _)) = scope.rsplit_once('/') {
        if !parent.is_empty() {
            return Some(parent);
        }
    }
    if let Some((parent, _)) = scope.rsplit_once(':') {
        if !parent.is_empty() {
            return Some(parent);
        }
    }
    None
}

fn pr_proximity_score(a: &PrGroup, b: &PrGroup) -> usize {
    if a.repo_id != b.repo_id {
        return 0;
    }
    let mut score = 0;
    for sa in &a.scopes {
        for sb in &b.scopes {
            if scopes_overlap(sa, sb) {
                score += 2;
            } else if let (Some(pa), Some(pb)) = (scope_parent_prefix(sa), scope_parent_prefix(sb))
            {
                if pa == pb {
                    score += 1;
                }
            }
        }
    }
    score
}

type MergePriority = (usize, DateTime<Utc>, DateTime<Utc>, u64, usize);

struct MergeDag {
    overlap_counts: Vec<usize>,
    in_degree: Vec<usize>,
    dependents: Vec<Vec<usize>>,
    depends_on: Vec<Vec<u64>>,
}

fn group_leases_by_pr(active: &[Lease]) -> (Vec<PrGroup>, Vec<Lease>) {
    let mut groups: BTreeMap<(String, u64), PrGroup> = BTreeMap::new();
    let mut unassigned = Vec::new();

    for lease in active {
        let Some(pr_number) = lease.pr_number else {
            unassigned.push(lease.clone());
            continue;
        };
        let key = (lease.repo_id.clone(), pr_number);
        let group = groups.entry(key).or_insert_with(|| PrGroup {
            repo_id: lease.repo_id.clone(),
            pr_number,
            agent_ids: BTreeSet::new(),
            lease_ids: Vec::new(),
            scopes: BTreeSet::new(),
            expires_at: lease.expires_at,
            created_at: lease.created_at,
        });
        group.agent_ids.insert(lease.agent_id.clone());
        group.lease_ids.push(lease.lease_id.clone());
        group.scopes.extend(lease.scopes.iter().cloned());
        if lease.expires_at < group.expires_at {
            group.expires_at = lease.expires_at;
        }
        if lease.created_at < group.created_at {
            group.created_at = lease.created_at;
        }
    }

    unassigned.sort_by(|a, b| {
        a.expires_at
            .cmp(&b.expires_at)
            .then_with(|| a.lease_id.cmp(&b.lease_id))
    });
    (groups.into_values().collect(), unassigned)
}

fn build_merge_dag(nodes: &[PrGroup]) -> MergeDag {
    let n = nodes.len();
    let mut overlap_counts = vec![0_usize; n];
    let mut in_degree = vec![0_usize; n];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut depends_on: Vec<Vec<u64>> = vec![Vec::new(); n];

    for i in 0..n {
        for j in (i + 1)..n {
            let weight = pr_proximity_score(&nodes[i], &nodes[j]);
            if weight == 0 {
                continue;
            }
            overlap_counts[i] += weight;
            overlap_counts[j] += weight;
            // Acyclic edge direction: earlier TTL (then earlier created_at, then lower PR number) goes first.
            let key_i = (nodes[i].expires_at, nodes[i].created_at, nodes[i].pr_number);
            let key_j = (nodes[j].expires_at, nodes[j].created_at, nodes[j].pr_number);
            if key_i <= key_j {
                dependents[i].push(j);
                depends_on[j].push(nodes[i].pr_number);
                in_degree[j] += 1;
            } else {
                dependents[j].push(i);
                depends_on[i].push(nodes[j].pr_number);
                in_degree[i] += 1;
            }
        }
    }

    MergeDag {
        overlap_counts,
        in_degree,
        dependents,
        depends_on,
    }
}

fn merge_rationale(deps: &[u64], overlap_weight: usize) -> String {
    if deps.is_empty() && overlap_weight == 0 {
        "disjoint scopes (0 overlaps), earliest TTL".to_owned()
    } else if deps.is_empty() {
        format!("leads shared scope group (overlap weight {overlap_weight}), earliest TTL")
    } else {
        format!(
            "ordered after PR(s) {} due to shared scope proximity",
            deps.iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn compute_merge_order(active: &[Lease]) -> (Vec<MergeOrderEntry>, Vec<Lease>) {
    let (nodes, unassigned) = group_leases_by_pr(active);
    let mut dag = build_merge_dag(&nodes);

    let mut ready: BinaryHeap<Reverse<MergePriority>> = BinaryHeap::new();
    for (idx, deg) in dag.in_degree.iter().enumerate() {
        if *deg == 0 {
            ready.push(Reverse((
                dag.overlap_counts[idx],
                nodes[idx].expires_at,
                nodes[idx].created_at,
                nodes[idx].pr_number,
                idx,
            )));
        }
    }

    let mut order = Vec::with_capacity(nodes.len());
    while let Some(Reverse((_, _, _, _, idx))) = ready.pop() {
        let g = &nodes[idx];
        let mut deps = dag.depends_on[idx].clone();
        deps.sort_unstable();
        let rationale = merge_rationale(&deps, dag.overlap_counts[idx]);
        let mut lease_ids = g.lease_ids.clone();
        lease_ids.sort();
        order.push(MergeOrderEntry {
            rank: order.len() + 1,
            pr_number: g.pr_number,
            repo_id: g.repo_id.clone(),
            agent_ids: g.agent_ids.iter().cloned().collect(),
            lease_ids,
            scopes: g.scopes.iter().cloned().collect(),
            expires_at: g.expires_at,
            overlap_count: dag.overlap_counts[idx],
            depends_on_prs: deps,
            rationale,
        });

        for &next in &dag.dependents[idx] {
            dag.in_degree[next] -= 1;
            if dag.in_degree[next] == 0 {
                ready.push(Reverse((
                    dag.overlap_counts[next],
                    nodes[next].expires_at,
                    nodes[next].created_at,
                    nodes[next].pr_number,
                    next,
                )));
            }
        }
    }

    (order, unassigned)
}
