use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use routeloom_model::{
    BusinessRule, CanvasLayout, Decision, DecisionId, DesignContract, DomainObject, Manifest,
    ObjectId, Persona, PersonaId, Proposal, ProposalId, ProposalState, RuleId, Scenario,
    ScenarioId, Surface, SurfaceId, TrackerLinksFile, SCHEMA_VERSION,
};
use serde::de::DeserializeOwned;
use walkdir::WalkDir;

use crate::error::StoreError;
use crate::fs_util::{
    ensure_within_root, to_canonical_toml, toml_error_location, write_atomic, RepoLock,
};
use crate::snapshot::{CorruptFileError, LoadedProposal, ProposalOrigin, RepoSnapshot};

const ROUTELOOM_DIR: &str = ".routeloom";
const MANIFEST_REL: &str = "manifest.toml";
const LAYOUT_REL: &str = "canvas/layout.toml";
const DESIGN_REL: &str = "design/tokens.toml";
const TRACKER_LINKS_REL: &str = "tracker/links.toml";
const LOCK_REL: &str = "local/repo.lock";
const GITIGNORE_CONTENT: &str = "local/\n";

/// Canonical TOML repository store confined to `<repo_root>/.routeloom/`.
#[derive(Debug, Clone)]
pub struct RepoStore {
    repo_root: PathBuf,
    routeloom_dir: PathBuf,
}

impl RepoStore {
    /// Creates a store handle targeting `<repo_root>/.routeloom/`.
    #[must_use]
    pub fn new(repo_root: impl Into<PathBuf>) -> Self {
        let repo_root = repo_root.into();
        let routeloom_dir = repo_root.join(ROUTELOOM_DIR);
        Self {
            repo_root,
            routeloom_dir,
        }
    }

    /// Returns the target repository root directory.
    #[must_use]
    pub fn repo_root(&self) -> &Path {
        &self.repo_root
    }

    /// Returns the `.routeloom/` directory path.
    #[must_use]
    pub fn routeloom_dir(&self) -> &Path {
        &self.routeloom_dir
    }

    /// Returns the inter-process lock file path (`.routeloom/local/repo.lock`).
    #[must_use]
    pub fn lock_path(&self) -> PathBuf {
        self.routeloom_dir.join(LOCK_REL)
    }

    /// Initializes the canonical `.routeloom/` structure inside `repo_root`.
    pub fn init(
        &self,
        name: impl Into<String>,
        description: impl Into<String>,
    ) -> Result<Manifest, StoreError> {
        let manifest_path = self.routeloom_dir.join(MANIFEST_REL);
        if manifest_path.exists() {
            return Err(StoreError::AlreadyInitialized(manifest_path));
        }

        let _lock = RepoLock::acquire(&self.lock_path())?;
        if manifest_path.exists() {
            return Err(StoreError::AlreadyInitialized(manifest_path));
        }

        for dir in [
            "decisions",
            "surfaces",
            "personas",
            "scenarios",
            "rules",
            "objects",
            "design",
            "tracker",
            "canvas",
            "staged-proposals",
            "local/proposals",
            "local/thumbs",
            "local/cache",
        ] {
            let path = self.routeloom_dir.join(dir);
            fs::create_dir_all(&path).map_err(|source| StoreError::Io { path, source })?;
        }

        let gitignore_path = self.routeloom_dir.join(".gitignore");
        write_atomic(&gitignore_path, GITIGNORE_CONTENT)?;

        let manifest = Manifest::new(name, description);
        let manifest_toml = to_canonical_toml(&manifest, MANIFEST_REL)?;
        write_atomic(&manifest_path, &manifest_toml)?;

        let layout = CanvasLayout::default();
        let layout_toml = to_canonical_toml(&layout, LAYOUT_REL)?;
        let layout_path = self.routeloom_dir.join(LAYOUT_REL);
        write_atomic(&layout_path, &layout_toml)?;

        Ok(manifest)
    }

    /// Acquires an exclusive advisory lock on `.routeloom/local/repo.lock`.
    pub fn lock(&self) -> Result<RepoLock, StoreError> {
        RepoLock::acquire(&self.lock_path())
    }

