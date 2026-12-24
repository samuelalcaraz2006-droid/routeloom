use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use routeloom_graph::ProductGraph;
use routeloom_model::DaemonEvent;
use routeloom_store::RepoStore;
use tokio::sync::broadcast;

use crate::agent_ops::AgentOpsStore;
use crate::ai_providers::AiConfigStore;
use crate::error::ServerError;
use crate::external_tools::ExternalAuditStore;
use crate::hub_client::HubClientStore;
use crate::preview_profiles::PreviewProfileStore;
use crate::preview_proxy::{build_proxy_client, ProxyHttpClient};
use crate::user_prefs::UserPreferencesStore;

const MAX_EVENT_HISTORY: usize = 128;

/// Shared state owned by the local loopback `axum` daemon.
pub struct AppState {
    pub store: RepoStore,
    pub graph: RwLock<ProductGraph>,
    pub events_tx: broadcast::Sender<DaemonEvent>,
    pub preview_profiles: PreviewProfileStore,
    pub ai_config: AiConfigStore,
    pub hub_client: HubClientStore,
    pub user_prefs: UserPreferencesStore,
    pub agent_ops: AgentOpsStore,
    pub external_audit: ExternalAuditStore,
    pub project_id: String,
    pub proxy_client: ProxyHttpClient,
    history: RwLock<VecDeque<DaemonEvent>>,
    seq: AtomicU64,
    pub port: u16,
    pub token: String,
    pub offline: bool,
    pub no_ai: bool,
}

impl AppState {
    /// Initializes daemon state by loading the current `.routeloom/` snapshot into RAM.
    pub fn new(
        store: RepoStore,
        port: u16,
        token: String,
        offline: bool,
        no_ai: bool,
    ) -> Result<Self, ServerError> {
        Self::new_with_data_dir(store, port, token, offline, no_ai, None)
    }

    /// Initializes daemon state with an optional override for the off-repo preview data directory.
    pub fn new_with_data_dir(
        store: RepoStore,
        port: u16,
        token: String,
        offline: bool,
        no_ai: bool,
        data_dir_override: Option<PathBuf>,
    ) -> Result<Self, ServerError> {
        let snapshot = store.load_snapshot()?;
        let project_id = snapshot.manifest.project.id.as_str().to_owned();
        let preview_profiles = match data_dir_override {
            Some(base_dir) => PreviewProfileStore::new_at(base_dir, &project_id)?,
            None => PreviewProfileStore::for_project(&project_id)?,
        };
        let ai_config = AiConfigStore::new_at(preview_profiles.repo_dir());
        let hub_client = HubClientStore::new_at(preview_profiles.repo_dir());
        let user_prefs = UserPreferencesStore::new_at(preview_profiles.repo_dir());
        let agent_ops = AgentOpsStore::new_at(preview_profiles.repo_dir());
        let external_audit = ExternalAuditStore::new_at(preview_profiles.repo_dir());
        let graph = ProductGraph::from_snapshot(snapshot);
        let (events_tx, _) = broadcast::channel(256);

        Ok(Self {
            store,
            graph: RwLock::new(graph),
            events_tx,
            preview_profiles,
            ai_config,
            hub_client,
            user_prefs,
            agent_ops,
            external_audit,
            project_id,
            proxy_client: build_proxy_client(),
            history: RwLock::new(VecDeque::new()),
            seq: AtomicU64::new(0),
            port,
            token,
            offline,
            no_ai,
        })
    }

    /// Reloads `.routeloom/` from disk and swaps the in-memory `ProductGraph`.
    pub fn reload_graph(&self) -> Result<(), ServerError> {
        let snapshot = self.store.load_snapshot()?;
        let next_graph = ProductGraph::from_snapshot(snapshot);
        let mut guard = self
            .graph
            .write()
            .map_err(|_| ServerError::Conflict("graph lock poisoned".to_owned()))?;
        *guard = next_graph;
        Ok(())
    }

    /// Emits a sequenced [`DaemonEvent`], records it in the replay buffer, and broadcasts it to SSE subscribers.
    pub fn emit_event(&self, build: impl FnOnce(u64) -> DaemonEvent) -> DaemonEvent {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let event = build(seq);

        if let Ok(mut hist) = self.history.write() {
            if hist.len() >= MAX_EVENT_HISTORY {
                hist.pop_front();
            }
            hist.push_back(event.clone());
        }

        let _ = self.events_tx.send(event.clone());
        event
    }

    /// Returns buffered events whose `seq` is strictly greater than `last_event_id`.
    #[must_use]
    pub fn events_since(&self, last_event_id: u64) -> Vec<DaemonEvent> {
        self.history.read().map_or_else(
            |_| Vec::new(),
            |hist| {
                hist.iter()
                    .filter(|ev| event_seq(ev) > last_event_id)
                    .cloned()
                    .collect()
            },
        )
    }
}

/// Returns the monotonically increasing sequence number of a [`DaemonEvent`].
#[must_use]
pub const fn event_seq(event: &DaemonEvent) -> u64 {
    match event {
        DaemonEvent::GraphUpdated { seq }
        | DaemonEvent::LayoutUpdated { seq }
        | DaemonEvent::ProposalAdded { seq, .. }
        | DaemonEvent::ProposalUpdated { seq, .. }
        | DaemonEvent::ScanCompleted { seq, .. } => *seq,
    }
}

/// Returns the SSE event name corresponding to a [`DaemonEvent`].
#[must_use]
pub const fn event_name(event: &DaemonEvent) -> &'static str {
    match event {
        DaemonEvent::GraphUpdated { .. } => "graph.updated",
        DaemonEvent::LayoutUpdated { .. } => "layout.updated",
        DaemonEvent::ProposalAdded { .. } => "proposal.added",
        DaemonEvent::ProposalUpdated { .. } => "proposal.updated",
        DaemonEvent::ScanCompleted { .. } => "scan.completed",
    }
}
