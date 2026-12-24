import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  BookOpen,
  ClipboardCopy,
  Code2,
  Download,
  ExternalLink,
  FileCode2,
  GitMerge,
  Layers,
  ListChecks,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import {
  api,
  type TrackerProviderInfo,
  type TrackerSyncProviderId,
  type TrackerSyncResponse,
} from "../api/client";
import type {
  FeatureSlicePlan,
  TaskTier,
  TrackerTicketStatus,
} from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { SpecReadableView } from "./SpecReadableView";
import { Button, Chip, InfoNote, type Tone } from "./ui";

const TASK_TIER_META: Record<TaskTier, { label: string; tone: Tone }> = {
  tier1_scoped: { label: "Tier 1 Cadré", tone: "success" },
  tier2_multi_layer: { label: "Tier 2 Multi-couches", tone: "brand" },
  tier3_architecture: { label: "Tier 3 Architecture", tone: "warning" },
};

function inferZoneTaskTier(
  zone: string,
  riskTier: string,
  surfaces: Array<{ zone?: string; direct_object_refs?: string[] }>,
): TaskTier {
  const zoneSurfaces = surfaces.filter((s) => (s.zone || "général") === zone);
  const uniqueObjects = new Set<string>();
  for (const s of zoneSurfaces) {
    for (const ref of s.direct_object_refs ?? []) {
      uniqueObjects.add(ref);
    }
  }
  if (riskTier === "high" || uniqueObjects.size >= 6) {
    return "tier3_architecture";
  }
  if (zoneSurfaces.length <= 2 && uniqueObjects.size <= 2) {
    return "tier1_scoped";
  }
  return "tier2_multi_layer";
}

type SubView = "spec" | "roadmap" | "traceability";
type SpecDisplayMode = "readable" | "markdown";

const STATUS_OPTIONS: Array<{ value: TrackerTicketStatus; label: string; tone: Tone }> = [
  { value: "todo", label: "À faire", tone: "neutral" },
  { value: "in_progress", label: "En cours", tone: "brand" },
  { value: "done", label: "Terminé", tone: "success" },
  { value: "canceled", label: "Annulé", tone: "danger" },
];

const LAYER_OPTIONS = ["front", "back", "tests", "product"] as const;

const FALLBACK_TRACKER_PROVIDERS: Array<{ id: TrackerSyncProviderId; label: string }> = [
  { id: "linear", label: "Linear" },
  { id: "github", label: "GitHub Issues" },
  { id: "jira", label: "Jira" },
];

function safeExternalUrl(raw: string | undefined): string | null {
  if (!raw) {
    return null;
  }
  try {
    const parsed = new URL(raw.trim());
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed.href;
    }
  } catch {
    return null;
  }
  return null;
}

