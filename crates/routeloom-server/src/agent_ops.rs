//! Off-repo local `AgentOps` telemetry store (`$XDG_DATA_HOME/routeloom/<repo>/agent-ops.json`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rand::RngCore;
use routeloom_model::{AgentOpsMetrics, AgentOpsRun, TaskTier};

use crate::error::ServerError;

/// Maximum number of recent runs retained in `agent-ops.json`.
pub const MAX_AGENT_OPS_RUNS: usize = 200;

/// Maximum number of top failure reasons returned in [`AgentOpsMetrics`].
pub const TOP_FAILURE_REASONS_LIMIT: usize = 5;

/// Persists local `AgentOps` run telemetry strictly outside the target Git repository.
pub struct AgentOpsStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl AgentOpsStore {
    /// Opens the `agent-ops.json` store inside the off-repo `base_dir`.
    #[must_use]
    pub fn new_at(base_dir: &Path) -> Self {
        Self {
            path: base_dir.join("agent-ops.json"),
            lock: Mutex::new(()),
        }
    }

    /// Returns the absolute off-repo path of `agent-ops.json`.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Loads recorded runs and returns aggregated [`AgentOpsMetrics`].
    #[must_use]
    pub fn load_metrics(&self) -> AgentOpsMetrics {
        let Ok(_guard) = self.lock.lock() else {
            return compute_metrics(&[]);
        };
        let runs = read_runs_unlocked(&self.path);
        compute_metrics(&runs)
    }

    /// Appends a run (keeping the 200 most recent entries), writes atomically, and returns updated metrics.
    pub fn record_run(&self, mut run: AgentOpsRun) -> Result<AgentOpsMetrics, ServerError> {
        let target = run.target.trim().to_owned();
        if target.is_empty() {
            return Err(ServerError::BadRequest(
                "agent-ops run target cannot be empty".to_owned(),
            ));
        }
        run.target = target;
        if run.id.trim().is_empty() {
            run.id = generate_run_id();
        }
        if let Some(reason) = run.failure_reason.take() {
            let trimmed = reason.trim();
            if !trimmed.is_empty() {
                run.failure_reason = Some(trimmed.to_owned());
            }
        }

        let _guard = self
            .lock
            .lock()
            .map_err(|_| ServerError::Conflict("agent-ops lock poisoned".to_owned()))?;
        let mut runs = read_runs_unlocked(&self.path);
        runs.insert(0, run);
        runs.truncate(MAX_AGENT_OPS_RUNS);

        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| ServerError::Conflict(err.to_string()))?;
        }
        let body = serde_json::to_string_pretty(&runs)
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, format!("{body}\n"))
            .map_err(|err| ServerError::Conflict(err.to_string()))?;
        fs::rename(&tmp, &self.path).map_err(|err| ServerError::Conflict(err.to_string()))?;

        Ok(compute_metrics(&runs))
    }
}

fn read_runs_unlocked(path: &Path) -> Vec<AgentOpsRun> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<AgentOpsRun>>(&raw).ok())
        .map_or_default(|mut runs| {
            runs.truncate(MAX_AGENT_OPS_RUNS);
            runs
        })
}

/// Computes aggregated [`AgentOpsMetrics`] from a slice of recent runs.
#[must_use]
pub fn compute_metrics(runs: &[AgentOpsRun]) -> AgentOpsMetrics {
    let total_runs = runs.len();
    let one_shot_count = runs.iter().filter(|run| run.one_shot).count();
    let one_shot_rate_pct = (one_shot_count * 100)
        .checked_div(total_runs)
        .map_or(0, |pct| u8::try_from(pct).unwrap_or(100));

    let mut by_tier: BTreeMap<String, usize> = BTreeMap::new();
    let mut failure_counts: BTreeMap<String, usize> = BTreeMap::new();

    for run in runs {
        *by_tier.entry(task_tier_key(run.task_tier)).or_insert(0) += 1;
        if let Some(reason) = run
            .failure_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            *failure_counts.entry(reason.to_owned()).or_insert(0) += 1;
        }
    }

    let mut ranked_failures: Vec<(String, usize)> = failure_counts.into_iter().collect();
    ranked_failures.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_failure_reasons: Vec<String> = ranked_failures
        .into_iter()
        .take(TOP_FAILURE_REASONS_LIMIT)
        .map(|(reason, _)| reason)
        .collect();

    let recent_runs: Vec<AgentOpsRun> = runs.iter().take(MAX_AGENT_OPS_RUNS).cloned().collect();

    AgentOpsMetrics {
        total_runs,
        one_shot_count,
        one_shot_rate_pct,
        by_tier,
        top_failure_reasons,
        recent_runs,
    }
}