    /// Loads the full repository snapshot resiliently without panicking on corrupt entity files.
    pub fn load_snapshot(&self) -> Result<RepoSnapshot, StoreError> {
        let manifest_path = self.routeloom_dir.join(MANIFEST_REL);
        if !manifest_path.exists() {
            return Err(StoreError::NotInitialized(self.repo_root.clone()));
        }

        let manifest_safe = ensure_within_root(&self.routeloom_dir, Path::new(MANIFEST_REL))?;
        let manifest: Manifest = read_toml_strict(&manifest_safe, MANIFEST_REL)?;
        if manifest.schema_version != SCHEMA_VERSION {
            return Err(StoreError::UnsupportedSchemaVersion {
                found: manifest.schema_version,
                expected: SCHEMA_VERSION,
            });
        }

        let mut parse_errors = Vec::new();
        let decisions = self.load_decisions(&mut parse_errors);
        let surfaces = self.load_surfaces(&mut parse_errors);
        let personas = self.load_personas(&mut parse_errors);
        let scenarios = self.load_scenarios(&mut parse_errors);
        let rules = self.load_rules(&mut parse_errors);
        let objects = self.load_objects(&mut parse_errors);
        let design = self.load_design(&mut parse_errors);
        let tracker_links = self.load_tracker_links(&mut parse_errors);
        let layout = self.load_layout(&mut parse_errors);
        let proposals = self.load_proposals(&mut parse_errors);

        Ok(RepoSnapshot {
            manifest,
            decisions,
            surfaces,
            personas,
            scenarios,
            rules,
            objects,
            design,
            tracker_links,
            layout,
            proposals,
            parse_errors,
        })
    }