function downloadLocalFile(filename: string, content: string, mime: string) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export function SpecsExportView() {
  const compiledBundle = useStudioStore((s) => s.compiledBundle);
  const compileOnlyGaps = useStudioStore((s) => s.compileOnlyGaps);
  const fetchCompiledSpec = useStudioStore((s) => s.fetchCompiledSpec);
  const fetchIngestionPack = useStudioStore((s) => s.fetchIngestionPack);
  const exportLinearDryRun = useStudioStore((s) => s.exportLinearDryRun);
  const trackerLinks = useStudioStore((s) => s.trackerLinks);
  const createTrackerLink = useStudioStore((s) => s.createTrackerLink);
  const updateTrackerLink = useStudioStore((s) => s.updateTrackerLink);
  const deleteTrackerLink = useStudioStore((s) => s.deleteTrackerLink);
  const surfaces = useStudioStore((s) => s.surfaces);
  const featureReadiness = useStudioStore((s) => s.featureReadiness);
  const fetchFeatureContract = useStudioStore((s) => s.fetchFeatureContract);
  const personas = useStudioStore((s) => s.personas);
  const decisions = useStudioStore((s) => s.decisions);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const scenarios = useStudioStore((s) => s.scenarios);
  const statuses = useStudioStore((s) => s.statuses);
  const refreshGraph = useStudioStore((s) => s.refreshGraph);
  const setToast = useStudioStore((s) => s.setToast);

  const [subView, setSubView] = useState<SubView>("spec");
  const [specDisplayMode, setSpecDisplayMode] = useState<SpecDisplayMode>("readable");
  const [compiling, setCompiling] = useState(false);
  const [copyingPack, setCopyingPack] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [contractMetaByZone, setContractMetaByZone] = useState<
    Record<string, { contract_hash?: string; task_tier?: TaskTier }>
  >({});
  const [slicePlansByZone, setSlicePlansByZone] = useState<Record<string, FeatureSlicePlan>>({});
  const [sliceOpenByZone, setSliceOpenByZone] = useState<Record<string, boolean>>({});
  const [sliceLoadingZone, setSliceLoadingZone] = useState<string | null>(null);
  const [trackerProviders, setTrackerProviders] = useState<TrackerProviderInfo[]>([]);
  const [syncProvider, setSyncProvider] = useState<TrackerSyncProviderId>("linear");
  const [syncLoading, setSyncLoading] = useState(false);
  const [pullLoading, setPullLoading] = useState(false);
  const [syncResult, setSyncResult] = useState<TrackerSyncResponse | null>(null);
  const [syncError, setSyncError] = useState<string | null>(null);

  const activeProviderInfo = useMemo(
    () => trackerProviders.find((p) => p.id === syncProvider) ?? null,
    [trackerProviders, syncProvider],
  );

  useEffect(() => {
    let active = true;
    void api
      .fetchTrackerProviders()
      .then((items) => {
        if (active && Array.isArray(items) && items.length > 0) {
          setTrackerProviders(items);
        }
      })
      .catch(() => {
        // Optional endpoint when daemon is not running in unit tests.
      });
    return () => {
      active = false;
    };
  }, []);

  async function handleSyncTrackerDryRun(provider: TrackerSyncProviderId = syncProvider) {
    setSyncProvider(provider);
    setSyncLoading(true);
    setSyncError(null);
    try {
      const response = await api.syncTracker(provider, true);
      setSyncResult(response);
      setToast(
        `Plan dry-run ${provider} prêt (${response.plan.to_create.length} à créer, ${response.plan.to_update.length} à mettre à jour).`,
      );
    } catch (err) {
      setSyncError(
        err instanceof Error
          ? err.message
          : `Synchronisation dry-run ${provider} indisponible.`,
      );
    } finally {
      setSyncLoading(false);
    }
  }

  async function handleSyncTrackerLive(provider: TrackerSyncProviderId = syncProvider) {
    setSyncProvider(provider);
    setSyncLoading(true);
    setSyncError(null);
    try {
      const response = await api.syncTracker(provider, false);
      setSyncResult(response);
      if (response.live_executed) {
        await refreshGraph();
        const created = response.created_links?.length ?? response.plan.to_create.length;
        setToast(`Synchronisation live ${provider} effectuée (${created} ticket(s) lié(s)).`);
      } else {
        setToast(response.notice ?? `Écriture live ${provider} refusée.`);
      }
    } catch (err) {
      setSyncError(
        err instanceof Error ? err.message : `Synchronisation live ${provider} indisponible.`,
      );
    } finally {
      setSyncLoading(false);
    }
  }

  async function handlePullTracker(provider: TrackerSyncProviderId = syncProvider) {
    setSyncProvider(provider);
    setPullLoading(true);
    setSyncError(null);
    try {
      const response = await api.pullTrackerStatus(provider);
      if (response.live_executed) {
        await refreshGraph();
        setToast(
          `Statuts ${provider} tirés (${response.updated_count} mis à jour sur ${response.checked_count}).`,
        );
      } else {
        setToast(response.notice ?? `Pull live ${provider} refusé.`);
      }
    } catch (err) {
      setSyncError(err instanceof Error ? err.message : `Pull statuts ${provider} indisponible.`);
    } finally {
      setPullLoading(false);
    }
  }

  async function handleCopyZoneContract(zone: string) {
    const contract = await fetchFeatureContract(zone);
    if (!contract) {
      return;
    }
    setContractMetaByZone((prev) => ({
      ...prev,
      [zone]: {
        contract_hash: contract.contract_hash || undefined,
        task_tier: contract.task_tier || undefined,
      },
    }));
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(contract.markdown);
    }
    const hashSuffix = contract.contract_hash ? ` · #${contract.contract_hash.slice(0, 8)}` : "";
    setToast(
      `Contrat Feature « ${zone} » copié (${contract.estimated_tokens} tokens${hashSuffix}).`,
    );
  }

  async function handleToggleSlice(zone: string) {
    const currentlyOpen = Boolean(sliceOpenByZone[zone]);
    if (currentlyOpen) {
      setSliceOpenByZone((prev) => ({ ...prev, [zone]: false }));
      return;
    }
    setSliceOpenByZone((prev) => ({ ...prev, [zone]: true }));
    if (slicePlansByZone[zone]) {
      return;
    }
    setSliceLoadingZone(zone);
    try {
      const plan = await api.fetchSlicePlan(zone);
      setSlicePlansByZone((prev) => ({ ...prev, [zone]: plan }));
    } catch (err) {
      setToast(
        err instanceof Error ? err.message : `Impossible de calculer les vagues de « ${zone} ».`,
      );
      setSliceOpenByZone((prev) => ({ ...prev, [zone]: false }));
    } finally {
      setSliceLoadingZone((curr) => (curr === zone ? null : curr));
    }
  }

  const entityOptions = useMemo(
    () => [
      ...surfaces.map((s) => ({ id: s.id, label: `Surface · ${s.title}` })),
      ...decisions.map((d) => ({ id: d.id, label: `Décision · ${d.code} — ${d.title}` })),
      ...rules.map((r) => ({ id: r.id, label: `Règle · ${r.code} — ${r.title}` })),
      ...objects.map((o) => ({ id: o.id, label: `Objet · ${o.name}` })),
      ...scenarios.map((sc) => ({ id: sc.id, label: `Scénario · ${sc.code} — ${sc.title}` })),
    ],
    [surfaces, decisions, rules, objects, scenarios],
  );

  const entityLabelById = useMemo(() => {
    const map: Record<string, string> = {};
    for (const opt of entityOptions) {
      map[opt.id] = opt.label;
    }
    return map;
  }, [entityOptions]);

  const [linkEntityId, setLinkEntityId] = useState(() => entityOptions[0]?.id ?? "");
  const [linkTicketKey, setLinkTicketKey] = useState("");
  const [linkTitle, setLinkTitle] = useState("");
  const [linkLayer, setLinkLayer] = useState<string>("front");
  const [linkStatus, setLinkStatus] = useState<TrackerTicketStatus>("todo");
  const [linkUrl, setLinkUrl] = useState("");
  const [creatingLink, setCreatingLink] = useState(false);
  const [showAllTickets, setShowAllTickets] = useState(false);

  const effectiveEntityId = entityOptions.some((o) => o.id === linkEntityId)
    ? linkEntityId
    : (entityOptions[0]?.id ?? "");

  useEffect(() => {
    let active = true;
    setCompiling(true);
    void fetchCompiledSpec(compileOnlyGaps).finally(() => {
      if (active) {
        setCompiling(false);
      }
    });
    return () => {
      active = false;
    };
    // Initial mount compilation only; toggle & recompile call fetchCompiledSpec explicitly.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function handleToggleOnlyGaps(nextValue: boolean) {
    setCompiling(true);
    try {
      const res = await fetchCompiledSpec(nextValue);
      if (res) {
        setToast(
          nextValue
            ? `Mode delta actif (${res.tickets.length} ticket${res.tickets.length > 1 ? "s" : ""} restant${res.tickets.length > 1 ? "s" : ""}).`
            : `Spec complète compilée (${res.tickets.length} ticket${res.tickets.length > 1 ? "s" : ""}).`,
        );
      }
    } finally {
      setCompiling(false);
    }
  }

  async function handleRecompile() {
    setCompiling(true);
    try {
      const res = await fetchCompiledSpec(compileOnlyGaps);
      if (res) {
        setToast(`Bundle compilé (${res.tickets.length} ticket${res.tickets.length > 1 ? "s" : ""}).`);
      }
    } finally {
      setCompiling(false);
    }
  }

  async function handleCopyIngestionPack() {
    setCopyingPack(true);
    try {
      const pack = await fetchIngestionPack();
      if (!pack) {
        return;
      }
      const text = JSON.stringify(pack, null, 2);
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
      const tokens =
        typeof pack.estimated_tokens === "number" ? pack.estimated_tokens : 0;
      setToast(`Pack d'ingestion copié (${tokens} tokens).`);
    } finally {
      setCopyingPack(false);
    }
  }

  async function handleCopySpec() {
    if (!compiledBundle) {
      return;
    }
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(compiledBundle.spec_markdown);
    }
    setToast("SPEC.md copié dans le presse-papiers.");
  }

  function handleDownloadSpec() {
    if (!compiledBundle) {
      return;
    }
    downloadLocalFile("SPEC.md", compiledBundle.spec_markdown, "text/markdown;charset=utf-8");
    setToast("SPEC.md téléchargé.");
  }

  function handleDownloadRoadmap() {
    if (!compiledBundle) {
      return;
    }
    downloadLocalFile("ROADMAP.md", compiledBundle.roadmap_markdown, "text/markdown;charset=utf-8");
    setToast("ROADMAP.md téléchargé.");
  }

  async function handleExportLinear() {
    setExporting(true);
    try {
      const res = await exportLinearDryRun();
      if (res) {
        downloadLocalFile(
          "routeloom-linear-backlog.json",
          JSON.stringify(res.linear_json, null, 2),
          "application/json;charset=utf-8",
        );
      }
    } finally {
      setExporting(false);
    }
  }

  async function handleCreateLink(e: React.FormEvent) {
    e.preventDefault();
    if (!effectiveEntityId || !linkTicketKey.trim() || !linkTitle.trim()) {
      return;
    }
    setCreatingLink(true);
    try {
      const now = new Date().toISOString();
      await createTrackerLink({
        id: generateUlidId("trk"),
        entity_id: effectiveEntityId,
        provider: "linear",
        ticket_key: linkTicketKey.trim().toUpperCase(),
        title: linkTitle.trim(),
        url: linkUrl.trim() || undefined,
        layer: linkLayer,
        status: linkStatus,
        created_at: now,
        updated_at: now,
      });
      setLinkTicketKey("");
      setLinkTitle("");
      setLinkUrl("");
    } finally {
      setCreatingLink(false);
    }
  }

  const staleLinksCount = trackerLinks.filter(
    (link) => statuses[link.entity_id]?.state === "stale",
  ).length;

  return (
    <div className="flex h-full flex-col" style={{ backgroundColor: "var(--surface-s1)" }}>
      {/* Header Toolbar */}
      <div
        className="flex flex-wrap items-center justify-between gap-3 border-b px-4 py-2.5"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-med)",
        }}
      >
        <div className="at-switcher" role="group" aria-label="Sous-vues Specs et Export">
          <button
            type="button"
            aria-pressed={subView === "spec"}
            onClick={() => setSubView("spec")}
            className="at-switcher-item"
          >
            <FileCode2 className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Spec compilée (SPEC.md)</span>
          </button>
          <button
            type="button"
            aria-pressed={subView === "roadmap"}
            onClick={() => setSubView("roadmap")}
            className="at-switcher-item"
          >
            <ListChecks className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Roadmap &amp; Backlog</span>
            {compiledBundle && (
              <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {compiledBundle.tickets.length}
              </Chip>
            )}
          </button>
          <button
            type="button"
            aria-pressed={subView === "traceability"}
            onClick={() => setSubView("traceability")}
            className="at-switcher-item"
          >
            <span>Traçabilité Linear</span>
            {staleLinksCount > 0 && (
              <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {staleLinksCount}
              </Chip>
            )}
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <label
            className="inline-flex cursor-pointer items-center gap-2 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium"
            style={{
              backgroundColor: compileOnlyGaps ? "var(--brand-tint)" : "var(--surface-s1)",
              borderColor: compileOnlyGaps ? "var(--brand-border)" : "var(--outline-med)",
              color: compileOnlyGaps ? "var(--brand-text)" : "var(--text-high)",
            }}
          >
            <input
              type="checkbox"
              role="switch"
              aria-checked={compileOnlyGaps}
              checked={compileOnlyGaps}
              disabled={compiling}
              onChange={(e) => void handleToggleOnlyGaps(e.target.checked)}
            />
            <span>Delta uniquement (travail restant)</span>
            {compiledBundle && (
              <Chip
                tone={compileOnlyGaps ? "brand" : "neutral"}
                mono
                className="tabular-nums px-1.5 py-0 text-[10px]"
              >
                {compiledBundle.tickets.length}
              </Chip>
            )}
          </label>
          <Button
            variant="secondary"
            size="xs"
            disabled={copyingPack}
            onClick={() => void handleCopyIngestionPack()}
          >
            <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>
              {copyingPack
                ? "Copie..."
                : "Copier Pack d'ingestion (Agent/MCP)"}
            </span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={compiling}
            onClick={() => void handleRecompile()}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${compiling ? "animate-spin" : ""}`} aria-hidden="true" />
            <span>Recompiler</span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={!compiledBundle}
            onClick={() => void handleCopySpec()}
          >
            <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Copier SPEC.md</span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={!compiledBundle}
            onClick={handleDownloadSpec}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Télécharger SPEC.md</span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={!compiledBundle}
            onClick={handleDownloadRoadmap}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Télécharger ROADMAP.md</span>
          </Button>
          <Button
            variant="primary"
            size="xs"
            disabled={exporting}
            onClick={() => void handleExportLinear()}
          >
            <Download className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Exporter Backlog Linear (JSON)</span>
          </Button>
        </div>
      </div>

      {/* Main Content */}
      <div className="flex-1 overflow-y-auto p-6">
        {subView === "spec" && (
          <div className="mx-auto max-w-5xl space-y-5">
            <section
              aria-label="Synchronisation Multi-Trackers (dry-run)"
              className="at-card space-y-3 rounded-[14px] p-4"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <GitMerge
                    className="h-4 w-4"
                    style={{ color: "var(--text-med)" }}
                    aria-hidden="true"
                  />
                  <div>
                    <h2
                      className="font-display text-sm font-semibold"
                      style={{ color: "var(--text-high)" }}
                    >
                      Synchronisation Multi-Trackers (dry-run)
                    </h2>
                    <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                      Simule un export hors-ligne sans appel réseau vers Linear, GitHub Issues ou
                      Jira.
                    </p>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  {activeProviderInfo && (
                    <Chip tone="neutral" mono className="px-2 py-0 text-[10px]">
                      {activeProviderInfo.token_env_var}
                    </Chip>
                  )}
                  <Chip
                    tone={activeProviderInfo?.live_write_available ? "success" : "neutral"}
                    dot
                    className="px-2 py-0 text-[10px]"
                  >
                    {activeProviderInfo?.live_write_available
                      ? "Live prêt"
                      : "Local-first · 0 écriture live"}
                  </Chip>
                </div>
              </div>

              {activeProviderInfo?.notice && (
                <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                  {activeProviderInfo.notice}
                </p>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="at-switcher" role="group" aria-label="Choisir le tracker">
                  {(trackerProviders.length > 0
                    ? trackerProviders
                    : FALLBACK_TRACKER_PROVIDERS
                  ).map((provider) => (
                    <button
                      key={provider.id}
                      type="button"
                      aria-pressed={syncProvider === provider.id}
                      onClick={() => setSyncProvider(provider.id)}
                      className="at-switcher-item"
                    >
                      <span>{provider.label}</span>
                    </button>
                  ))}
                </div>

                <div className="flex flex-wrap items-center gap-1.5">
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={syncLoading || pullLoading}
                    onClick={() => void handleSyncTrackerDryRun(syncProvider)}
                  >
                    <RefreshCw
                      className={`h-3.5 w-3.5 ${syncLoading ? "animate-spin" : ""}`}
                      aria-hidden="true"
                    />
                    <span>
                      {syncLoading ? "Simulation..." : "Prévisualiser la sync (dry-run)"}
                    </span>
                  </Button>
                  <Button
                    variant="primary"
                    size="xs"
                    disabled={!activeProviderInfo?.live_write_available || syncLoading || pullLoading}
                    onClick={() => void handleSyncTrackerLive(syncProvider)}
                  >
                    <span>Synchroniser en live</span>
                  </Button>
                  <Button
                    variant="secondary"
                    size="xs"
                    disabled={!activeProviderInfo?.live_write_available || syncLoading || pullLoading}
                    onClick={() => void handlePullTracker(syncProvider)}
                  >
                    <span>{pullLoading ? "Pull..." : "Tirer les statuts (Pull)"}</span>
                  </Button>
                </div>
              </div>

              {syncError && (
                <InfoNote tone="warning" icon={<AlertTriangle className="h-4 w-4" />} title={syncError} />
              )}

              {syncResult && (
                <div className="space-y-2.5">
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex flex-wrap items-center gap-2">
                      <Chip tone="brand" mono className="tabular-nums px-2 py-0.5 text-[10px]">
                        {syncResult.plan.to_create.length} à créer
                      </Chip>
                      <Chip tone="info" mono className="tabular-nums px-2 py-0.5 text-[10px]">
                        {syncResult.plan.to_update.length} à mettre à jour
                      </Chip>
                      <Chip tone="neutral" mono className="px-2 py-0.5 text-[10px]">
                        {syncResult.plan.provider}
                      </Chip>
                    </div>
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => {
                        if (
                          typeof navigator !== "undefined" &&
                          navigator.clipboard?.writeText
                        ) {
                          void navigator.clipboard.writeText(syncResult.plan.markdown);
                        }
                        setToast(`Plan dry-run ${syncResult.plan.provider} copié.`);
                      }}
                    >
                      <ClipboardCopy className="h-3 w-3" aria-hidden="true" />
                      <span>Copier le plan MD</span>
                    </Button>
                  </div>

                  <InfoNote
                    tone={syncResult.live_refused ? "warning" : "info"}
                    icon={<AlertTriangle className="h-3.5 w-3.5" />}
                    title={
                      syncResult.notice ??
                      "Mode dry-run garanti : aucune écriture réseau effectuée vers le tracker externe."
                    }
                    className="py-2"
                  />

                  <pre
                    className="font-mono-code max-h-56 overflow-auto whitespace-pre-wrap rounded-[10px] border p-3 text-[11px]"
                    style={{
                      backgroundColor: "var(--surface-s1)",
                      borderColor: "var(--outline-low)",
                      color: "var(--text-high)",
                    }}
                  >
                    {syncResult.plan.markdown}
                  </pre>
                </div>
              )}
            </section>

            {featureReadiness.length > 0 && (
              <section
                aria-label="Contrats de Feature par zone"
                className="at-card space-y-3 rounded-[14px] p-4"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h2
                      className="font-display text-sm font-semibold"
                      style={{ color: "var(--text-high)" }}
                    >
                      Contrats de Feature par zone
                    </h2>
                    <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                      Export multi-surfaces autonome (intention, états, wireframes, règles et RLS)
                      prêt à coller dans un agent de code.
                    </p>
                  </div>
                  <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                    {featureReadiness.length} zone{featureReadiness.length > 1 ? "s" : ""}
                  </Chip>
                </div>

                <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                  {featureReadiness.map((item) => {
                    const tone: Tone =
                      item.readiness_score >= 80
                        ? "success"
                        : item.readiness_score >= 45
                          ? "warning"
                          : "danger";
                    const loadedMeta = contractMetaByZone[item.zone];
                    const effectiveTier =
                      loadedMeta?.task_tier ??
                      inferZoneTaskTier(item.zone, item.risk_tier, surfaces);
                    const tierMeta = TASK_TIER_META[effectiveTier] ?? TASK_TIER_META.tier2_multi_layer;
                    const sliceOpen = Boolean(sliceOpenByZone[item.zone]);
                    const slicePlan = slicePlansByZone[item.zone];
                    const isLoadingSlice = sliceLoadingZone === item.zone;

                    return (
                      <li
                        key={item.zone}
                        className="space-y-2.5 py-2.5 text-xs"
                        style={{ borderColor: "var(--outline-low)" }}
                      >
                        <div className="flex flex-wrap items-center justify-between gap-3">
                          <div className="min-w-0 space-y-1">
                            <div className="flex flex-wrap items-center gap-2">
                              <code
                                className="font-mono-code font-semibold"
                                style={{ color: "var(--text-high)" }}
                              >
                                {item.zone}
                              </code>
                              <Chip tone={tone} mono className="tabular-nums px-1.5 py-0 text-[10px]">
                                {item.readiness_score}%
                              </Chip>
                              <Chip tone={tierMeta.tone} className="px-1.5 py-0 text-[10px]">
                                {tierMeta.label}
                              </Chip>
                              {loadedMeta?.contract_hash && (
                                <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                                  #{loadedMeta.contract_hash.slice(0, 12)}
                                </Chip>
                              )}
                            </div>
                            <div
                              className="tabular-nums flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px]"
                              style={{ color: "var(--text-med)" }}
                            >
                              <span>
                                {item.surface_count} surface{item.surface_count > 1 ? "s" : ""}
                              </span>
                              <span>
                                {item.intent_covered}/{item.surface_count} intentions
                              </span>
                              <span>{item.states_covered_pct}% états</span>
                              <span>
                                {item.wireframe_count} wireframe{item.wireframe_count > 1 ? "s" : ""}
                              </span>
                            </div>
                          </div>
                          <div className="flex flex-wrap items-center gap-2">
                            <Button
                              variant={sliceOpen ? "primary" : "secondary"}
                              size="xs"
                              aria-expanded={sliceOpen}
                              disabled={isLoadingSlice}
                              onClick={() => void handleToggleSlice(item.zone)}
                            >
                              <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                              <span>
                                {isLoadingSlice ? "Calcul..." : "Vagues parallèles (Slice)"}
                              </span>
                            </Button>
                            <Button
                              variant="secondary"
                              size="xs"
                              onClick={() => void handleCopyZoneContract(item.zone)}
                            >
                              <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
                              <span>Copier Contrat Feature</span>
                            </Button>
                          </div>
                        </div>

                        {sliceOpen && (
                          <div
                            className="space-y-2 rounded-[10px] border p-3"
                            style={{
                              backgroundColor: "var(--surface-s1)",
                              borderColor: "var(--outline-low)",
                            }}
                          >
                            {isLoadingSlice && !slicePlan ? (
                              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                                Analyse des dépendances et objets partagés...
                              </p>
                            ) : slicePlan ? (
                              <>
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                  <div className="flex flex-wrap items-center gap-2">
                                    <span
                                      className="text-[11px] font-semibold"
                                      style={{ color: "var(--text-high)" }}
                                    >
                                      Plan de vagues — {slicePlan.zone}
                                    </span>
                                    <Chip
                                      tone="neutral"
                                      mono
                                      className="tabular-nums px-1.5 py-0 text-[10px]"
                                    >
                                      {slicePlan.waves.length} vague
                                      {slicePlan.waves.length > 1 ? "s" : ""} ·{" "}
                                      {slicePlan.total_surfaces} surface
                                      {slicePlan.total_surfaces > 1 ? "s" : ""}
                                    </Chip>
                                  </div>
                                  <Button
                                    variant="ghost"
                                    size="xs"
                                    onClick={() => {
                                      if (
                                        typeof navigator !== "undefined" &&
                                        navigator.clipboard?.writeText
                                      ) {
                                        void navigator.clipboard.writeText(slicePlan.markdown);
                                      }
                                      setToast(`Plan Slice « ${slicePlan.zone} » copié.`);
                                    }}
                                  >
                                    <ClipboardCopy className="h-3 w-3" aria-hidden="true" />
                                    <span>Copier MD</span>
                                  </Button>
                                </div>

                                {slicePlan.waves.length === 0 ? (
                                  <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                                    Aucune surface active à découper dans cette zone.
                                  </p>
                                ) : (
                                  <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                                    {slicePlan.waves.map((wave) => {
                                      const displayIndex =
                                        slicePlan.waves[0]?.wave_index === 0
                                          ? wave.wave_index + 1
                                          : wave.wave_index;
                                      const labels =
                                        wave.titles.length > 0 ? wave.titles : wave.surface_ids;
                                      return (
                                        <div
                                          key={wave.wave_index}
                                          className="space-y-1.5 rounded-[8px] border p-2.5"
                                          style={{
                                            backgroundColor: "var(--surface-s0)",
                                            borderColor: "var(--outline-low)",
                                          }}
                                        >
                                          <div className="flex flex-wrap items-center justify-between gap-1.5">
                                            <span
                                              className="text-[11px] font-semibold"
                                              style={{ color: "var(--text-high)" }}
                                            >
                                              Vague {displayIndex}
                                            </span>
                                            <Chip
                                              tone={wave.parallel_safe ? "success" : "warning"}
                                              className="px-1.5 py-0 text-[10px]"
                                            >
                                              {wave.parallel_safe
                                                ? "Parallèle OK"
                                                : "Séquentiel requis"}
                                            </Chip>
                                          </div>
                                          <div className="flex flex-wrap gap-1">
                                            {labels.map((label, idx) => (
                                              <Chip
                                                key={`${wave.surface_ids[idx] ?? label}-${idx}`}
                                                tone="brand"
                                                className="px-1.5 py-0 text-[10px]"
                                              >
                                                {label}
                                              </Chip>
                                            ))}
                                          </div>
                                          {wave.shared_objects.length > 0 && (
                                            <div
                                              className="flex flex-wrap items-center gap-1 text-[10px]"
                                              style={{ color: "var(--text-low)" }}
                                            >
                                              <span>Objets partagés :</span>
                                              {wave.shared_objects.map((obj) => (
                                                <Chip
                                                  key={obj}
                                                  tone="neutral"
                                                  mono
                                                  className="px-1 py-0 text-[10px]"
                                                >
                                                  {obj}
                                                </Chip>
                                              ))}
                                            </div>
                                          )}
                                          {wave.rationale && (
                                            <p
                                              className="text-[10px] leading-snug"
                                              style={{ color: "var(--text-med)" }}
                                            >
                                              {wave.rationale}
                                            </p>
                                          )}
                                        </div>
                                      );
                                    })}
                                  </div>
                                )}
                              </>
                            ) : null}
                          </div>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}

            {compiledBundle ? (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
                      {compiledBundle.project_name}
                    </h1>
                    <Chip tone="brand" mono className="tabular-nums">
                      {compiledBundle.tickets.length} ticket
                      {compiledBundle.tickets.length > 1 ? "s" : ""}
                    </Chip>
                    <Chip
                      tone={
                        compiledBundle.diagnostic_summary.error_count > 0
                          ? "danger"
                          : compiledBundle.diagnostic_summary.warning_count > 0
                            ? "warning"
                            : "success"
                      }
                      mono
                      className="tabular-nums"
                    >
                      {compiledBundle.diagnostic_summary.error_count} err ·{" "}
                      {compiledBundle.diagnostic_summary.warning_count} warn
                    </Chip>
                  </div>

                  <div className="at-switcher" role="group" aria-label="Mode d'affichage SPEC.md">
                    <button
                      type="button"
                      aria-pressed={specDisplayMode === "readable"}
                      onClick={() => setSpecDisplayMode("readable")}
                      className="at-switcher-item"
                    >
                      <BookOpen className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>Vue lisible</span>
                    </button>
                    <button
                      type="button"
                      aria-pressed={specDisplayMode === "markdown"}
                      onClick={() => setSpecDisplayMode("markdown")}
                      className="at-switcher-item"
                    >
                      <Code2 className="h-3.5 w-3.5" aria-hidden="true" />
                      <span>Markdown brut</span>
                    </button>
                  </div>
                </div>

                {specDisplayMode === "readable" ? (
                  <SpecReadableView
                    bundle={compiledBundle}
                    personas={personas}
                    objects={objects}
                    rules={rules}
                    decisions={decisions}
                    surfaces={surfaces}
                    scenarios={scenarios}
                    onlyGaps={compileOnlyGaps}
                  />
                ) : (
                  <div className="at-card overflow-hidden rounded-[14px]">
                    <pre
                      className="font-mono-code overflow-x-auto p-5 text-xs leading-relaxed whitespace-pre-wrap"
                      style={{ color: "var(--text-high)" }}
                    >
                      {compiledBundle.spec_markdown}
                    </pre>
                  </div>
                )}
              </>
            ) : (
              <InfoNote tone="info" title={compiling ? "Compilation en cours..." : "Aucun bundle compilé"}>
                <p className="text-xs" style={{ color: "var(--text-med)" }}>
                  Cliquez sur Recompiler pour générer SPEC.md, ROADMAP.md et le backlog local.
                </p>
              </InfoNote>
            )}
          </div>
        )}

        {subView === "roadmap" && (
          <div className="mx-auto max-w-5xl space-y-6">
            <div>
              <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
                Backlog synthétisé ({compiledBundle?.tickets.length ?? 0})
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Tickets générés de manière déterministe hors-ligne à partir du graphe produit.
              </p>
            </div>

            {compiledBundle && compiledBundle.tickets.length > 0 ? (
              <>
                <ul className="grid grid-cols-1 gap-3 md:grid-cols-2">
                  {(showAllTickets
                    ? compiledBundle.tickets
                    : compiledBundle.tickets.slice(0, 30)
                  ).map((ticket) => (
                    <li key={ticket.code} className="at-card flex flex-col gap-2 p-4">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-1.5">
                          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                            {ticket.code}
                          </Chip>
                          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                            {ticket.layer}
                          </Chip>
                        </div>
                        <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                          {ticket.priority}
                        </Chip>
                      </div>
                      <h2 className="text-sm font-semibold" style={{ color: "var(--text-high)" }}>
                        {ticket.title}
                      </h2>
                      <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
                        {ticket.description}
                      </p>
                      {ticket.labels.length > 0 && (
                        <div className="flex flex-wrap gap-1 pt-1">
                          {ticket.labels.map((label) => (
                            <Chip key={label} tone="neutral" className="px-1.5 py-0 text-[10px]">
                              {label}
                            </Chip>
                          ))}
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
                {compiledBundle.tickets.length > 30 && (
                  <div className="flex items-center justify-between pt-2">
                    <span className="tabular-nums text-xs" style={{ color: "var(--text-low)" }}>
                      Affichage de {showAllTickets ? compiledBundle.tickets.length : 30} sur{" "}
                      {compiledBundle.tickets.length}
                    </span>
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => setShowAllTickets((prev) => !prev)}
                    >
                      {showAllTickets
                        ? "Réduire (30)"
                        : `Afficher tout (${compiledBundle.tickets.length})`}
                    </Button>
                  </div>
                )}
              </>
            ) : (
              <InfoNote tone="info" title="Aucun ticket généré">
                <p className="text-xs" style={{ color: "var(--text-med)" }}>
                  Ajoutez des Surfaces, Décisions ou Règles puis recompilez.
                </p>
              </InfoNote>
            )}

            {compiledBundle?.roadmap_markdown && (
              <div className="space-y-2">
                <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
                  ROADMAP.md
                </h2>
                <div className="at-card overflow-hidden rounded-[14px]">
                  <pre
                    className="font-mono-code overflow-x-auto p-5 text-xs leading-relaxed whitespace-pre-wrap"
                    style={{ color: "var(--text-high)" }}
                  >
                    {compiledBundle.roadmap_markdown}
                  </pre>
                </div>
              </div>
            )}
          </div>
        )}

        {subView === "traceability" && (
          <div className="mx-auto max-w-4xl space-y-6">
            <div>
              <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
                Traçabilité Linear
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Reliez vos entités produit aux tickets externes pour détecter immédiatement les
                évolutions suggérées lorsqu&apos;une entité devient obsolète.
              </p>
            </div>

            <form
              onSubmit={(e) => void handleCreateLink(e)}
              className="at-card grid grid-cols-1 gap-3 p-4 sm:grid-cols-2"
            >
              <div className="sm:col-span-2">
                <label htmlFor="trk-entity" className="block text-xs font-medium">
                  Entité RouteLoom
                </label>
                <select
                  id="trk-entity"
                  required
                  value={effectiveEntityId}
                  onChange={(e) => setLinkEntityId(e.target.value)}
                  className="at-input mt-1 w-full px-3 py-2 text-xs"
                >
                  {entityOptions.map((opt) => (
                    <option key={opt.id} value={opt.id}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor="trk-key" className="block text-xs font-medium">
                  Clé ticket
                </label>
                <input
                  id="trk-key"
                  required
                  value={linkTicketKey}
                  onChange={(e) => setLinkTicketKey(e.target.value)}
                  placeholder="ENG-142"
                  className="at-input font-mono-code mt-1 w-full px-3 py-2 text-xs"
                />
              </div>
              <div>
                <label htmlFor="trk-title" className="block text-xs font-medium">
                  Titre du ticket
                </label>
                <input
                  id="trk-title"
                  required
                  value={linkTitle}
                  onChange={(e) => setLinkTitle(e.target.value)}
                  placeholder="Implémenter l'état vide des devis"
                  className="at-input mt-1 w-full px-3 py-2 text-xs"
                />
              </div>
              <div>
                <label htmlFor="trk-layer" className="block text-xs font-medium">
                  Couche
                </label>
                <select
                  id="trk-layer"
                  value={linkLayer}
                  onChange={(e) => setLinkLayer(e.target.value)}
                  className="at-input mt-1 w-full px-3 py-2 text-xs"
                >
                  {LAYER_OPTIONS.map((layer) => (
                    <option key={layer} value={layer}>
                      {layer}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label htmlFor="trk-status" className="block text-xs font-medium">
                  Statut
                </label>
                <select
                  id="trk-status"
                  value={linkStatus}
                  onChange={(e) => setLinkStatus(e.target.value as TrackerTicketStatus)}
                  className="at-input mt-1 w-full px-3 py-2 text-xs"
                >
                  {STATUS_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <div className="sm:col-span-2">
                <label htmlFor="trk-url" className="block text-xs font-medium">
                  URL (optionnel)
                </label>
                <input
                  id="trk-url"
                  type="url"
                  value={linkUrl}
                  onChange={(e) => setLinkUrl(e.target.value)}
                  placeholder="https://linear.app/team/issue/ENG-142"
                  className="at-input font-mono-code mt-1 w-full px-3 py-2 text-xs"
                />
              </div>
              <div className="flex justify-end sm:col-span-2">
                <Button
                  type="submit"
                  variant="primary"
                  size="sm"
                  disabled={creatingLink || !effectiveEntityId}
                >
                  <Plus className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Ajouter le lien</span>
                </Button>
              </div>
            </form>

            {trackerLinks.length === 0 ? (
              <InfoNote tone="info" title="Aucun lien de traçabilité">
                <p className="text-xs" style={{ color: "var(--text-med)" }}>
                  Ajoutez un premier ticket Linear ci-dessus pour suivre la dérive entre specs et
                  backlog.
                </p>
              </InfoNote>
            ) : (
              <ul className="space-y-2.5">
                {trackerLinks.map((link) => {
                  const isStale = statuses[link.entity_id]?.state === "stale";
                  return (
                    <li
                      key={link.id}
                      className="at-card flex flex-wrap items-center justify-between gap-3 p-4"
                      style={{
                        borderColor: isStale ? "var(--warning-border)" : "var(--outline-med)",
                      }}
                    >
                      <div className="min-w-0 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                            {link.ticket_key}
                          </Chip>
                          <span className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                            {link.title}
                          </span>
                          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                            {link.layer}
                          </Chip>
                          {isStale && (
                            <Chip tone="warning" dot className="px-1.5 py-0 text-[10px]">
                              <AlertTriangle className="h-3 w-3" aria-hidden="true" />
                              <span>Ticket d&apos;évolution suggéré</span>
                            </Chip>
                          )}
                        </div>
                        <div className="text-[11px]" style={{ color: "var(--text-med)" }}>
                          {entityLabelById[link.entity_id] ?? link.entity_id}
                        </div>
                      </div>

                      <div className="flex items-center gap-2">
                        <select
                          aria-label={`Statut du ticket ${link.ticket_key}`}
                          value={link.status}
                          onChange={(e) =>
                            void updateTrackerLink({
                              ...link,
                              status: e.target.value as TrackerTicketStatus,
                            })
                          }
                          className="at-input px-2 py-1 text-xs"
                        >
                          {STATUS_OPTIONS.map((opt) => (
                            <option key={opt.value} value={opt.value}>
                              {opt.label}
                            </option>
                          ))}
                        </select>
                        {(() => {
                          const href = safeExternalUrl(link.url);
                          if (!href) {
                            return null;
                          }
                          return (
                            <a
                              href={href}
                              target="_blank"
                              rel="noopener noreferrer"
                              className="at-btn at-btn-xs at-btn-ghost"
                              aria-label={`Ouvrir ${link.ticket_key}`}
                            >
                              <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                            </a>
                          );
                        })()}
                        <Button
                          variant="ghost"
                          size="xs"
                          aria-label={`Supprimer le lien ${link.ticket_key}`}
                          onClick={() => void deleteTrackerLink(link.id)}
                          className="h-7 w-7 p-0"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </Button>
                      </div>
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
