import { useEffect, useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  Check,
  Copy,
  DatabaseZap,
  Gauge,
  GitCompareArrows,
  Lock,
  Play,
  Plus,
  RefreshCw,
  Scale,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  Upload,
  Wrench,
} from "lucide-react";
import { api, type ComplianceReport, type ExternalToolsResponse } from "../api/client";
import type {
  AgentOpsMetrics,
  AuditActionItem,
  ExternalAuditFormat,
  GraphDiffReport,
  RatchetReport,
  TaskTier,
} from "../generated";
import { useStudioStore, type ActiveTab } from "../store/useStudioStore";
import { Button, Chip, InfoNote, PedagogyTip, type Tone } from "./ui";

const TIER_LABELS: Record<string, { label: string; tone: Tone }> = {
  tier1_scoped: { label: "Tier 1 Cadré", tone: "success" },
  tier2_multi_layer: { label: "Tier 2 Multi-couches", tone: "brand" },
  tier3_architecture: { label: "Tier 3 Architecture", tone: "warning" },
};

function scoreTone(score: number): Tone {
  if (score >= 80) return "success";
  if (score >= 60) return "warning";
  return "danger";
}

function severityTone(severity: string): Tone {
  if (severity === "error") return "danger";
  if (severity === "warning") return "warning";
  return "info";
}

function riskTone(risk: string): Tone {
  if (risk === "high") return "danger";
  if (risk === "medium") return "warning";
  if (risk === "low") return "info";
  return "success";
}

