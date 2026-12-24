//! In-memory semantic product graph, cascade `rev_hash` staleness,
//! diagnostics, *Blast Radius* simulation, and tiered Context Packs for RouteLoom.

pub mod compiler;
pub mod error;
pub mod feature_contract;
pub mod flow_layout;
pub mod graph;
pub mod packs;
pub mod page_ia;
pub mod parity;

pub use compiler::CompileOptions;
pub use error::GraphError;
pub use graph::{missing_states_for, DiagnosticScope, GraphEdge, GraphNode, ProductGraph};
pub use packs::{
    estimate_tokens, EntityPack, DEFAULT_FOCUSED_PACK_BUDGET, DEFAULT_INGESTION_PACK_BUDGET,
    DEFAULT_PAGE_IA_PACK_BUDGET, MAX_FOCUSED_PACK_BUDGET,
};
