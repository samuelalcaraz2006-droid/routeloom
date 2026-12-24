//! Optional ephemeral self-hosted coordination service for RouteLoom.
//!
//! `routeloom-hub` stores **zero source code**: only short-lived semantic
//! leases, merge-order recommendations, and a bounded `blake3` hash-chained
//! provenance log in RAM. Git remains the sole source of truth.

#![forbid(unsafe_code)]

pub mod leases;
pub mod routes;

pub use leases::{
    compute_event_hash, normalize_scope, scopes_overlap, verify_provenance_chain, ClockFn,
    CollisionMatrixEntry, CreateLeaseRequest, HealthResponse, HubState, Lease, LeaseConflict,
    LeaseCreatedResponse, LeaseError, LeaseReleasedResponse, LeasesListResponse, MergeOrderEntry,
    MergeOrderResponse, ProvenanceEvent, ProvenanceEventType, ProvenanceResponse, RecentCollision,
    GENESIS_HASH, MAX_PROVENANCE_EVENTS, MAX_RECENT_COLLISIONS, MAX_TTL_SECONDS,
};
pub use routes::{build_router, MAX_BODY_BYTES};

/// Default loopback bind address (`127.0.0.1:4780`).
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1:4780";

/// Environment variable overriding the listen address.
pub const BIND_ADDR_ENV: &str = "ROUTELOOM_HUB_BIND";