    /// Writes `.routeloom/manifest.toml` atomically under `RepoLock`.
    pub fn save_manifest(&self, manifest: &Manifest) -> Result<PathBuf, StoreError> {
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(MANIFEST_REL))?;
        let content = to_canonical_toml(manifest, MANIFEST_REL)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single Decision file.
    pub fn save_decision(&self, decision: &mut Decision) -> Result<PathBuf, StoreError> {
        decision.normalize();
        decision.refresh_rev_hash()?;
        decision.validate()?;

        let rel = format!("decisions/{}.toml", decision.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(decision, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single Surface file.
    pub fn save_surface(&self, surface: &mut Surface) -> Result<PathBuf, StoreError> {
        surface.normalize();
        surface.refresh_rev_hash()?;
        surface.validate()?;

        let rel = format!("surfaces/{}.toml", surface.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(surface, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single Persona file.
    pub fn save_persona(&self, persona: &mut Persona) -> Result<PathBuf, StoreError> {
        persona.normalize();
        persona.refresh_rev_hash()?;
        persona.validate()?;

        let rel = format!("personas/{}.toml", persona.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(persona, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single Scenario file.
    pub fn save_scenario(&self, scenario: &mut Scenario) -> Result<PathBuf, StoreError> {
        scenario.normalize();
        scenario.refresh_rev_hash()?;
        scenario.validate()?;

        let rel = format!("scenarios/{}.toml", scenario.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(scenario, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single `BusinessRule` file.
    pub fn save_rule(&self, rule: &mut BusinessRule) -> Result<PathBuf, StoreError> {
        rule.normalize();
        rule.refresh_rev_hash()?;
        rule.validate()?;

        let rel = format!("rules/{}.toml", rule.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(rule, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, validates, and atomically writes a single `DomainObject` file.
    pub fn save_object(&self, object: &mut DomainObject) -> Result<PathBuf, StoreError> {
        object.normalize();
        object.refresh_rev_hash()?;
        object.validate()?;

        let rel = format!("objects/{}.toml", object.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(object, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Normalizes, refreshes `rev_hash`, and atomically writes `.routeloom/design/tokens.toml`.
    pub fn save_design(&self, design: &mut DesignContract) -> Result<PathBuf, StoreError> {
        design.normalize();
        design.refresh_rev_hash()?;

        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(DESIGN_REL))?;
        let content = to_canonical_toml(design, DESIGN_REL)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Atomically writes `.routeloom/tracker/links.toml` under `RepoLock`.
    pub fn save_tracker_links(&self, links: &TrackerLinksFile) -> Result<PathBuf, StoreError> {
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(TRACKER_LINKS_REL))?;
        let content = to_canonical_toml(links, TRACKER_LINKS_REL)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Validates coordinates and atomically writes `.routeloom/canvas/layout.toml`.
    ///
    /// Never modifies any Decision or Surface file.
    pub fn save_layout(&self, layout: &CanvasLayout) -> Result<PathBuf, StoreError> {
        layout.validate()?;
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(LAYOUT_REL))?;
        let content = to_canonical_toml(layout, LAYOUT_REL)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Atomically writes a quarantined Proposal to `.routeloom/local/proposals/`.
    pub fn save_local_proposal(&self, proposal: &Proposal) -> Result<PathBuf, StoreError> {
        let rel = format!("local/proposals/{}.toml", proposal.id.as_str());
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(&rel))?;
        let content = to_canonical_toml(proposal, &rel)?;
        write_atomic(&path, &content)?;
        Ok(path)
    }

    /// Copies a `pending` local Proposal into `.routeloom/staged-proposals/` for PR submission.
    pub fn stage_proposal(&self, id: &ProposalId) -> Result<PathBuf, StoreError> {
        let src_rel = format!("local/proposals/{}.toml", id.as_str());
        let dst_rel = format!("staged-proposals/{}.toml", id.as_str());

        let _lock = self.lock()?;
        let src_path = ensure_within_root(&self.routeloom_dir, Path::new(&src_rel))?;
        if !src_path.is_file() {
            return Err(StoreError::ProposalNotFound(id.to_string()));
        }

        let proposal: Proposal = read_toml_strict(&src_path, &src_rel)?;
        if proposal.state != ProposalState::Pending {
            let state_name = match proposal.state {
                ProposalState::Accepted => "accepted",
                ProposalState::Rejected => "rejected",
                ProposalState::Pending => "pending",
            };
            return Err(StoreError::ProposalNotPending(id.to_string(), state_name));
        }

        let dst_path = ensure_within_root(&self.routeloom_dir, Path::new(&dst_rel))?;
        let content = to_canonical_toml(&proposal, &dst_rel)?;
        write_atomic(&dst_path, &content)?;
        Ok(dst_path)
    }

    /// Deletes a single Decision file if present.
    pub fn delete_decision(&self, id: &DecisionId) -> Result<bool, StoreError> {
        let rel = format!("decisions/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    /// Deletes a single Surface file if present.
    pub fn delete_surface(&self, id: &SurfaceId) -> Result<bool, StoreError> {
        let rel = format!("surfaces/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    /// Deletes a single Persona file if present.
    pub fn delete_persona(&self, id: &PersonaId) -> Result<bool, StoreError> {
        let rel = format!("personas/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    /// Deletes a single Scenario file if present.
    pub fn delete_scenario(&self, id: &ScenarioId) -> Result<bool, StoreError> {
        let rel = format!("scenarios/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    /// Deletes a single `BusinessRule` file if present.
    pub fn delete_rule(&self, id: &RuleId) -> Result<bool, StoreError> {
        let rel = format!("rules/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    /// Deletes a single `DomainObject` file if present.
    pub fn delete_object(&self, id: &ObjectId) -> Result<bool, StoreError> {
        let rel = format!("objects/{}.toml", id.as_str());
        self.delete_relative(&rel)
    }

    fn delete_relative(&self, rel: &str) -> Result<bool, StoreError> {
        let _lock = self.lock()?;
        let path = ensure_within_root(&self.routeloom_dir, Path::new(rel))?;
        if !path.exists() {
            return Ok(false);
        }
        fs::remove_file(&path).map_err(|source| StoreError::Io { path, source })?;
        Ok(true)
    }

    fn load_decisions(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<DecisionId, Decision> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("decisions", parse_errors) {
            match read_toml_strict::<Decision>(&path, &rel) {
                Ok(mut decision) => {
                    decision.normalize();
                    let expected_stem = decision.id.as_str();
                    if file_stem_matches(&rel, expected_stem) {
                        map.insert(decision.id.clone(), decision);
                    } else {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!(
                                "filename does not match decision id `{expected_stem}`"
                            ),
                        });
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_surfaces(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<SurfaceId, Surface> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("surfaces", parse_errors) {
            match read_toml_strict::<Surface>(&path, &rel) {
                Ok(mut surface) => {
                    surface.normalize();
                    let expected_stem = surface.id.as_str();
                    if !file_stem_matches(&rel, expected_stem) {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!(
                                "filename does not match surface id `{expected_stem}`"
                            ),
                        });
                    } else if let Err(err) = surface.validate() {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: err.to_string(),
                        });
                    } else {
                        map.insert(surface.id.clone(), surface);
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_personas(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<PersonaId, Persona> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("personas", parse_errors) {
            match read_toml_strict::<Persona>(&path, &rel) {
                Ok(mut persona) => {
                    persona.normalize();
                    let expected_stem = persona.id.as_str();
                    if !file_stem_matches(&rel, expected_stem) {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!(
                                "filename does not match persona id `{expected_stem}`"
                            ),
                        });
                    } else if let Err(err) = persona.validate() {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: err.to_string(),
                        });
                    } else {
                        map.insert(persona.id.clone(), persona);
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_scenarios(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<ScenarioId, Scenario> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("scenarios", parse_errors) {
            match read_toml_strict::<Scenario>(&path, &rel) {
                Ok(mut scenario) => {
                    scenario.normalize();
                    let expected_stem = scenario.id.as_str();
                    if !file_stem_matches(&rel, expected_stem) {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!(
                                "filename does not match scenario id `{expected_stem}`"
                            ),
                        });
                    } else if let Err(err) = scenario.validate() {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: err.to_string(),
                        });
                    } else {
                        map.insert(scenario.id.clone(), scenario);
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_rules(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<RuleId, BusinessRule> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("rules", parse_errors) {
            match read_toml_strict::<BusinessRule>(&path, &rel) {
                Ok(mut rule) => {
                    rule.normalize();
                    let expected_stem = rule.id.as_str();
                    if !file_stem_matches(&rel, expected_stem) {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!("filename does not match rule id `{expected_stem}`"),
                        });
                    } else if let Err(err) = rule.validate() {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: err.to_string(),
                        });
                    } else {
                        map.insert(rule.id.clone(), rule);
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_objects(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<ObjectId, DomainObject> {
        let mut map = BTreeMap::new();
        for (rel, path) in self.list_toml_files("objects", parse_errors) {
            match read_toml_strict::<DomainObject>(&path, &rel) {
                Ok(mut object) => {
                    object.normalize();
                    let expected_stem = object.id.as_str();
                    if !file_stem_matches(&rel, expected_stem) {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: format!("filename does not match object id `{expected_stem}`"),
                        });
                    } else if let Err(err) = object.validate() {
                        parse_errors.push(CorruptFileError {
                            relative_path: rel,
                            line: None,
                            column: None,
                            message: err.to_string(),
                        });
                    } else {
                        map.insert(object.id.clone(), object);
                    }
                }
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        map
    }

    fn load_design(&self, parse_errors: &mut Vec<CorruptFileError>) -> Option<DesignContract> {
        let design_path = self.routeloom_dir.join(DESIGN_REL);
        if !design_path.exists() {
            return None;
        }
        let safe = match ensure_within_root(&self.routeloom_dir, Path::new(DESIGN_REL)) {
            Ok(p) => p,
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, DESIGN_REL));
                return None;
            }
        };
        match read_toml_strict::<DesignContract>(&safe, DESIGN_REL) {
            Ok(mut design) => {
                design.normalize();
                Some(design)
            }
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, DESIGN_REL));
                None
            }
        }
    }

    fn load_tracker_links(&self, parse_errors: &mut Vec<CorruptFileError>) -> TrackerLinksFile {
        let links_path = self.routeloom_dir.join(TRACKER_LINKS_REL);
        if !links_path.exists() {
            return TrackerLinksFile::default();
        }
        let safe = match ensure_within_root(&self.routeloom_dir, Path::new(TRACKER_LINKS_REL)) {
            Ok(p) => p,
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, TRACKER_LINKS_REL));
                return TrackerLinksFile::default();
            }
        };
        match read_toml_strict::<TrackerLinksFile>(&safe, TRACKER_LINKS_REL) {
            Ok(links) => links,
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, TRACKER_LINKS_REL));
                TrackerLinksFile::default()
            }
        }
    }

    fn load_layout(&self, parse_errors: &mut Vec<CorruptFileError>) -> CanvasLayout {
        let layout_path = self.routeloom_dir.join(LAYOUT_REL);
        if !layout_path.exists() {
            return CanvasLayout::default();
        }
        let safe = match ensure_within_root(&self.routeloom_dir, Path::new(LAYOUT_REL)) {
            Ok(p) => p,
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, LAYOUT_REL));
                return CanvasLayout::default();
            }
        };
        match read_toml_strict::<CanvasLayout>(&safe, LAYOUT_REL) {
            Ok(layout) => match layout.validate() {
                Ok(()) => layout,
                Err(err) => {
                    parse_errors.push(CorruptFileError {
                        relative_path: LAYOUT_REL.to_owned(),
                        line: None,
                        column: None,
                        message: err.to_string(),
                    });
                    CanvasLayout::default()
                }
            },
            Err(err) => {
                parse_errors.push(to_corrupt_error(err, LAYOUT_REL));
                CanvasLayout::default()
            }
        }
    }

    fn load_proposals(
        &self,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> BTreeMap<ProposalId, LoadedProposal> {
        let mut map = BTreeMap::new();
        for (subdir, origin) in [
            ("local/proposals", ProposalOrigin::Local),
            ("staged-proposals", ProposalOrigin::Staged),
        ] {
            for (rel, path) in self.list_toml_files(subdir, parse_errors) {
                match read_toml_strict::<Proposal>(&path, &rel) {
                    Ok(proposal) => {
                        let expected_stem = proposal.id.as_str();
                        if file_stem_matches(&rel, expected_stem) {
                            map.insert(
                                proposal.id.clone(),
                                LoadedProposal {
                                    proposal,
                                    origin,
                                    relative_path: rel,
                                },
                            );
                        } else {
                            parse_errors.push(CorruptFileError {
                                relative_path: rel,
                                line: None,
                                column: None,
                                message: format!(
                                    "filename does not match proposal id `{expected_stem}`"
                                ),
                            });
                        }
                    }
                    Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
                }
            }
        }
        map
    }

    fn list_toml_files(
        &self,
        subdir: &str,
        parse_errors: &mut Vec<CorruptFileError>,
    ) -> Vec<(String, PathBuf)> {
        let dir = self.routeloom_dir.join(subdir);
        if !dir.is_dir() {
            return Vec::new();
        }

        let mut files = Vec::new();
        for entry in WalkDir::new(&dir)
            .min_depth(1)
            .max_depth(1)
            .sort_by_file_name()
        {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    parse_errors.push(CorruptFileError {
                        relative_path: subdir.to_owned(),
                        line: None,
                        column: None,
                        message: err.to_string(),
                    });
                    continue;
                }
            };
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let rel = format!("{subdir}/{file_name}");
            match ensure_within_root(&self.routeloom_dir, Path::new(&rel)) {
                Ok(safe) if safe.is_file() => files.push((rel, safe)),
                Ok(_) => {}
                Err(err) => parse_errors.push(to_corrupt_error(err, &rel)),
            }
        }
        files
    }
}

fn read_toml_strict<T: DeserializeOwned>(
    path: &Path,
    relative_path: &str,
) -> Result<T, StoreError> {
    let raw = fs::read_to_string(path).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&raw).map_err(|err| {
        let (line, column) = toml_error_location(&raw, &err);
        StoreError::TomlParse {
            relative_path: relative_path.to_owned(),
            line,
            column,
            message: err.message().to_owned(),
        }
    })
}

fn file_stem_matches(relative_path: &str, expected_stem: &str) -> bool {
    Path::new(relative_path)
        .file_stem()
        .and_then(|s| s.to_str())
        == Some(expected_stem)
}

fn to_corrupt_error(err: StoreError, fallback_rel: &str) -> CorruptFileError {
    match err {
        StoreError::TomlParse {
            relative_path,
            line,
            column,
            message,
        } => CorruptFileError {
            relative_path,
            line,
            column,
            message,
        },
        other => CorruptFileError {
            relative_path: fallback_rel.to_owned(),
            line: None,
            column: None,
            message: other.to_string(),
        },
    }
}
