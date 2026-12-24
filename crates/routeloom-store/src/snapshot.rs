use std::collections::BTreeMap;

use routeloom_model::{
    BusinessRule, CanvasLayout, Decision, DecisionId, DesignContract, DomainObject, Manifest,
    ObjectId, Persona, PersonaId, Proposal, ProposalId, RuleId, Scenario, ScenarioId, Surface,
    SurfaceId, TrackerLinksFile,
};

/// Non-fatal TOML parsing or integrity error collected during resilient snapshot loading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorruptFileError {
    pub relative_path: String,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

/// Origin directory of a loaded Proposal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalOrigin {
    /// Quarantined locally in `.routeloom/local/proposals/` (gitignored).
    Local,
    /// Explicitly promoted to `.routeloom/staged-proposals/` for PR review.
    Staged,
}

/// Proposal paired with its provenance directory and repository-relative path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedProposal {
    pub proposal: Proposal,
    pub origin: ProposalOrigin,
    pub relative_path: String,
}

/// Complete deterministic snapshot of `.routeloom/` loaded from disk.
#[derive(Debug, Clone, PartialEq)]
pub struct RepoSnapshot {
    pub manifest: Manifest,
    pub decisions: BTreeMap<DecisionId, Decision>,
    pub surfaces: BTreeMap<SurfaceId, Surface>,
    pub personas: BTreeMap<PersonaId, Persona>,
    pub scenarios: BTreeMap<ScenarioId, Scenario>,
    pub rules: BTreeMap<RuleId, BusinessRule>,
    pub objects: BTreeMap<ObjectId, DomainObject>,
    pub design: Option<DesignContract>,
    pub tracker_links: TrackerLinksFile,
    pub layout: CanvasLayout,
    pub proposals: BTreeMap<ProposalId, LoadedProposal>,
    pub parse_errors: Vec<CorruptFileError>,
}