export function AuditView() {
  const auditReport = useStudioStore((s) => s.auditReport);
  const surfaces = useStudioStore((s) => s.surfaces);
  const objects = useStudioStore((s) => s.objects);
  const loadAudit = useStudioStore((s) => s.loadAudit);
  const runScan = useStudioStore((s) => s.runScan);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const openWireframeForSurface = useStudioStore((s) => s.openWireframeForSurface);
  const setToast = useStudioStore((s) => s.setToast);

  const [axisFilter, setAxisFilter] = useState<string>("all");
  const [severityFilter, setSeverityFilter] = useState<string>("all");
  const [apiRiskOnly, setApiRiskOnly] = useState(false);
  const [copiedBrief, setCopiedBrief] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [diffOpen, setDiffOpen] = useState(false);
  const [diffLoading, setDiffLoading] = useState(false);
  const [diffReport, setDiffReport] = useState<GraphDiffReport | null>(null);
  const [ratchetLoading, setRatchetLoading] = useState(false);
  const [ratchetReport, setRatchetReport] = useState<RatchetReport | null>(null);
  const [agentOps, setAgentOps] = useState<AgentOpsMetrics | null>(null);
  const [runTarget, setRunTarget] = useState("");
  const [runTier, setRunTier] = useState<TaskTier>("tier2_multi_layer");
  const [runOneShot, setRunOneShot] = useState(true);
  const [runIterations, setRunIterations] = useState(1);
  const [runFailureReason, setRunFailureReason] = useState("");
  const [savingRun, setSavingRun] = useState(false);
  const [compliance, setCompliance] = useState<ComplianceReport | null>(null);
  const [copiedAuditTrail, setCopiedAuditTrail] = useState(false);
  const [externalTools, setExternalTools] = useState<ExternalToolsResponse | null>(null);
  const [importFormat, setImportFormat] = useState<ExternalAuditFormat>("sarif");
  const [runningTools, setRunningTools] = useState(false);
  const [importingExternal, setImportingExternal] = useState(false);
  const [extToolFilter, setExtToolFilter] = useState<string>("all");
  const [extCorrelatedOnly, setExtCorrelatedOnly] = useState(false);

  useEffect(() => {
    let active = true;
    void api
      .fetchAgentOps()
      .then((metrics) => {
        if (active) {
          setAgentOps(metrics);
        }
      })
      .catch(() => {
        // Optional endpoint when daemon is not running in unit tests.
      });
    void api
      .fetchCompliance()
      .then((report) => {
        if (active) {
          setCompliance(report);
        }
      })
      .catch(() => {
        // Optional endpoint when daemon is not running in unit tests.
      });
    void api
      .fetchExternalTools()
      .then((tools) => {
        if (active) {
          setExternalTools(tools);
        }
      })
      .catch(() => {
        // Optional endpoint when daemon is not running in unit tests.
      });
    return () => {
      active = false;
    };
  }, []);

  async function refreshExternalTools() {
    try {
      const next = await api.fetchExternalTools();
      setExternalTools(next);
    } catch {
      // ignore if daemon unavailable
    }
  }

  async function handleRunExternalTools() {
    setRunningTools(true);
    try {
      const res = await api.runExternalTools({});
      await loadAudit();
      await refreshExternalTools();
      setToast(`${res.total_findings} constat(s) externe(s) corrélé(s).`);
    } catch (err) {
      setToast(
        err instanceof Error ? err.message : "Échec de l'exécution des outils open source",
      );
    } finally {
      setRunningTools(false);
    }
  }

  async function handleImportExternalFile(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) {
      return;
    }
    setImportingExternal(true);
    try {
      const payload = await file.text();
      const res = await api.importExternalAudit({
        format: importFormat,
        payload,
      });
      await loadAudit();
      await refreshExternalTools();
      setToast(`${res.imported_count} constat(s) importé(s) et corrélé(s) (${res.total_stored} au total).`);
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Import SARIF / JSON invalide");
    } finally {
      setImportingExternal(false);
    }
  }

  async function handleClearExternalAudit() {
    try {
      await api.clearExternalAudit();
      await loadAudit();
      await refreshExternalTools();
      setToast("Constats externes effacés.");
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Impossible d'effacer les constats externes");
    }
  }

  async function handleRunRatchet() {
    setRatchetLoading(true);
    try {
      const report = await api.fetchRatchet("HEAD");
      setRatchetReport(report);
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Cliquet anti-triche indisponible");
    } finally {
      setRatchetLoading(false);
    }
  }

  async function handleRecordAgentOpsRun(e: React.FormEvent) {
    e.preventDefault();
    const target = runTarget.trim();
    if (!target) {
      return;
    }
    setSavingRun(true);
    try {
      const updated = await api.recordAgentOpsRun({
        id: `run_${Date.now()}`,
        task_tier: runTier,
        target,
        one_shot: runOneShot,
        iterations: Math.max(1, Number(runIterations) || 1),
        failure_reason: !runOneShot && runFailureReason.trim() ? runFailureReason.trim() : undefined,
        timestamp: new Date().toISOString(),
      });
      setAgentOps(updated);
      setRunTarget("");
      setRunFailureReason("");
      setRunIterations(1);
      setRunOneShot(true);
      setToast("Run AgentOps enregistré localement.");
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Impossible d'enregistrer le run AgentOps.");
    } finally {
      setSavingRun(false);
    }
  }

  const surfaceById = useMemo(
    () => new Map(surfaces.map((s) => [s.id, s])),
    [surfaces],
  );
  const objectById = useMemo(
    () => new Map(objects.map((o) => [o.id, o])),
    [objects],
  );
  const externalFindings = auditReport?.external_findings ?? [];
  const externalToolsUsed = auditReport?.external_tools_used ?? [];
  const externalToolCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const f of externalFindings) {
      counts.set(f.tool, (counts.get(f.tool) ?? 0) + 1);
    }
    return Array.from(counts.entries()).sort((a, b) => a[0].localeCompare(b[0]));
  }, [externalFindings]);
  const filteredExternalFindings = useMemo(
    () =>
      externalFindings.filter((f) => {
        if (extToolFilter !== "all" && f.tool !== extToolFilter) {
          return false;
        }
        if (extCorrelatedOnly && f.surface_ids.length === 0 && f.object_ids.length === 0) {
          return false;
        }
        return true;
      }),
    [externalFindings, extToolFilter, extCorrelatedOnly],
  );

  const filteredActions = useMemo(() => {
    const items = auditReport?.action_items ?? [];
    return items.filter((item) => {
      if (axisFilter !== "all" && item.axis !== axisFilter) return false;
      if (severityFilter !== "all" && item.severity !== severityFilter) return false;
      return true;
    });
  }, [auditReport, axisFilter, severityFilter]);

  const filteredEndpoints = useMemo(() => {
    const eps = auditReport?.api_endpoints ?? [];
    return apiRiskOnly ? eps.filter((ep) => ep.risk !== "ok") : eps;
  }, [auditReport, apiRiskOnly]);

  async function handleCopyBrief() {
    if (!auditReport) return;
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(auditReport.markdown_brief);
    }
    setCopiedBrief(true);
    setToast("Rapport d'audit Markdown copié.");
    window.setTimeout(() => setCopiedBrief(false), 1800);
  }

  async function handleCopyAuditTrail() {
    if (!compliance?.audit_trail_markdown) return;
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(compliance.audit_trail_markdown);
    }
    setCopiedAuditTrail(true);
    setToast("Audit Trail Markdown copié.");
    window.setTimeout(() => setCopiedAuditTrail(false), 1800);
  }

  async function handleRescan() {
    setScanning(true);
    try {
      await runScan(true);
      await loadAudit();
    } finally {
      setScanning(false);
    }
  }

  async function handleToggleDiff() {
    const next = !diffOpen;
    setDiffOpen(next);
    if (next && !diffReport) {
      setDiffLoading(true);
      try {
        setDiffReport(await api.fetchDiff("HEAD"));
      } catch (err) {
        setToast(err instanceof Error ? err.message : "Diff Git indisponible");
      } finally {
        setDiffLoading(false);
      }
    }
  }

  function handleOpenAction(item: AuditActionItem) {
    if (item.target_tab === "wireframe" && item.entity_id?.startsWith("surf_")) {
      openWireframeForSurface(item.entity_id);
      return;
    }
    if (item.entity_id) {
      selectEntity(item.entity_id, true);
    }
    setActiveTab(item.target_tab as ActiveTab);
  }

  if (!auditReport) {
    return (
      <div className="mx-auto max-w-4xl p-6">
        <InfoNote
          tone="info"
          icon={<Activity className="h-4 w-4" />}
          title="Chargement de l'audit multi-axes"
          action={
            <Button variant="secondary" size="xs" onClick={() => void loadAudit()}>
              Rafraîchir
            </Button>
          }
        >
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            RouteLoom calcule le score de maturité sur 6 axes (sécurité RLS/API, états UI, ergonomie, E2E, WCAG, vérité produit).
          </p>
        </InfoNote>
      </div>
    );
  }

  const riskyApiCount = auditReport.api_endpoints.filter((e) => e.risk !== "ok").length;
  const failingWcagCount = auditReport.contrast_checks.filter((c) => !c.aa_normal).length;

  return (
    <div className="mx-auto max-w-6xl space-y-5 p-6">
      <header className="at-card flex flex-wrap items-center justify-between gap-4 rounded-[16px] p-5">
        <div className="flex items-center gap-4">
          <div
            className="flex h-16 w-16 shrink-0 flex-col items-center justify-center rounded-[14px] border"
            style={{
              backgroundColor: `var(--${scoreTone(auditReport.global_score)}-tint)`,
              borderColor: `var(--${scoreTone(auditReport.global_score)}-border)`,
              color: `var(--${scoreTone(auditReport.global_score)}-text)`,
            }}
          >
            <span className="font-display tabular-nums text-2xl font-bold leading-none">
              {auditReport.global_score}
            </span>
            <span className="text-[10px] font-medium opacity-80">/100</span>
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="font-display text-lg font-semibold">Audit &amp; Santé</h1>
              <Chip tone={scoreTone(auditReport.global_score)} dot className="px-2 py-0 text-[10px]">
                {auditReport.global_score >= 80
                  ? "Prêt pour la prod"
                  : auditReport.global_score >= 60
                    ? "Points à sécuriser"
                    : "Chantiers critiques"}
              </Chip>
            </div>
            <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
              {auditReport.action_items.length} action(s) · {riskyApiCount} API à vérifier ·{" "}
              {failingWcagCount} contraste(s) WCAG &lt; AA · E2E{" "}
              {auditReport.e2e_covered_surfaces}/{auditReport.e2e_target_surfaces}
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button variant="secondary" size="sm" onClick={() => void handleToggleDiff()}>
            <GitCompareArrows className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Diff Git vs HEAD</span>
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void handleRescan()}
            disabled={scanning}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} aria-hidden="true" />
            <span>{scanning ? "Scan..." : "Re-scanner"}</span>
          </Button>
          <Button variant="primary" size="sm" onClick={() => void handleCopyBrief()}>
            {copiedBrief ? (
              <Check className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span>{copiedBrief ? "Copié !" : "Copier le rapport Agent (MD)"}</span>
          </Button>
        </div>
      </header>

      {diffOpen && (
        <section className="at-card rounded-[14px] p-4">
          <h2 className="font-display text-sm font-semibold">
            Diff sémantique Git (<code className="font-mono-code text-xs">HEAD</code> → working tree)
          </h2>
          {diffLoading ? (
            <p className="mt-2 text-xs" style={{ color: "var(--text-med)" }}>
              Chargement du snapshot Git...
            </p>
          ) : diffReport?.available ? (
            <pre
              className="font-mono-code mt-2 overflow-x-auto whitespace-pre-wrap rounded-[10px] border p-3 text-[11px]"
              style={{
                backgroundColor: "var(--surface-s1)",
                borderColor: "var(--outline-low)",
                color: "var(--text-high)",
              }}
            >
              {diffReport.markdown}
            </pre>
          ) : (
            <p className="mt-2 text-xs" style={{ color: "var(--text-med)" }}>
              {diffReport?.note ?? "Aucun snapshot `.routeloom/` trouvé sur `HEAD`."}
            </p>
          )}
        </section>
      )}

      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <section
          aria-label="Cliquet Anti-Triche"
          className="at-card space-y-3 rounded-[16px] p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Lock className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
              <h2 className="font-display text-sm font-semibold">
                Cliquet Anti-Triche (<code className="font-mono-code text-xs">diff --ratchet</code>)
              </h2>
              {ratchetReport && (
                <Chip
                  tone={ratchetReport.passed ? "success" : "danger"}
                  dot
                  className="px-1.5 py-0 text-[10px]"
                >
                  {ratchetReport.passed ? "passed" : "blocked"}
                </Chip>
              )}
            </div>
            <Button
              variant="secondary"
              size="xs"
              disabled={ratchetLoading}
              onClick={() => void handleRunRatchet()}
            >
              <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{ratchetLoading ? "Vérification..." : "Lancer le cliquet"}</span>
            </Button>
          </div>

          {!ratchetReport ? (
            <p className="text-xs" style={{ color: "var(--text-med)" }}>
              Compare le score et les garde-fous sécurité (RLS, gardes API, tests skippés) face à{" "}
              <code className="font-mono-code text-[11px]">HEAD</code>.
            </p>
          ) : (
            <div className="space-y-2.5">
              <div className="flex flex-wrap items-center gap-2 text-xs">
                <Chip tone="neutral" mono className="tabular-nums px-2 py-0.5 text-[11px]">
                  {ratchetReport.base_score} → {ratchetReport.current_score}
                </Chip>
                {(() => {
                  const delta = ratchetReport.current_score - ratchetReport.base_score;
                  const deltaTone: Tone = delta > 0 ? "success" : delta < 0 ? "danger" : "neutral";
                  const deltaLabel = delta > 0 ? `+${delta}` : `${delta}`;
                  return (
                    <Chip tone={deltaTone} mono className="tabular-nums px-2 py-0.5 text-[11px]">
                      Δ {deltaLabel}
                    </Chip>
                  );
                })()}
                <span className="text-[11px]" style={{ color: "var(--text-low)" }}>
                  Base : <code className="font-mono-code">{ratchetReport.base_ref}</code>
                </span>
              </div>

              {ratchetReport.violations.length === 0 ? (
                <InfoNote
                  tone="success"
                  icon={<ShieldCheck className="h-4 w-4" />}
                  title="Aucune régression ni contournement détecté"
                />
              ) : (
                <ul className="space-y-1.5">
                  {ratchetReport.violations.map((v, idx) => (
                    <li
                      key={`${v.kind}:${v.file ?? idx}:${idx}`}
                      className="space-y-1 rounded-[10px] border p-2.5 text-[11px]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                      }}
                    >
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Chip tone={severityTone(v.severity)} dot className="px-1.5 py-0 text-[10px]">
                          {v.severity}
                        </Chip>
                        <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                          {v.kind}
                        </Chip>
                        {v.file && (
                          <code
                            className="font-mono-code text-[10px]"
                            style={{ color: "var(--text-low)" }}
                          >
                            {v.file}
                          </code>
                        )}
                      </div>
                      <p style={{ color: "var(--text-high)" }}>{v.message}</p>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </section>

        <section
          aria-label="Métriques AgentOps locales"
          className="at-card space-y-3 rounded-[16px] p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Gauge className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
              <h2 className="font-display text-sm font-semibold">Métriques AgentOps locales</h2>
            </div>
            {agentOps && (
              <Chip
                tone={scoreTone(agentOps.one_shot_rate_pct)}
                mono
                className="tabular-nums px-2 py-0 text-[10px]"
              >
                One-Shot {agentOps.one_shot_rate_pct}%
              </Chip>
            )}
          </div>

          {agentOps ? (
            <div className="space-y-2.5">
              <div className="grid grid-cols-2 gap-2">
                <div
                  className="rounded-[10px] border px-3 py-2"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                  }}
                >
                  <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                    One-Shot Rate
                  </div>
                  <div
                    className="font-display tabular-nums text-lg font-bold"
                    style={{ color: "var(--text-high)" }}
                  >
                    {agentOps.one_shot_rate_pct}%
                  </div>
                </div>
                <div
                  className="rounded-[10px] border px-3 py-2"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                  }}
                >
                  <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                    Total runs
                  </div>
                  <div
                    className="font-display tabular-nums text-lg font-bold"
                    style={{ color: "var(--text-high)" }}
                  >
                    {agentOps.total_runs}
                    <span
                      className="ml-1.5 text-[11px] font-normal"
                      style={{ color: "var(--text-med)" }}
                    >
                      ({agentOps.one_shot_count} one-shot)
                    </span>
                  </div>
                </div>
              </div>

              {Object.keys(agentOps.by_tier).length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5">
                  {Object.entries(agentOps.by_tier).map(([tier, count]) => {
                    const meta = TIER_LABELS[tier] ?? { label: tier, tone: "neutral" as Tone };
                    return (
                      <Chip
                        key={tier}
                        tone={meta.tone}
                        mono
                        className="tabular-nums px-1.5 py-0 text-[10px]"
                      >
                        {meta.label}: {count ?? 0}
                      </Chip>
                    );
                  })}
                </div>
              )}

              {agentOps.top_failure_reasons.length > 0 && (
                <div className="space-y-1">
                  <div className="text-[10px] font-semibold uppercase" style={{ color: "var(--text-low)" }}>
                    Principales causes d'échec
                  </div>
                  <ul className="space-y-0.5 text-[11px]" style={{ color: "var(--text-med)" }}>
                    {agentOps.top_failure_reasons.map((reason) => (
                      <li key={reason} className="truncate">
                        • {reason}
                      </li>
                    ))}
                  </ul>
                </div>
              )}
            </div>
          ) : (
            <p className="text-xs" style={{ color: "var(--text-med)" }}>
              Aucun historique AgentOps chargé. Enregistrez un run ci-dessous pour démarrer le suivi
              local.
            </p>
          )}

          <form
            onSubmit={(e) => void handleRecordAgentOpsRun(e)}
            className="grid grid-cols-1 gap-2 border-t pt-3 sm:grid-cols-2"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <input
              aria-label="Cible du run AgentOps"
              required
              value={runTarget}
              onChange={(e) => setRunTarget(e.target.value)}
              placeholder="Cible (ex: zone:facturation)"
              className="at-input px-2.5 py-1.5 text-xs"
            />
            <select
              aria-label="Tier du run AgentOps"
              value={runTier}
              onChange={(e) => setRunTier(e.target.value as TaskTier)}
              className="at-input px-2.5 py-1.5 text-xs"
            >
              <option value="tier1_scoped">Tier 1 Cadré</option>
              <option value="tier2_multi_layer">Tier 2 Multi-couches</option>
              <option value="tier3_architecture">Tier 3 Architecture</option>
            </select>
            <div className="flex items-center gap-3">
              <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px]">
                <input
                  type="checkbox"
                  checked={runOneShot}
                  onChange={(e) => setRunOneShot(e.target.checked)}
                />
                <span>One-shot</span>
              </label>
              <label className="inline-flex items-center gap-1.5 text-[11px]">
                <span style={{ color: "var(--text-med)" }}>Itér.</span>
                <input
                  aria-label="Itérations AgentOps"
                  type="number"
                  min={1}
                  max={50}
                  value={runIterations}
                  onChange={(e) => setRunIterations(Number(e.target.value))}
                  className="at-input w-14 px-2 py-1 text-xs"
                />
              </label>
            </div>
            {!runOneShot && (
              <input
                aria-label="Raison d'échec AgentOps"
                value={runFailureReason}
                onChange={(e) => setRunFailureReason(e.target.value)}
                placeholder="Raison d'échec (optionnel)"
                className="at-input px-2.5 py-1.5 text-xs"
              />
            )}
            <div className="flex justify-end sm:col-span-2">
              <Button type="submit" variant="secondary" size="xs" disabled={savingRun}>
                <Plus className="h-3 w-3" aria-hidden="true" />
                <span>{savingRun ? "Enregistrement..." : "Enregistrer le run"}</span>
              </Button>
            </div>
          </form>
        </section>
      </div>

      <section
        aria-label="Conformité PII / RGPD & Audit Trail"
        className="at-card space-y-3 rounded-[16px] p-4"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <Scale className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">
              Conformité PII / RGPD &amp; Audit Trail
            </h2>
            {compliance && (
              <Chip
                tone={compliance.pii_without_rls_count > 0 ? "danger" : "success"}
                dot
                className="px-1.5 py-0 text-[10px]"
              >
                {compliance.pii_without_rls_count > 0
                  ? `${compliance.pii_without_rls_count} PII sans RLS`
                  : "PII protégées RLS"}
              </Chip>
            )}
          </div>
          <Button
            variant="secondary"
            size="xs"
            disabled={!compliance?.audit_trail_markdown}
            onClick={() => void handleCopyAuditTrail()}
          >
            {copiedAuditTrail ? (
              <Check className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span>{copiedAuditTrail ? "Copié !" : "Copier Audit Trail (MD)"}</span>
          </Button>
        </div>

        {!compliance ? (
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Analyse PII / RGPD indisponible hors-ligne. Connectez le daemon local pour consulter
            les champs sensibles, la couverture RLS et exporter l&apos;Audit Trail Git-friendly.
          </p>
        ) : (
          <div className="space-y-3">
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <div
                className="rounded-[10px] border px-3 py-2"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                  Champs PII détectés
                </div>
                <div
                  className="font-display tabular-nums text-lg font-bold"
                  style={{ color: "var(--text-high)" }}
                >
                  {compliance.pii_fields.length}
                </div>
              </div>
              <div
                className="rounded-[10px] border px-3 py-2"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                  PII sans RLS
                </div>
                <div
                  className="font-display tabular-nums text-lg font-bold"
                  style={{
                    color:
                      compliance.pii_without_rls_count > 0
                        ? "var(--danger-text)"
                        : "var(--success-text)",
                  }}
                >
                  {compliance.pii_without_rls_count}
                </div>
              </div>
              <div
                className="rounded-[10px] border px-3 py-2"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                  Couverture RLS
                </div>
                <div
                  className="font-display tabular-nums text-lg font-bold"
                  style={{ color: "var(--text-high)" }}
                >
                  {compliance.rls_coverage_pct}%
                  <span
                    className="ml-1 text-[11px] font-normal"
                    style={{ color: "var(--text-med)" }}
                  >
                    ({compliance.total_objects} obj.)
                  </span>
                </div>
              </div>
              <div
                className="rounded-[10px] border px-3 py-2"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>
                  Gouvernance tracée
                </div>
                <div
                  className="font-display tabular-nums text-sm font-bold leading-7"
                  style={{ color: "var(--text-high)" }}
                >
                  {compliance.active_decisions} ADR · {compliance.rule_count} règles
                </div>
              </div>
            </div>

            {compliance.frameworks.length > 0 && (
              <div className="flex flex-wrap items-center gap-1.5" aria-label="Référentiels conformité">
                {compliance.frameworks.map((framework) => (
                  <Chip key={framework} tone="brand" className="px-2 py-0 text-[10px]">
                    {framework}
                  </Chip>
                ))}
              </div>
            )}

            {compliance.pii_fields.length === 0 ? (
              <InfoNote
                tone="success"
                icon={<ShieldCheck className="h-4 w-4" />}
                title="Aucun champ PII non classifié détecté"
              />
            ) : (
              <div className="overflow-x-auto">
                <table className="w-full min-w-[600px] border-collapse text-left text-xs">
                  <thead>
                    <tr
                      className="border-b text-[10px] font-semibold uppercase tracking-[0.05em]"
                      style={{ borderColor: "var(--outline-med)", color: "var(--text-low)" }}
                    >
                      <th className="px-2 py-2">Objet</th>
                      <th className="px-2 py-2">Champ</th>
                      <th className="px-2 py-2">Catégorie</th>
                      <th className="px-2 py-2">Base légale</th>
                      <th className="px-2 py-2">RLS</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                    {compliance.pii_fields.slice(0, 12).map((field, idx) => (
                      <tr
                        key={`${field.object_id}:${field.field_name}:${idx}`}
                        style={{ borderColor: "var(--outline-low)" }}
                      >
                        <td className="px-2 py-2 font-medium" style={{ color: "var(--text-high)" }}>
                          {field.object_name}
                          {field.table_name && (
                            <code
                              className="font-mono-code ml-1.5 text-[10px]"
                              style={{ color: "var(--text-low)" }}
                            >
                              {field.table_name}
                            </code>
                          )}
                        </td>
                        <td className="px-2 py-2 font-mono-code text-[11px]">
                          {field.field_name}
                        </td>
                        <td className="px-2 py-2">
                          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                            {field.category}
                          </Chip>
                        </td>
                        <td className="px-2 py-2 text-[11px]" style={{ color: "var(--text-med)" }}>
                          {field.legal_basis_hint}
                        </td>
                        <td className="px-2 py-2">
                          <Chip
                            tone={field.rls_enabled ? "success" : "danger"}
                            dot
                            className="px-1.5 py-0 text-[10px]"
                          >
                            {field.rls_enabled ? "RLS actif" : "Sans RLS"}
                          </Chip>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        )}
      </section>

      <section aria-label="Scores par axe" className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {auditReport.axes.map((axis) => {
          const isSelected = axisFilter === axis.key;
          const tone = scoreTone(axis.score);
          return (
            <button
              key={axis.key}
              type="button"
              onClick={() => setAxisFilter(isSelected ? "all" : axis.key)}
              className="at-card flex flex-col gap-2 rounded-[14px] border p-4 text-left transition-colors"
              style={{
                borderColor: isSelected ? "var(--brand-border)" : "var(--outline-low)",
                backgroundColor: isSelected ? "var(--brand-tint)" : "var(--surface-s0)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                  {axis.label}
                </span>
                <Chip tone={tone} mono className="tabular-nums px-1.5 py-0 text-[10px]">
                  {axis.score}/100
                </Chip>
              </div>
              <div
                className="h-1.5 w-full overflow-hidden rounded-full"
                style={{ backgroundColor: "var(--surface-s2)" }}
              >
                <div
                  className="h-full rounded-full transition-all"
                  style={{
                    width: `${axis.score}%`,
                    backgroundColor: `var(--p-${tone}-500)`,
                  }}
                />
              </div>
              <span className="text-[11px]" style={{ color: "var(--text-med)" }}>
                {axis.summary}
              </span>
            </button>
          );
        })}
      </section>

      <section className="at-card rounded-[16px] p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 pb-3">
          <div className="flex items-center gap-2">
            <h2 className="font-display text-sm font-semibold">File d'actions priorisées</h2>
            <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
              {filteredActions.length}
            </Chip>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Filtrer par sévérité"
              value={severityFilter}
              onChange={(e) => setSeverityFilter(e.target.value)}
              className="at-input px-2.5 py-1 text-xs"
            >
              <option value="all">Toutes sévérités</option>
              <option value="error">Erreurs</option>
              <option value="warning">Warnings</option>
              <option value="info">Infos</option>
            </select>
            {axisFilter !== "all" && (
              <Button variant="ghost" size="xs" onClick={() => setAxisFilter("all")}>
                Effacer filtre axe
              </Button>
            )}
          </div>
        </div>

        {filteredActions.length === 0 ? (
          <InfoNote tone="success" icon={<ShieldCheck className="h-4 w-4" />} title="Aucune action sur ce filtre" />
        ) : (
          <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
            {filteredActions.slice(0, 25).map((item) => (
              <li
                key={item.id}
                className="flex flex-wrap items-center justify-between gap-3 py-2.5"
                style={{ borderColor: "var(--outline-low)" }}
              >
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Chip tone={severityTone(item.severity)} dot className="px-1.5 py-0 text-[10px]">
                      {item.severity}
                    </Chip>
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      {item.axis}
                    </Chip>
                    <span className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                      {item.title}
                    </span>
                  </div>
                  <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-med)" }}>
                    {item.detail}
                  </p>
                </div>
                <Button variant="secondary" size="xs" onClick={() => handleOpenAction(item)}>
                  <span>Ouvrir</span>
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="at-card space-y-3 rounded-[16px] p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <ShieldAlert className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">
              Sécurité API (<code className="font-mono-code text-xs">route.ts</code>)
            </h2>
            <Chip tone={riskyApiCount > 0 ? "warning" : "success"} mono className="tabular-nums px-1.5 py-0 text-[10px]">
              {auditReport.api_endpoints.length}
            </Chip>
          </div>
          <Button
            variant={apiRiskOnly ? "warning" : "secondary"}
            size="xs"
            aria-pressed={apiRiskOnly}
            onClick={() => setApiRiskOnly((v) => !v)}
          >
            <AlertTriangle className="h-3 w-3" aria-hidden="true" />
            <span>À risque uniquement ({riskyApiCount})</span>
          </Button>
        </div>

        <PedagogyTip topic="api_auth" />

        {filteredEndpoints.length === 0 ? (
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            {auditReport.api_endpoints.length === 0
              ? "Aucun endpoint API analysé. Lancez un re-scan pour auditer vos route.ts."
              : "Aucun endpoint à risque détecté."}
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[680px] border-collapse text-left text-xs">
              <thead>
                <tr
                  className="border-b text-[10px] font-semibold uppercase tracking-[0.05em]"
                  style={{ borderColor: "var(--outline-med)", color: "var(--text-low)" }}
                >
                  <th className="px-2 py-2">Risque</th>
                  <th className="px-2 py-2">Méthode</th>
                  <th className="px-2 py-2">Route</th>
                  <th className="px-2 py-2">Garde auth</th>
                  <th className="px-2 py-2">Source</th>
                </tr>
              </thead>
              <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {filteredEndpoints.slice(0, 40).map((ep) => (
                  <tr key={`${ep.method}:${ep.path}`} style={{ borderColor: "var(--outline-low)" }}>
                    <td className="px-2 py-2">
                      <Chip tone={riskTone(ep.risk)} mono className="px-1.5 py-0 text-[10px]">
                        {ep.risk}
                      </Chip>
                    </td>
                    <td className="px-2 py-2 font-mono-code font-semibold">{ep.method}</td>
                    <td className="px-2 py-2 font-mono-code text-[11px]">{ep.path}</td>
                    <td className="px-2 py-2">
                      <div className="flex flex-wrap items-center gap-1">
                        {ep.auth_guard ? (
                          <Chip tone="success" mono className="px-1.5 py-0 text-[10px]">
                            {ep.auth_guard}
                          </Chip>
                        ) : ep.is_public_webhook ? (
                          <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                            webhook
                          </Chip>
                        ) : (
                          <span className="text-[11px]" style={{ color: "var(--text-low)" }}>
                            aucune
                          </span>
                        )}
                        {ep.uses_admin_client && (
                          <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
                            service_role
                          </Chip>
                        )}
                      </div>
                    </td>
                    <td className="px-2 py-2 font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
                      {ep.source_file}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="at-card space-y-3 rounded-[16px] p-4" aria-label="Migrations SQL — Linter Expand/Contract">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <DatabaseZap className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">
              Migrations SQL — Linter Expand/Contract
            </h2>
            <Chip
              tone={
                (auditReport.migration_lints?.length ?? 0) > 0
                  ? auditReport.migration_lints.some((l) => l.severity === "error")
                    ? "danger"
                    : "warning"
                  : "success"
              }
              mono
              className="tabular-nums px-1.5 py-0 text-[10px]"
            >
              {auditReport.migration_lints?.length ?? 0}
            </Chip>
          </div>
        </div>

        <PedagogyTip topic="destructive_sql" />

        {!auditReport.migration_lints || auditReport.migration_lints.length === 0 ? (
          <InfoNote
            tone="success"
            icon={<ShieldCheck className="h-4 w-4" />}
            title="Aucune migration SQL destructive détectée"
          />
        ) : (
          <ul className="space-y-2.5">
            {auditReport.migration_lints.map((lint, idx) => (
              <li
                key={`${lint.file}:${lint.line}:${lint.kind}:${idx}`}
                className="space-y-2 rounded-[12px] border p-3.5 text-xs"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Chip tone={severityTone(lint.severity)} dot className="px-1.5 py-0 text-[10px]">
                      {lint.severity}
                    </Chip>
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      {lint.kind}
                    </Chip>
                    {(lint.table_name || lint.column_name) && (
                      <code
                        className="font-mono-code rounded-[5px] border px-1.5 py-0 text-[11px] font-semibold"
                        style={{
                          backgroundColor: "var(--surface-s0)",
                          borderColor: "var(--outline-low)",
                        }}
                      >
                        {[lint.table_name, lint.column_name].filter(Boolean).join(".")}
                      </code>
                    )}
                  </div>
                  <code className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
                    {lint.file}:{lint.line}
                  </code>
                </div>

                <p style={{ color: "var(--text-high)" }}>{lint.message}</p>

                {lint.expand_contract_hint && (
                  <p
                    className="rounded-[8px] border px-2.5 py-1.5 text-[11px]"
                    style={{
                      backgroundColor: "var(--surface-s0)",
                      borderColor: "var(--outline-low)",
                      color: "var(--text-med)",
                    }}
                  >
                    <strong style={{ color: "var(--text-high)" }}>Expand/Contract :</strong>{" "}
                    {lint.expand_contract_hint}
                  </p>
                )}

                {lint.impacted_surface_ids.length > 0 && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                    <span className="text-[10px] font-medium" style={{ color: "var(--text-low)" }}>
                      Surfaces impactées :
                    </span>
                    {lint.impacted_surface_ids.map((sid) => {
                      const surf = surfaceById.get(sid);
                      return (
                        <button
                          key={sid}
                          type="button"
                          onClick={() => {
                            selectEntity(sid, true);
                            setActiveTab("canvas");
                          }}
                          className="cursor-pointer rounded-[7px] transition-opacity hover:opacity-80"
                        >
                          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                            {surf?.code_binding?.route_pattern ?? surf?.title ?? sid}
                          </Chip>
                        </button>
                      );
                    })}
                  </div>
                )}
              </li>
            ))}
          </ul>
        )}
      </section>

      {/* Moteurs Open Source Fédérés (SARIF / JSON) */}
      <section className="at-card rounded-[16px] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Wrench className="h-4 w-4" style={{ color: "var(--accent)" }} />
            <h2 className="font-display text-sm font-semibold">
              Moteurs Open Source Fédérés (SARIF / JSON)
            </h2>
            {externalFindings.length > 0 && (
              <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {externalFindings.length}
              </Chip>
            )}
            {externalToolsUsed.length > 0 && (
              <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                {externalToolsUsed.join(", ")}
              </Chip>
            )}
            {externalTools?.axe_core_available && (
              <Chip tone="success" mono className="px-1.5 py-0 text-[10px]">
                axe-core CDP actif
              </Chip>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Format d'import externe"
              value={importFormat}
              onChange={(e) => setImportFormat(e.target.value as ExternalAuditFormat)}
              className="rounded-[8px] border px-2 py-1 text-[11px]"
              style={{
                backgroundColor: "var(--surface-s0)",
                borderColor: "var(--outline-low)",
                color: "var(--text-high)",
              }}
            >
              <option value="sarif">SARIF 2.1.0</option>
              <option value="lighthouse">Lighthouse JSON</option>
              <option value="knip">Knip JSON</option>
              <option value="axe_core">axe-core JSON</option>
            </select>

            <label
              className="inline-flex cursor-pointer items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium transition-opacity hover:opacity-85"
              style={{
                backgroundColor: "var(--surface-s0)",
                borderColor: "var(--outline-low)",
                color: "var(--text-high)",
              }}
            >
              <Upload className="h-3.5 w-3.5" />
              {importingExternal ? "Import…" : "Importer SARIF / JSON"}
              <input
                type="file"
                accept=".sarif,.json"
                onChange={(e) => void handleImportExternalFile(e)}
                className="sr-only"
                aria-label="Importer un fichier SARIF ou JSON"
              />
            </label>

            <Button
              size="sm"
              variant="primary"
              disabled={runningTools}
              onClick={() => void handleRunExternalTools()}
            >
              <Play className="h-3.5 w-3.5" />
              {runningTools ? "Exécution…" : "Lancer les outils installés"}
            </Button>

            {externalFindings.length > 0 && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void handleClearExternalAudit()}
                aria-label="Effacer les imports externes"
              >
                <Trash2 className="h-3.5 w-3.5" />
                Effacer
              </Button>
            )}
          </div>
        </div>

        {externalTools && externalTools.tools.length > 0 && (
          <div className="flex flex-wrap gap-1.5">
            {externalTools.tools.map((tool) => (
              <span
                key={tool.id}
                title={
                  tool.installed
                    ? `${tool.name} (${tool.license}) — ${tool.binary_path ?? "PATH"}`
                    : `${tool.name} (${tool.license}) — ${tool.install_hint}`
                }
              >
                <Chip
                  tone={tool.installed ? "success" : "neutral"}
                  mono
                  className="px-2 py-0.5 text-[10px]"
                >
                  {tool.id}
                  {tool.installed
                    ? tool.version
                      ? ` · ${tool.version}`
                      : " · installé"
                    : " · absent"}
                </Chip>
              </span>
            ))}
          </div>
        )}

        {externalFindings.length === 0 ? (
          <p className="text-xs" style={{ color: "var(--text-low)" }}>
            Aucun rapport externe importé. Importez un fichier SARIF 2.1.0 (Semgrep, Gitleaks,
            OSV-Scanner, Trivy, Oxlint, Squawk, CodeQL), Lighthouse, Knip ou axe-core — ou lancez
            les binaires déjà installés sur votre machine.
          </p>
        ) : (
          <div className="space-y-2.5">
            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => setExtToolFilter("all")}
                aria-pressed={extToolFilter === "all"}
                className="cursor-pointer rounded-[7px]"
              >
                <Chip
                  tone={extToolFilter === "all" ? "brand" : "neutral"}
                  mono
                  className="px-2 py-0.5 text-[10px]"
                >
                  Tous ({externalFindings.length})
                </Chip>
              </button>
              {externalToolCounts.map(([tool, count]) => (
                <button
                  key={tool}
                  type="button"
                  onClick={() => setExtToolFilter(tool)}
                  aria-pressed={extToolFilter === tool}
                  className="cursor-pointer rounded-[7px]"
                >
                  <Chip
                    tone={extToolFilter === tool ? "brand" : "neutral"}
                    mono
                    className="px-2 py-0.5 text-[10px]"
                  >
                    {tool} ({count})
                  </Chip>
                </button>
              ))}
              <button
                type="button"
                onClick={() => setExtCorrelatedOnly((v) => !v)}
                aria-pressed={extCorrelatedOnly}
                className="cursor-pointer rounded-[7px] ml-auto"
              >
                <Chip
                  tone={extCorrelatedOnly ? "success" : "neutral"}
                  className="px-2 py-0.5 text-[10px]"
                >
                  Corrélés au graphe uniquement
                </Chip>
              </button>
            </div>

            {filteredExternalFindings.length === 0 ? (
              <p className="text-xs" style={{ color: "var(--text-low)" }}>
                Aucun constat externe ne correspond aux filtres sélectionnés.
              </p>
            ) : (
              <ul className="space-y-2">
                {filteredExternalFindings.slice(0, 40).map((f) => (
              <li
                key={f.id}
                className="rounded-[12px] border p-3 text-xs space-y-1.5"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                      {f.tool}
                    </Chip>
                    <Chip tone={severityTone(f.severity)} className="px-1.5 py-0 text-[10px]">
                      {f.severity}
                    </Chip>
                    <code
                      className="font-mono-code text-[11px] font-semibold"
                      style={{ color: "var(--text-high)" }}
                    >
                      {f.rule_id}
                    </code>
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      {f.axis}
                    </Chip>
                  </div>
                  {(f.file_path || f.url) && (
                    <code
                      className="font-mono-code text-[10px]"
                      style={{ color: "var(--text-low)" }}
                    >
                      {f.file_path
                        ? f.line
                          ? `${f.file_path}:${f.line}`
                          : f.file_path
                        : f.url}
                    </code>
                  )}
                </div>

                <p style={{ color: "var(--text-high)" }}>{f.message}</p>

                {(f.surface_ids.length > 0 || f.object_ids.length > 0) && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                    {f.surface_ids.map((sid) => {
                      const surf = surfaceById.get(sid);
                      return (
                        <button
                          key={sid}
                          type="button"
                          onClick={() => {
                            selectEntity(sid, true);
                            setActiveTab("canvas");
                          }}
                          className="cursor-pointer rounded-[7px] transition-opacity hover:opacity-80"
                        >
                          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                            {surf?.code_binding?.route_pattern ?? surf?.title ?? sid}
                          </Chip>
                        </button>
                      );
                    })}
                    {f.object_ids.map((oid) => {
                      const obj = objectById.get(oid);
                      return (
                        <button
                          key={oid}
                          type="button"
                          onClick={() => {
                            selectEntity(oid, true);
                            setActiveTab("rules");
                          }}
                          className="cursor-pointer rounded-[7px] transition-opacity hover:opacity-80"
                        >
                          <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                            {obj?.table_name ?? obj?.name ?? oid}
                          </Chip>
                        </button>
                      );
                    })}
                  </div>
                )}
              </li>
            ))}
              </ul>
            )}
          </div>
        )}
      </section>

      {auditReport.untested_surface_ids.length > 0 && (
        <section className="at-card rounded-[16px] p-4">
          <div className="flex items-center gap-2 pb-2.5">
            <h2 className="font-display text-sm font-semibold">Routes prod sans test E2E</h2>
            <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
              {auditReport.untested_surface_ids.length}
            </Chip>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {auditReport.untested_surface_ids.map((sid) => {
              const surf = surfaceById.get(sid);
              return (
                <button
                  key={sid}
                  type="button"
                  onClick={() => {
                    selectEntity(sid, true);
                    setActiveTab("matrix");
                  }}
                  className="cursor-pointer rounded-[7px] transition-opacity hover:opacity-80"
                >
                  <Chip tone="neutral" mono className="px-2 py-1 text-[11px]">
                    {surf?.code_binding?.route_pattern ?? surf?.title ?? sid}
                  </Chip>
                </button>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