fn task_tier_key(tier: TaskTier) -> String {
    match tier {
        TaskTier::Tier1Scoped => "tier1_scoped".to_owned(),
        TaskTier::Tier2MultiLayer => "tier2_multi_layer".to_owned(),
        TaskTier::Tier3Architecture => "tier3_architecture".to_owned(),
    }
}

fn generate_run_id() -> String {
    let mut bytes = [0_u8; 8];
    rand::rng().fill_bytes(&mut bytes);
    let mut id = String::with_capacity(20);
    id.push_str("run_");
    for b in bytes {
        let _ = write!(id, "{b:02x}");
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn make_run(id: &str, tier: TaskTier, one_shot: bool, reason: Option<&str>) -> AgentOpsRun {
        AgentOpsRun {
            id: id.to_owned(),
            task_tier: tier,
            target: "billing".to_owned(),
            one_shot,
            iterations: if one_shot { 1 } else { 3 },
            failure_reason: reason.map(str::to_owned),
            timestamp: Utc::now(),
        }
    }

    #[test]
    fn agent_ops_persists_computes_metrics_and_caps_at_200() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = AgentOpsStore::new_at(dir.path());
        assert_eq!(store.load_metrics().total_runs, 0);
        assert_eq!(store.load_metrics().one_shot_rate_pct, 0);

        store
            .record_run(make_run("r1", TaskTier::Tier1Scoped, true, None))
            .expect("record r1");
        store
            .record_run(make_run(
                "r2",
                TaskTier::Tier2MultiLayer,
                false,
                Some("missing_rls"),
            ))
            .expect("record r2");
        store
            .record_run(make_run(
                "r3",
                TaskTier::Tier2MultiLayer,
                false,
                Some("missing_rls"),
            ))
            .expect("record r3");
        let m = store
            .record_run(make_run(
                "r4",
                TaskTier::Tier3Architecture,
                true,
                Some("stale_contract"),
            ))
            .expect("record r4");

        assert_eq!(m.total_runs, 4);
        assert_eq!(m.one_shot_count, 2);
        assert_eq!(m.one_shot_rate_pct, 50);
        assert_eq!(m.by_tier.get("tier1_scoped"), Some(&1));
        assert_eq!(m.by_tier.get("tier2_multi_layer"), Some(&2));
        assert_eq!(m.by_tier.get("tier3_architecture"), Some(&1));
        assert_eq!(
            m.top_failure_reasons,
            vec!["missing_rls".to_owned(), "stale_contract".to_owned()]
        );
        assert_eq!(m.recent_runs[0].id, "r4");

        // Cap at 200 most recent entries.
        for i in 0..205 {
            store
                .record_run(make_run(
                    &format!("cap_{i}"),
                    TaskTier::Tier1Scoped,
                    true,
                    None,
                ))
                .expect("record cap");
        }
        let capped = store.load_metrics();
        assert_eq!(capped.total_runs, MAX_AGENT_OPS_RUNS);
        assert_eq!(capped.recent_runs.len(), MAX_AGENT_OPS_RUNS);
        assert_eq!(capped.recent_runs[0].id, "cap_204");
        assert!(store.path().ends_with("agent-ops.json"));
    }
}
