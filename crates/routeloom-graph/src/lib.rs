//! In-memory semantic product graph, cascade `rev_hash` staleness,
//! diagnostics, *Blast Radius* simulation, and tiered Context Packs for RouteLoom.

pub mod audit;
pub mod ci_parsers;
pub mod compiler;
pub mod compliance;
pub mod contrast;
pub mod diff;
pub mod error;
pub mod external_audit;
pub mod feature_contract;
pub mod flow_layout;
pub mod graph;
pub mod invariants;
pub mod packs;
pub mod page_ia;
pub mod parity;
pub mod ratchet;
pub mod slice;

pub use ci_parsers::{
    parse_junit_xml, parse_playwright_json, test_report_to_external_findings, ParsedTestCase,
    ParsedTestSuiteReport,
};
pub use compiler::CompileOptions;
pub use compliance::{
    classify_pii_field, deterministic_signal_id, ComplianceReport, PiiFieldFinding,
};
pub use contrast::{compute_design_contrasts, contrast_ratio, parse_css_color, Rgb};
pub use diff::compute_graph_diff;
pub use error::GraphError;
pub use external_audit::{
    append_external_findings_to_markdown, correlate_external_findings,
    deterministic_external_finding_id, is_ephemeral_routeloom_path, parse_axe_json,
    parse_external_audit, parse_knip_json, parse_lighthouse_json, parse_sarif,
    prioritize_and_cap_findings, MAX_EXTERNAL_FINDINGS, PER_TOOL_RESERVE_LIMIT,
};
pub use graph::{
    is_auth_surface, is_e2e_target_surface, is_public_convention_api_path, missing_states_for,
    DiagnosticScope, GraphEdge, GraphNode, ProductGraph,
};
pub use packs::{
    estimate_tokens, EntityPack, DEFAULT_FOCUSED_PACK_BUDGET, DEFAULT_INGESTION_PACK_BUDGET,
    DEFAULT_PAGE_IA_PACK_BUDGET, MAX_FOCUSED_PACK_BUDGET,
};
