import { useCallback, useEffect, useState } from "react";
import {
  Activity,
  Bot,
  Check,
  Copy,
  FileCode2,
  GitBranch,
  Play,
  Plug,
  Radio,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Upload,
  Wrench,
} from "lucide-react";
import {
  api,
  type AiProviderKind,
  type CiTemplatesPreview,
  type IntegrationsOverviewResponse,
  type PlaywrightImportResponse,
  type SentryPullResponse,
} from "../api/client";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote } from "./ui";

export function IntegrationsView() {
  const loadAudit = useStudioStore((s) => s.loadAudit);
  const refreshGraph = useStudioStore((s) => s.refreshGraph);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const setToast = useStudioStore((s) => s.setToast);

  const [overview, setOverview] = useState<IntegrationsOverviewResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // OSS Audit tools
  const [runningTools, setRunningTools] = useState(false);

  // Playwright / JUnit
  const [pwFormat, setPwFormat] = useState<"json" | "junit">("json");
  const [pwImporting, setPwImporting] = useState(false);
  const [pwResult, setPwResult] = useState<PlaywrightImportResponse | null>(null);

  // Sentry pull
  const [sentryOrg, setSentryOrg] = useState("");
  const [sentryProject, setSentryProject] = useState("");
  const [sentryBaseUrl, setSentryBaseUrl] = useState("https://sentry.io");
  const [sentryTokenEnv, setSentryTokenEnv] = useState("SENTRY_AUTH_TOKEN");
  const [sentryDryRun, setSentryDryRun] = useState(true);
  const [sentryLoading, setSentryLoading] = useState(false);
  const [sentryResult, setSentryResult] = useState<SentryPullResponse | null>(null);

  // CI init
  const [ciOwners, setCiOwners] = useState("@team/product");
  const [ciPreview, setCiPreview] = useState<CiTemplatesPreview | null>(null);
  const [ciPreviewOpen, setCiPreviewOpen] = useState(false);
  const [ciApplying, setCiApplying] = useState(false);

  // BYO-AI
  const [aiKind, setAiKind] = useState<AiProviderKind>("none");
  const [aiBaseUrl, setAiBaseUrl] = useState("");
  const [aiModel, setAiModel] = useState("");
  const [aiKeyEnv, setAiKeyEnv] = useState("OPENAI_API_KEY");
  const [aiCliBin, setAiCliBin] = useState("claude");
  const [aiSaving, setAiSaving] = useState(false);
  const [aiTesting, setAiTesting] = useState(false);
  const [aiTestMsg, setAiTestMsg] = useState<{ ok: boolean; text: string } | null>(null);

  // MCP copy
  const [mcpMode, setMcpMode] = useState<"propose" | "read-only">("propose");
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const loadOverview = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api.fetchIntegrationsOverview();
      setOverview(data);
      setAiKind(data.ai.provider_kind);
      setAiBaseUrl(data.ai.base_url);
      setAiModel(data.ai.model);
      setAiKeyEnv(data.ai.api_key_env || "OPENAI_API_KEY");
      setAiCliBin(data.ai.cli_binary || "claude");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Impossible de charger les intégrations.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadOverview();
  }, [loadOverview]);

  async function copyText(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      setToast("Copié dans le presse-papiers.");
      window.setTimeout(() => setCopiedKey(null), 2000);
    } catch {
      setToast("Copie impossible dans ce navigateur.");
    }
  }

  async function handleRunAuditTools() {
    setRunningTools(true);
    try {
      const res = await api.runExternalTools({});
      await loadAudit();
      await loadOverview();
      setToast(`${res.total_findings} constat(s) externe(s) corrélé(s).`);
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Échec de l'exécution des outils.");
    } finally {
      setRunningTools(false);
    }
  }

  async function handleImportPlaywright(e: React.ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setPwImporting(true);
    try {
      const payload = await file.text();
      const res = await api.importPlaywrightReport({ format: pwFormat, payload });
      setPwResult(res);
      await refreshGraph();
      await loadAudit();
      await loadOverview();
      setToast(
        `${res.total_tests} tests importés (${res.failed} échec(s), ${res.updated_surfaces} surface(s)).`,
      );
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Rapport Playwright/JUnit invalide.");
    } finally {
      setPwImporting(false);
    }
  }

  async function handleSentryPull(e: React.FormEvent) {
    e.preventDefault();
    if (!sentryOrg.trim() || !sentryProject.trim()) return;
    setSentryLoading(true);
    try {
      const res = await api.pullSentryIssues({
        org: sentryOrg.trim(),
        project: sentryProject.trim(),
        base_url: sentryBaseUrl.trim() || "https://sentry.io",
        token_env: sentryTokenEnv.trim() || "SENTRY_AUTH_TOKEN",
        dry_run: sentryDryRun,
      });
      setSentryResult(res);
      if (!res.dry_run && res.updated_surfaces > 0) {
        await refreshGraph();
        await loadOverview();
      }
      setToast(
        res.dry_run
          ? `Sentry dry-run : ${res.issues_fetched} issue(s) récupérée(s).`
          : `Sentry : ${res.signals_ingested} signal(aux) ingéré(s) sur ${res.updated_surfaces} surface(s).`,
      );
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Échec du pull Sentry.");
    } finally {
      setSentryLoading(false);
    }
  }

  async function handleToggleCiPreview() {
    if (!ciPreviewOpen) {
      try {
        const preview = await api.fetchCiPreview();
        setCiPreview(preview);
      } catch (err) {
        setToast(err instanceof Error ? err.message : "Prévisualisation CI indisponible.");
        return;
      }
    }
    setCiPreviewOpen((prev) => !prev);
  }

  async function handleApplyCi() {
    setCiApplying(true);
    try {
      const res = await api.applyCiTemplates({ owners: ciOwners.trim() || "@team/product" });
      await loadOverview();
      setToast(
        `CI générée : workflow=${res.workflow_written ? "écrit" : "existant"} · CODEOWNERS=${res.codeowners_written ? "écrit" : "existant"}.`,
      );
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Impossible d'écrire les fichiers CI.");
    } finally {
      setCiApplying(false);
    }
  }

  async function handleSaveAi(e: React.FormEvent) {
    e.preventDefault();
    setAiSaving(true);
    setAiTestMsg(null);
    try {
      await api.saveAiConfig({
        provider_kind: aiKind,
        base_url: aiBaseUrl.trim(),
        model: aiModel.trim(),
        api_key_env: aiKeyEnv.trim(),
        cli_binary: aiCliBin.trim(),
        cli_args: [],
      });
      await loadOverview();
      setToast("Configuration BYO-AI enregistrée hors dépôt Git.");
    } catch (err) {
      setToast(err instanceof Error ? err.message : "Configuration BYO-AI refusée.");
    } finally {
      setAiSaving(false);
    }
  }

  async function handleTestAi() {
    setAiTesting(true);
    setAiTestMsg(null);
    try {
      const res = await api.testAiProvider();
      setAiTestMsg({ ok: res.ok, text: `${res.message} (${res.latency_ms} ms)` });
    } catch (err) {
      setAiTestMsg({
        ok: false,
        text: err instanceof Error ? err.message : "Test BYO-AI impossible.",
      });
    } finally {
      setAiTesting(false);
    }
  }

  if (loading && !overview) {
    return (
      <div className="p-6 text-xs" style={{ color: "var(--text-med)" }}>
        Chargement de la tour de contrôle des intégrations…
      </div>
    );
  }

  const installedTools = overview?.audit_tools.tools.filter((t) => t.installed) ?? [];
  const mcpJson =
    mcpMode === "propose"
      ? (overview?.mcp.claude_code_json ?? "{}")
      : (overview?.mcp.antigravity_json ?? "{}");

  return (
    <div className="mx-auto max-w-6xl space-y-5 p-6">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div className="space-y-1">
          <div className="flex items-center gap-2">
            <Plug className="h-5 w-5" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
            <h2 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
              Intégrations &amp; Outils
            </h2>
          </div>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Tour de contrôle unifiée : CLI d&apos;audit open source, CI Playwright/JUnit, Sentry
            lecture seule, workflow GitHub Actions, BYO-AI, Trackers PM, Hub multi-agents et MCP.
          </p>
        </div>
        <Button variant="secondary" size="xs" onClick={() => void loadOverview()}>
          <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Actualiser</span>
        </Button>
      </header>

      {error && (
        <InfoNote tone="danger" role="alert" title={error} className="rounded-[12px]" />
      )}

      {overview && (
        <div className="grid gap-4 lg:grid-cols-2">
          {/* 1. OSS Audit Engines */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Wrench className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">
                  Moteurs d&apos;Audit Open Source
                </h3>
                <Chip tone="success" mono className="px-1.5 py-0 text-[10px]">
                  {installedTools.length}/{overview.audit_tools.tools.length} installés
                </Chip>
                {overview.audit_tools.axe_core_available && (
                  <Chip tone="success" mono className="px-1.5 py-0 text-[10px]">
                    axe-core CDP
                  </Chip>
                )}
              </div>
              <div className="flex items-center gap-1.5">
                <Button variant="secondary" size="xs" onClick={() => setActiveTab("audit")}>
                  Voir Audit
                </Button>
                <Button
                  variant="primary"
                  size="xs"
                  disabled={runningTools}
                  onClick={() => void handleRunAuditTools()}
                >
                  <Play className="h-3 w-3" aria-hidden="true" />
                  <span>{runningTools ? "Exécution…" : "Lancer"}</span>
                </Button>
              </div>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {overview.audit_tools.tools.map((t) => (
                <span key={t.id} title={t.installed ? `${t.name} (${t.license})` : t.install_hint}>
                  <Chip tone={t.installed ? "success" : "neutral"} mono className="px-2 py-0.5 text-[10px]">
                    {t.id}
                    {t.installed ? " ✓" : ""}
                  </Chip>
                </span>
              ))}
            </div>

            <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
              Constats stockés hors-Git :{" "}
              <strong style={{ color: "var(--text-high)" }}>
                {overview.audit_tools.stored_findings_count}
              </strong>
              {overview.audit_tools.stored_tools.length > 0
                ? ` (${overview.audit_tools.stored_tools.join(", ")})`
                : ""}
            </p>
          </section>

          {/* 2. Playwright / JUnit & Sentry */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Activity className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">
                  CI Playwright / JUnit &amp; Sentry Prod
                </h3>
              </div>
              <div className="flex items-center gap-1.5">
                <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                  CI: {overview.ci_and_prod.ci_signals_count}
                </Chip>
                <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                  Sentry: {overview.ci_and_prod.sentry_signals_count}
                </Chip>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <select
                aria-label="Format rapport de tests"
                value={pwFormat}
                onChange={(e) => setPwFormat(e.target.value as "json" | "junit")}
                className="at-input px-2 py-1 text-[11px]"
              >
                <option value="json">Playwright JSON</option>
                <option value="junit">JUnit XML</option>
              </select>
              <label
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium"
                style={{
                  backgroundColor: "var(--surface-s0)",
                  borderColor: "var(--outline-med)",
                  color: "var(--text-high)",
                }}
              >
                <Upload className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{pwImporting ? "Import…" : "Importer rapport CI"}</span>
                <input
                  type="file"
                  accept=".json,.xml"
                  onChange={(e) => void handleImportPlaywright(e)}
                  className="sr-only"
                  aria-label="Importer un rapport Playwright JSON ou JUnit XML"
                />
              </label>
              {pwResult && (
                <Chip tone={pwResult.failed > 0 ? "danger" : "success"} mono className="px-2 py-0.5 text-[10px]">
                  {pwResult.passed}/{pwResult.total_tests} OK · {pwResult.failed} KO
                </Chip>
              )}
            </div>

            <form onSubmit={(e) => void handleSentryPull(e)} className="grid grid-cols-2 gap-2 text-[11px]">
              <input
                aria-label="Organisation Sentry"
                value={sentryOrg}
                onChange={(e) => setSentryOrg(e.target.value)}
                placeholder="org Sentry"
                className="at-input px-2 py-1"
              />
              <input
                aria-label="Projet Sentry"
                value={sentryProject}
                onChange={(e) => setSentryProject(e.target.value)}
                placeholder="projet Sentry"
                className="at-input px-2 py-1"
              />
              <input
                aria-label="URL base Sentry"
                value={sentryBaseUrl}
                onChange={(e) => setSentryBaseUrl(e.target.value)}
                placeholder="https://sentry.io"
                className="at-input px-2 py-1"
              />
              <input
                aria-label="Variable env token Sentry"
                value={sentryTokenEnv}
                onChange={(e) => setSentryTokenEnv(e.target.value)}
                placeholder="SENTRY_AUTH_TOKEN"
                className="at-input font-mono-code px-2 py-1"
              />
              <div className="col-span-2 flex flex-wrap items-center justify-between gap-2">
                <label className="inline-flex cursor-pointer items-center gap-1.5" style={{ color: "var(--text-med)" }}>
                  <input
                    type="checkbox"
                    checked={sentryDryRun}
                    onChange={(e) => setSentryDryRun(e.target.checked)}
                  />
                  <span>Dry-run (lecture seule sans écrire)</span>
                </label>
                <Button variant="secondary" size="xs" type="submit" disabled={sentryLoading || !sentryOrg.trim() || !sentryProject.trim()}>
                  {sentryLoading ? "Pull…" : "Pull Sentry"}
                </Button>
              </div>
              {sentryResult && (
                <p className="col-span-2 text-[11px]" style={{ color: "var(--text-med)" }}>
                  {sentryResult.issues_fetched} issue(s) récupérée(s) · {sentryResult.signals_ingested} signal(aux) ingéré(s)
                </p>
              )}
            </form>
          </section>

          {/* 3. GitHub Actions CI & CODEOWNERS */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <GitBranch className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">
                  CI GitHub Actions &amp; CODEOWNERS
                </h3>
              </div>
              <div className="flex items-center gap-1.5">
                <Chip tone={overview.ci_and_prod.has_workflow ? "success" : "warning"} className="px-1.5 py-0 text-[10px]">
                  Workflow {overview.ci_and_prod.has_workflow ? "présent" : "absent"}
                </Chip>
                <Chip
                  tone={overview.ci_and_prod.codeowners_protects_routeloom ? "success" : "warning"}
                  className="px-1.5 py-0 text-[10px]"
                >
                  CODEOWNERS {overview.ci_and_prod.codeowners_protects_routeloom ? "protégé" : "manquant"}
                </Chip>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <input
                aria-label="Propriétaires CODEOWNERS"
                value={ciOwners}
                onChange={(e) => setCiOwners(e.target.value)}
                placeholder="@team/product"
                className="at-input font-mono-code flex-1 px-2.5 py-1 text-[11px]"
              />
              <Button variant="secondary" size="xs" onClick={() => void handleToggleCiPreview()}>
                <FileCode2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{ciPreviewOpen ? "Masquer" : "Prévisualiser"}</span>
              </Button>
              <Button variant="primary" size="xs" disabled={ciApplying} onClick={() => void handleApplyCi()}>
                <span>{ciApplying ? "Écriture…" : "Générer CI"}</span>
              </Button>
            </div>

            {ciPreviewOpen && ciPreview && (
              <pre
                className="font-mono-code max-h-48 overflow-auto rounded-[10px] border p-2.5 text-[10px]"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-high)",
                }}
              >
                {ciPreview.workflow_content}
              </pre>
            )}
          </section>

          {/* 4. BYO-AI */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Sparkles className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">BYO-AI (LLM &amp; CLI locaux)</h3>
              </div>
              <Chip
                tone={overview.ai.offline || overview.ai.no_ai ? "neutral" : overview.ai.provider_kind === "none" ? "warning" : "success"}
                mono
                className="px-1.5 py-0 text-[10px]"
              >
                {overview.ai.offline || overview.ai.no_ai ? "offline/no-ai" : overview.ai.provider_kind}
              </Chip>
            </div>

            <form onSubmit={(e) => void handleSaveAi(e)} className="grid grid-cols-2 gap-2 text-[11px]">
              <select
                aria-label="Type de provider BYO-AI"
                value={aiKind}
                onChange={(e) => setAiKind(e.target.value as AiProviderKind)}
                className="at-input px-2 py-1"
              >
                <option value="none">Désactivé (local pur)</option>
                <option value="openai_compatible">OpenAI-compatible / OpenRouter / Ollama</option>
                <option value="anthropic">Anthropic</option>
                <option value="cli">CLI local (claude / codex / agy)</option>
              </select>
              {aiKind === "cli" ? (
                <input
                  aria-label="Binaire CLI BYO-AI"
                  value={aiCliBin}
                  onChange={(e) => setAiCliBin(e.target.value)}
                  placeholder="claude"
                  className="at-input font-mono-code px-2 py-1"
                />
              ) : (
                <input
                  aria-label="Modèle BYO-AI"
                  value={aiModel}
                  onChange={(e) => setAiModel(e.target.value)}
                  placeholder="gpt-4o-mini / claude-sonnet"
                  className="at-input font-mono-code px-2 py-1"
                />
              )}
              {aiKind !== "cli" && aiKind !== "none" && (
                <>
                  <input
                    aria-label="URL base BYO-AI"
                    value={aiBaseUrl}
                    onChange={(e) => setAiBaseUrl(e.target.value)}
                    placeholder="https://openrouter.ai/api/v1"
                    className="at-input px-2 py-1"
                  />
                  <input
                    aria-label="Variable env clé API"
                    value={aiKeyEnv}
                    onChange={(e) => setAiKeyEnv(e.target.value)}
                    placeholder="OPENAI_API_KEY"
                    className="at-input font-mono-code px-2 py-1"
                  />
                </>
              )}
              <div className="col-span-2 flex items-center justify-end gap-1.5">
                <Button variant="secondary" size="xs" type="button" disabled={aiTesting} onClick={() => void handleTestAi()}>
                  {aiTesting ? "Test…" : "Tester"}
                </Button>
                <Button variant="primary" size="xs" type="submit" disabled={aiSaving}>
                  {aiSaving ? "Enregistrement…" : "Enregistrer"}
                </Button>
              </div>
              {aiTestMsg && (
                <p
                  className="col-span-2 text-[11px]"
                  style={{ color: aiTestMsg.ok ? "var(--success-text)" : "var(--danger-text)" }}
                >
                  {aiTestMsg.text}
                </p>
              )}
            </form>
          </section>

          {/* 5. Trackers PM & Hub multi-agents */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Radio className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">
                  Trackers PM &amp; Hub Multi-Agents
                </h3>
              </div>
              <Chip tone={overview.hub.connected ? "success" : "neutral"} mono className="px-1.5 py-0 text-[10px]">
                Hub {overview.hub.connected ? `connecté (${overview.hub.active_leases.length} leases)` : "local-first"}
              </Chip>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {overview.trackers.map((tr) => (
                <Chip
                  key={tr.id}
                  tone={tr.live_write_available ? "success" : tr.token_configured ? "info" : "neutral"}
                  mono
                  className="px-2 py-0.5 text-[10px]"
                >
                  {tr.label} · {tr.token_configured ? "token OK" : tr.token_env_var}
                </Chip>
              ))}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]" style={{ color: "var(--text-med)" }}>
              <span>{overview.tracker_links_count} ticket(s) lié(s) au graphe</span>
              <div className="flex items-center gap-1.5">
                <Button variant="secondary" size="xs" onClick={() => setActiveTab("specs")}>
                  <ShieldCheck className="h-3 w-3" aria-hidden="true" />
                  <span>Gérer Trackers</span>
                </Button>
                <Button variant="secondary" size="xs" onClick={() => setActiveTab("canvas")}>
                  Ouvrir Radar Hub
                </Button>
              </div>
            </div>
          </section>

          {/* 6. MCP Server */}
          <section className="at-card space-y-3 rounded-[16px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Bot className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="font-display text-sm font-semibold">Serveur MCP (Agents IA)</h3>
              </div>
              <div className="flex items-center gap-1">
                <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                  {mcpMode === "propose"
                    ? `${overview.mcp.propose_tools_count} outils`
                    : `${overview.mcp.readonly_tools_count} outils`}
                </Chip>
                <select
                  aria-label="Mode serveur MCP"
                  value={mcpMode}
                  onChange={(e) => setMcpMode(e.target.value as "propose" | "read-only")}
                  className="at-input px-2 py-0.5 text-[10px]"
                >
                  <option value="propose">propose</option>
                  <option value="read-only">read-only</option>
                </select>
                <Button variant="secondary" size="xs" onClick={() => void copyText("mcp", mcpJson)}>
                  {copiedKey === "mcp" ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                  <span>Copier</span>
                </Button>
              </div>
            </div>

            <pre
              className="font-mono-code max-h-40 overflow-auto rounded-[10px] border p-2.5 text-[10px]"
              style={{
                backgroundColor: "var(--surface-s1)",
                borderColor: "var(--outline-low)",
                color: "var(--text-high)",
              }}
            >
              {mcpJson}
            </pre>
          </section>
        </div>
      )}
    </div>
  );
}
