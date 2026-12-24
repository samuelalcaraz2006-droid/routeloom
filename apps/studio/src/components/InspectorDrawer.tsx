import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  ClipboardCopy,
  LayoutGrid,
  Link2,
  MonitorSmartphone,
  Plus,
  Save,
  Trash2,
  X,
} from "lucide-react";
import { api } from "../api/client";
import { ARCHETYPE_OPTIONS, FIDELITY_OPTIONS } from "../data/wireframeCatalog";
import type {
  EdgeKind,
  Fidelity,
  StateCoverage,
  SurfaceArchetype,
  SurfaceStateKey,
  SurfaceStatus,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { SURFACE_STATES } from "./SurfaceNode";
import { Button, Chip, InfoNote, PedagogyTip, SocraticGuardDialog, type Tone } from "./ui";

const COVERAGE_OPTIONS: StateCoverage[] = ["missing", "draft", "covered", "na"];

const STATUS_OPTIONS: Array<{ value: SurfaceStatus; label: string }> = [
  { value: "ghost", label: "Fantôme (ghost)" },
  { value: "sandbox", label: "Sandbox (0 blocage CI)" },
  { value: "existing", label: "Active (existing)" },
  { value: "deprecated", label: "Dépréciée (deprecated)" },
];

const SIGNAL_SOURCE_OPTIONS = [
  { value: "support", label: "Support" },
  { value: "analytics", label: "Analytics" },
  { value: "feedback", label: "Feedback" },
] as const;

const SIGNAL_SEVERITY_OPTIONS = [
  { value: "low", label: "Faible" },
  { value: "medium", label: "Moyenne" },
  { value: "high", label: "Haute" },
  { value: "critical", label: "Critique" },
] as const;

function generateSignalId(): string {
  const random = Math.random().toString(36).slice(2, 10);
  return `sig_${Date.now().toString(36)}${random}`;
}

function terrainSeverityTone(severity: string): Tone {
  const normalized = severity.toLowerCase();
  if (normalized === "critical" || normalized === "high" || normalized === "error") {
    return "danger";
  }
  if (normalized === "medium" || normalized === "warning" || normalized === "warn") {
    return "warning";
  }
  return "info";
}

function coverageDotColor(coverage: StateCoverage): string {
  switch (coverage) {
    case "covered":
      return "var(--p-success-500)";
    case "draft":
      return "var(--p-brand-500)";
    case "na":
      return "var(--text-low)";
    case "missing":
      return "var(--warning-dot)";
  }
}

function InlineCodeText({ text }: { text: string }) {
  const parts = text.split(/(`[^`]+`)/g);
  return (
    <>
      {parts.map((part, idx): ReactNode => {
        if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
          return (
            <code
              key={idx}
              className="font-mono-code rounded-[5px] border px-1 py-0.5 text-[11px]"
              style={{
                backgroundColor: "var(--surface-s2)",
                borderColor: "var(--outline-low)",
                color: "var(--text-high)",
              }}
            >
              {part.slice(1, -1)}
            </code>
          );
        }
        return <span key={idx}>{part}</span>;
      })}
    </>
  );
}

export function InspectorDrawer() {
  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const selectedId = useStudioStore((s) => s.selectedId);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const parityReports = useStudioStore((s) => s.parityReports);
  const trackerLinks = useStudioStore((s) => s.trackerLinks);
  const statuses = useStudioStore((s) => s.statuses);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const deleteSurface = useStudioStore((s) => s.deleteSurface);
  const reconcileSurface = useStudioStore((s) => s.reconcileSurface);
  const openWireframeForSurface = useStudioStore((s) => s.openWireframeForSurface);
  const openRule = useStudioStore((s) => s.openRule);
  const openObject = useStudioStore((s) => s.openObject);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const refreshGraph = useStudioStore((s) => s.refreshGraph);
  const setToast = useStudioStore((s) => s.setToast);

  const [selectedDecisionId, setSelectedDecisionId] = useState("");
  const [showInheritedObjects, setShowInheritedObjects] = useState(false);

  const surface = selectedId ? surfaces.find((s) => s.id === selectedId) : undefined;
  const decision = selectedId ? decisions.find((d) => d.id === selectedId) : undefined;

  const [draftTitle, setDraftTitle] = useState("");
  const [draftSummary, setDraftSummary] = useState("");
  const [draftZone, setDraftZone] = useState("");
  const [newEdgeTarget, setNewEdgeTarget] = useState("");
  const [newEdgeTrigger, setNewEdgeTrigger] = useState("");
  const [newEdgeKind, setNewEdgeKind] = useState<EdgeKind>("navigation");
  const [signalFormOpen, setSignalFormOpen] = useState(false);
  const [newSignalSource, setNewSignalSource] = useState<"support" | "analytics" | "feedback">("support");
  const [newSignalSeverity, setNewSignalSeverity] = useState("medium");
  const [newSignalSummary, setNewSignalSummary] = useState("");
  const [newSignalCount, setNewSignalCount] = useState(1);
  const [submittingSignal, setSubmittingSignal] = useState(false);
  const [probeUrl, setProbeUrl] = useState("http://127.0.0.1:3000/");
  const [runningProbe, setRunningProbe] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [guardDeleteOpen, setGuardDeleteOpen] = useState(false);

  useEffect(() => {
    setDraftTitle(surface?.title ?? "");
    setDraftSummary(surface?.summary ?? "");
    setDraftZone(surface?.zone ?? "");
    const rawRoute = surface?.code_binding?.route_pattern?.trim() ?? "/";
    const normalizedRoute = rawRoute.startsWith("/") ? rawRoute : `/${rawRoute}`;
    setProbeUrl(`http://127.0.0.1:3000${normalizedRoute}`);
    setRunningProbe(false);
    setNewEdgeTarget("");
    setNewEdgeTrigger("");
    setSignalFormOpen(false);
    setNewSignalSummary("");
    setNewSignalCount(1);
    setConfirmDelete(false);
    setGuardDeleteOpen(false);
  }, [
    surface?.id,
    surface?.title,
    surface?.summary,
    surface?.zone,
    surface?.code_binding?.route_pattern,
  ]);

  const availableZones = useMemo(() => {
    const set = new Set<string>();
    for (const s of surfaces) {
      if (s.zone?.trim()) {
        set.add(s.zone.trim());
      }
    }
    return Array.from(set).sort((a, b) => a.localeCompare(b, "fr"));
  }, [surfaces]);

  if (!inspectorOpen || !selectedId) {
    return null;
  }

  const stale = statuses[selectedId];
  const isStale = stale?.state === "stale";

  if (!surface && !decision) {
    return null;
  }

  const metaDirty = Boolean(
    surface &&
      (draftTitle.trim() !== surface.title ||
        draftSummary.trim() !== surface.summary.trim() ||
        draftZone.trim() !== (surface.zone ?? "").trim()),
  );

  async function handleSaveMeta() {
    if (!surface || !draftTitle.trim()) {
      return;
    }
    await updateSurface({
      ...surface,
      title: draftTitle.trim(),
      summary: draftSummary.trim(),
      zone: draftZone.trim() ? draftZone.trim() : undefined,
    });
  }

  async function handleAddEdge() {
    if (!surface || !newEdgeTarget) {
      return;
    }
    const nextEdge = {
      target_id: newEdgeTarget,
      kind: newEdgeKind,
      trigger: newEdgeTrigger.trim() || undefined,
    };
    await updateSurface({
      ...surface,
      edges: [...surface.edges, nextEdge],
    });
    setNewEdgeTarget("");
    setNewEdgeTrigger("");
  }

  async function handleAddSignal(e: React.FormEvent) {
    e.preventDefault();
    if (!surface || !newSignalSummary.trim()) {
      return;
    }
    setSubmittingSignal(true);
    try {
      await api.addSurfaceSignal(surface.id, {
        id: generateSignalId(),
        source: newSignalSource,
        severity: newSignalSeverity,
        summary: newSignalSummary.trim(),
        count: Math.max(1, Number.isFinite(newSignalCount) ? newSignalCount : 1),
      });
      await refreshGraph();
      setNewSignalSummary("");
      setNewSignalCount(1);
      setSignalFormOpen(false);
      setToast("Signal utilisateur ajouté.");
    } catch (err) {
      setToast(
        err instanceof Error ? err.message : "Impossible d'ajouter le signal utilisateur.",
      );
    } finally {
      setSubmittingSignal(false);
    }
  }

  async function handleRunLiveProbe() {
    if (!surface || !probeUrl.trim()) {
      return;
    }
    setRunningProbe(true);
    try {
      const report = await api.runLiveDomProbe(surface.id, probeUrl.trim());
      await refreshGraph();
      setToast(
        `Sonde DOM terminée : ${report.findings.length} constat(s) (${report.duration_ms} ms).`,
      );
    } catch (err) {
      setToast(
        err instanceof Error ? err.message : "Échec de la sonde DOM live.",
      );
    } finally {
      setRunningProbe(false);
    }
  }

  async function handleRemoveEdge(indexToRemove: number) {
    if (!surface) {
      return;
    }
    await updateSurface({
      ...surface,
      edges: surface.edges.filter((_, idx) => idx !== indexToRemove),
    });
  }

  async function handleStateChange(key: SurfaceStateKey, value: StateCoverage) {
    if (!surface) {
      return;
    }
    await updateSurface({
      ...surface,
      states: { ...surface.states, [key]: value },
    });
  }

  const linkedRules = surface
    ? rules.filter((r) => r.surface_ids.includes(surface.id))
    : [];

  const directObjectSet = new Set(surface?.direct_object_refs ?? []);
  const hasDirectDistinction = directObjectSet.size > 0;
  const linkedObjects = surface
    ? (surface.object_refs ?? []).map((objId) => ({
        id: objId,
        isDirect: !hasDirectDistinction || directObjectSet.has(objId),
        object: objects.find((o) => o.id === objId) ?? null,
      }))
    : [];
  const directLinkedObjects = linkedObjects.filter((item) => item.isDirect);
  const inheritedLinkedObjects = linkedObjects.filter((item) => !item.isDirect);

  const surfaceParityReport = surface
    ? parityReports.find((r) => r.replacement_id === surface.id) ?? null
    : null;
  const otherSurfaces = surface
    ? surfaces.filter((s) => s.id !== surface.id && s.status !== "deprecated")
    : [];

  const linkedTickets = surface
    ? trackerLinks.filter((t) => t.entity_id === surface.id)
    : [];

  const linkedDecisions = surface
    ? Object.entries(surface.validated_refs)
        .map(([refId, rev]) => {
          const dec = decisions.find((d) => d.id === refId);
          return dec ? { decision: dec, validatedRev: rev } : null;
        })
        .filter((item): item is NonNullable<typeof item> => item !== null)
    : [];

  const availableDecisions = surface
    ? decisions.filter(
        (d) => d.status === "active" && !(d.id in surface.validated_refs),
      )
    : [];

  const effectiveSelectedDecisionId = availableDecisions.some(
    (d) => d.id === selectedDecisionId,
  )
    ? selectedDecisionId
    : (availableDecisions[0]?.id ?? "");

  async function handleLinkDecision() {
    if (!surface || !effectiveSelectedDecisionId) {
      return;
    }
    const target = availableDecisions.find((d) => d.id === effectiveSelectedDecisionId);
    if (!target) {
      return;
    }
    await updateSurface({
      ...surface,
      validated_refs: {
        ...surface.validated_refs,
        [target.id]: target.rev_hash,
      },
    });
    setSelectedDecisionId("");
  }

  async function handleUnlinkDecision(decisionId: string) {
    if (!surface) {
      return;
    }
    const nextRefs = { ...surface.validated_refs };
    delete nextRefs[decisionId];
    await updateSurface({
      ...surface,
      validated_refs: nextRefs,
    });
  }

  return (
    <aside
      aria-label="Inspecteur d'élément"
      className="flex h-full w-84 shrink-0 flex-col border-l"
      style={{
        backgroundColor: "var(--surface-s0)",
        borderColor: "var(--outline-med)",
        boxShadow: "var(--shadow-e3)",
      }}
    >
      <div
        className="flex h-13 shrink-0 items-center justify-between gap-2 border-b px-4"
        style={{ borderColor: "var(--outline-low)" }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <Chip tone={surface ? "brand" : "info"} className="px-1.5 py-0 text-[10px]">
            {surface ? "Surface" : "Décision"}
          </Chip>
          <span className="truncate text-xs font-semibold">
            {surface ? surface.title : decision?.code}
          </span>
        </div>
        <Button
          variant="ghost"
          size="xs"
          onClick={() => setInspectorOpen(false)}
          aria-label="Fermer l'inspecteur"
          className="h-8 w-8 p-0"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </Button>
      </div>

      <div className="flex-1 space-y-5 overflow-y-auto p-4 text-xs">
        {isStale && (
          <InfoNote
            tone="warning"
            icon={<AlertTriangle className="h-3.5 w-3.5" />}
            title={
              <span className="tabular-nums">
                À réconcilier ({stale.reasons.length})
              </span>
            }
          >
            {surface && (
              <Button
                variant="warning"
                size="xs"
                onClick={() => void reconcileSurface(surface.id)}
              >
                <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Réconcilier</span>
              </Button>
            )}
          </InfoNote>
        )}

        {surface && (
          <>
            <div>
              <p
                className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                Route
              </p>
              <code
                className="font-mono-code mt-1.5 block rounded-[8px] border px-2.5 py-1.5 text-[11px]"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-high)",
                }}
              >
                {surface.code_binding?.route_pattern ?? "Non liée au code"}
              </code>
              {(surface.zone?.trim() || surface.external_entry) && (
                <div className="mt-2 flex flex-wrap items-center gap-1.5">
                  {surface.zone?.trim() && (
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      Zone : {surface.zone.trim()}
                    </Chip>
                  )}
                  {surface.external_entry && (
                    <Chip tone="info" dot className="px-1.5 py-0 text-[10px]">
                      Entrée externe
                    </Chip>
                  )}
                </div>
              )}
            </div>

            <div className="space-y-2.5">
              <div>
                <label
                  htmlFor="inspector-title"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Titre
                </label>
                <input
                  id="inspector-title"
                  type="text"
                  value={draftTitle}
                  onChange={(e) => setDraftTitle(e.target.value)}
                  className="at-input mt-1 w-full px-2.5 py-1.5 text-xs font-medium"
                />
              </div>

              <div>
                <label
                  htmlFor="inspector-zone"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Zone
                </label>
                <input
                  id="inspector-zone"
                  type="text"
                  list="inspector-zone-options"
                  value={draftZone}
                  onChange={(e) => setDraftZone(e.target.value)}
                  placeholder="ex. app, app/v2, auth"
                  className="at-input font-mono-code mt-1 w-full px-2.5 py-1.5 text-xs"
                />
                <datalist id="inspector-zone-options">
                  {availableZones.map((z) => (
                    <option key={z} value={z} />
                  ))}
                </datalist>
              </div>

              <div>
                <label
                  htmlFor="inspector-summary"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Intention
                </label>
                <textarea
                  id="inspector-summary"
                  rows={3}
                  value={draftSummary}
                  onChange={(e) => setDraftSummary(e.target.value)}
                  placeholder="À quoi sert cette page pour l'utilisateur humain ?"
                  className="at-input mt-1 w-full px-2.5 py-1.5 text-xs leading-relaxed"
                />
                {surface.summary && surface.summary.startsWith("Discovered route") && (
                  <p className="mt-1 text-[10px]" style={{ color: "var(--warning-text)" }}>
                    Résumé auto-généré — remplacez-le par l&apos;intention métier.
                  </p>
                )}
              </div>

              {metaDirty && (
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="primary"
                    size="xs"
                    disabled={!draftTitle.trim()}
                    onClick={() => void handleSaveMeta()}
                    className="flex-1"
                  >
                    <Save className="h-3 w-3" aria-hidden="true" />
                    <span>Enregistrer les modifications</span>
                  </Button>
                  <Button
                    variant="ghost"
                    size="xs"
                    onClick={() => {
                      setDraftTitle(surface.title);
                      setDraftSummary(surface.summary);
                      setDraftZone(surface.zone ?? "");
                    }}
                  >
                    Annuler
                  </Button>
                </div>
              )}
              {surface.summary && !metaDirty && surface.summary.includes("`") && (
                <p className="text-[11px] leading-relaxed" style={{ color: "var(--text-med)" }}>
                  <InlineCodeText text={surface.summary} />
                </p>
              )}
            </div>

            <div className="space-y-2">
              <div>
                <label
                  htmlFor="inspector-status"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Statut
                </label>
                <select
                  id="inspector-status"
                  value={surface.status}
                  onChange={(e) =>
                    void updateSurface({
                      ...surface,
                      status: e.target.value as SurfaceStatus,
                    })
                  }
                  className="at-input mt-1.5 w-full px-2 py-1.5 text-xs"
                >
                  {STATUS_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <PedagogyTip topic="sandbox" />
            </div>

            <div className="grid grid-cols-2 gap-2.5">
              <div>
                <label
                  htmlFor="inspector-fidelity"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Fidélité
                </label>
                <select
                  id="inspector-fidelity"
                  value={surface.fidelity}
                  onChange={(e) =>
                    void updateSurface({
                      ...surface,
                      fidelity: e.target.value as Fidelity,
                    })
                  }
                  className="at-input mt-1.5 w-full px-2 py-1.5 text-xs"
                >
                  {FIDELITY_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label
                  htmlFor="inspector-archetype"
                  className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Archétype
                </label>
                <select
                  id="inspector-archetype"
                  value={surface.archetype ?? ""}
                  onChange={(e) =>
                    void updateSurface({
                      ...surface,
                      archetype:
                        e.target.value === ""
                          ? undefined
                          : (e.target.value as SurfaceArchetype),
                    })
                  }
                  className="at-input mt-1.5 w-full px-2 py-1.5 text-xs"
                >
                  <option value="">Aucun</option>
                  {ARCHETYPE_OPTIONS.map((opt) => (
                    <option key={opt.value} value={opt.value}>
                      {opt.label}
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <Button
              variant="secondary"
              size="sm"
              className="w-full"
              onClick={() => openWireframeForSurface(surface.id)}
            >
              <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
              <span className="tabular-nums">
                Ouvrir le Wireframe
                {(surface.wireframe?.blocks.length ?? 0) > 0
                  ? ` (${surface.wireframe?.blocks.length} bloc${(surface.wireframe?.blocks.length ?? 0) > 1 ? "s" : ""})`
                  : ""}
              </span>
            </Button>

            {/* V1 <-> V2 Redesign Parity */}
            <div className="space-y-2">
              <label
                htmlFor="inspector-replaces-select"
                className="block text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                Refonte V1 ↔ V2 (Remplace)
              </label>
              <select
                id="inspector-replaces-select"
                value={surface.replaces_surface_id ?? ""}
                onChange={(e) =>
                  void updateSurface({
                    ...surface,
                    replaces_surface_id: e.target.value === "" ? undefined : e.target.value,
                  })
                }
                className="at-input w-full px-2 py-1.5 text-xs"
              >
                <option value="">Aucune cible V1</option>
                {otherSurfaces.map((cand) => (
                  <option key={cand.id} value={cand.id}>
                    {cand.code_binding?.route_pattern ?? cand.title}
                  </option>
                ))}
              </select>

              {surfaceParityReport && (
                <div
                  className="space-y-2 rounded-[10px] border p-2.5 text-[11px]"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-medium" style={{ color: "var(--text-high)" }}>
                      {surfaceParityReport.is_suggested ? "Suggestion V1 ↔ V2" : "Parité V1 ↔ V2"}
                    </span>
                    <Chip
                      tone={
                        surfaceParityReport.parity_score >= 80
                          ? "success"
                          : surfaceParityReport.parity_score >= 50
                            ? "warning"
                            : "danger"
                      }
                      mono
                      className="tabular-nums px-1.5 py-0 text-[10px]"
                    >
                      {surfaceParityReport.parity_score}%
                    </Chip>
                  </div>
                  <p className="text-[10px]" style={{ color: "var(--text-med)" }}>
                    Cible : <code>{surfaceParityReport.target_route ?? surfaceParityReport.target_title}</code> ·
                    États {surfaceParityReport.states_covered}/{surfaceParityReport.states_target_total}
                  </p>
                  {surfaceParityReport.is_suggested && (
                    <Button
                      variant="secondary"
                      size="xs"
                      className="w-full"
                      onClick={() =>
                        void updateSurface({
                          ...surface,
                          replaces_surface_id: surfaceParityReport.target_id,
                        })
                      }
                    >
                      Lier comme refonte de {surfaceParityReport.target_title}
                    </Button>
                  )}
                  {surfaceParityReport.missing_objects_vs_target.length > 0 && (
                    <p className="text-[10px]" style={{ color: "var(--warning-text)" }}>
                      Objets manquants : {surfaceParityReport.missing_objects_vs_target.slice(0, 4).join(", ")}
                    </p>
                  )}
                  {surfaceParityReport.missing_states_vs_target.length > 0 && (
                    <p className="text-[10px]" style={{ color: "var(--warning-text)" }}>
                      États manquants : {surfaceParityReport.missing_states_vs_target.join(", ")}
                    </p>
                  )}
                </div>
              )}
            </div>

            <div>
              <p
                className="mb-2 text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                États de la Surface
              </p>
              <div
                className="divide-y rounded-[12px] border"
                style={{
                  borderColor: "var(--outline-med)",
                  backgroundColor: "var(--surface-s1)",
                }}
              >
                {SURFACE_STATES.map((key) => (
                  <div
                    key={key}
                    className="flex items-center justify-between gap-2 px-3 py-2"
                    style={{ borderColor: "var(--outline-low)" }}
                  >
                    <label
                      htmlFor={`state-select-${key}`}
                      className="flex items-center gap-2 font-medium capitalize"
                    >
                      <span
                        className="h-2 w-2 shrink-0 rounded-full"
                        style={{ backgroundColor: coverageDotColor(surface.states[key]) }}
                        aria-hidden="true"
                      />
                      <span>{key}</span>
                    </label>
                    <select
                      id={`state-select-${key}`}
                      value={surface.states[key]}
                      onChange={(e) =>
                        void handleStateChange(key, e.target.value as StateCoverage)
                      }
                      className="at-input px-2 py-1 text-xs"
                    >
                      {COVERAGE_OPTIONS.map((opt) => (
                        <option key={opt} value={opt}>
                          {opt}
                        </option>
                      ))}
                    </select>
                  </div>
                ))}
              </div>
            </div>

            <div>
              <p
                className="mb-2 text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                Décisions rattachées
              </p>

              {decisions.length === 0 ? (
                <p
                  className="text-pretty rounded-[10px] border px-3 py-2.5 text-[11px] leading-relaxed"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                    color: "var(--text-med)",
                  }}
                >
                  Aucune Décision enregistrée. Créez-en une dans l&apos;onglet Décisions pour
                  ancrer cette Surface.
                </p>
              ) : (
                <div className="space-y-2.5">
                  {linkedDecisions.length > 0 && (
                    <ul className="space-y-1.5">
                      {linkedDecisions.map(({ decision: dec, validatedRev }) => {
                        const outdated =
                          dec.status !== "active" || validatedRev !== dec.rev_hash;
                        return (
                          <li
                            key={dec.id}
                            className="flex items-center justify-between gap-2 rounded-[10px] border px-2.5 py-2"
                            style={{
                              backgroundColor: outdated
                                ? "var(--warning-tint)"
                                : "var(--surface-s1)",
                              borderColor: outdated
                                ? "var(--warning-border)"
                                : "var(--outline-low)",
                            }}
                          >
                            <div className="flex min-w-0 items-center gap-1.5">
                              <Chip
                                tone={outdated ? "warning" : "brand"}
                                mono
                                dot={outdated}
                                className="px-1.5 py-0 text-[10px]"
                              >
                                {dec.code}
                              </Chip>
                              <span
                                className="truncate font-medium"
                                style={{ color: "var(--text-high)" }}
                                title={dec.title}
                              >
                                {dec.title}
                              </span>
                            </div>
                            <Button
                              variant="ghost"
                              size="xs"
                              onClick={() => void handleUnlinkDecision(dec.id)}
                              aria-label={`Délier ${dec.code}`}
                              className="h-6 w-6 shrink-0 p-0"
                            >
                              <X className="h-3.5 w-3.5" aria-hidden="true" />
                            </Button>
                          </li>
                        );
                      })}
                    </ul>
                  )}

                  {availableDecisions.length > 0 && (
                    <div className="flex items-center gap-1.5">
                      <label htmlFor="link-decision-select" className="visually-hidden">
                        Choisir une Décision à rattacher
                      </label>
                      <select
                        id="link-decision-select"
                        value={effectiveSelectedDecisionId}
                        onChange={(e) => setSelectedDecisionId(e.target.value)}
                        className="at-input min-w-0 flex-1 px-2 py-1.5 text-xs"
                      >
                        {availableDecisions.map((dec) => (
                          <option key={dec.id} value={dec.id}>
                            {dec.code} — {dec.title}
                          </option>
                        ))}
                      </select>
                      <Button
                        variant="secondary"
                        size="xs"
                        onClick={() => void handleLinkDecision()}
                      >
                        <Link2 className="h-3 w-3" aria-hidden="true" />
                        <span>Lier</span>
                      </Button>
                    </div>
                  )}
                </div>
              )}
            </div>

            {linkedRules.length > 0 && (
              <div>
                <p
                  className="mb-2 text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Règles métier ({linkedRules.length})
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {linkedRules.map((rule) => (
                    <button
                      key={rule.id}
                      type="button"
                      onClick={() => openRule(rule.id)}
                      className="inline-flex cursor-pointer items-center gap-1 rounded-[7px] border px-2 py-0.5 text-[11px] font-medium font-mono-code transition-colors hover:bg-[var(--brand-tint)]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-med)",
                        color: "var(--brand-text)",
                      }}
                      title={rule.title}
                    >
                      {rule.code}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {linkedObjects.length > 0 && (
              <div className="space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <p
                    className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                    style={{ color: "var(--text-low)" }}
                  >
                    Objets métier ({directLinkedObjects.length} directs
                    {inheritedLinkedObjects.length > 0
                      ? `, ${inheritedLinkedObjects.length} hérités`
                      : ""}
                    )
                  </p>
                  {inheritedLinkedObjects.length > 0 && (
                    <button
                      type="button"
                      onClick={() => setShowInheritedObjects((v) => !v)}
                      className="cursor-pointer text-[10px] font-medium underline"
                      style={{ color: "var(--brand-text)" }}
                    >
                      {showInheritedObjects ? "Masquer hérités" : "Voir hérités"}
                    </button>
                  )}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {(showInheritedObjects ? linkedObjects : directLinkedObjects).map(
                    ({ id, isDirect, object }) =>
                      object ? (
                        <button
                          key={id}
                          type="button"
                          onClick={() => openObject(object.id)}
                          className={`inline-flex cursor-pointer items-center gap-1 rounded-[7px] border px-2 py-0.5 text-[11px] font-medium transition-colors hover:bg-[var(--brand-tint)] ${
                            isDirect ? "" : "opacity-65"
                          }`}
                          style={{
                            backgroundColor: "var(--surface-s1)",
                            borderColor: "var(--outline-med)",
                            color: "var(--text-high)",
                          }}
                          title={`${isDirect ? "Direct (hop 0/1)" : "Hérité (hop 2)"} — ${object.table_name ?? object.description}`}
                        >
                          <span>{object.name}</span>
                          {!isDirect && (
                            <span className="text-[9px]" style={{ color: "var(--text-low)" }}>
                              hop 2
                            </span>
                          )}
                        </button>
                      ) : (
                        <Chip key={id} tone="neutral" mono className="px-1.5 py-0.5 text-[10px]">
                          {id}
                        </Chip>
                      ),
                  )}
                </div>
              </div>
            )}

            {linkedTickets.length > 0 && (
              <div>
                <p
                  className="mb-2 text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Tickets Linear ({linkedTickets.length})
                </p>
                <div className="flex flex-wrap gap-1.5">
                  {linkedTickets.map((link) => (
                    <Chip
                      key={link.id}
                      tone={isStale ? "warning" : "neutral"}
                      mono
                      dot={isStale}
                      className="px-1.5 py-0.5 text-[10px]"
                    >
                      {link.ticket_key} · {link.status}
                    </Chip>
                  ))}
                </div>
              </div>
            )}

            {/* Outgoing Business Transitions */}
            <div className="space-y-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
              <p
                className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                Transitions sortantes ({surface.edges.filter((e) => e.kind !== "navigation_chrome").length})
              </p>

              <ul className="space-y-1.5">
                {surface.edges.map((edge, idx) => {
                  if (edge.kind === "navigation_chrome") {
                    return null;
                  }
                  const target = surfaces.find((s) => s.id === edge.target_id);
                  return (
                    <li
                      key={`${edge.target_id}-${idx}`}
                      className="flex items-center justify-between gap-2 rounded-[8px] border px-2 py-1.5 text-[11px]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                      }}
                    >
                      <div className="min-w-0">
                        <div className="truncate font-medium" style={{ color: "var(--text-high)" }}>
                          → {target ? target.title : edge.target_id}
                        </div>
                        {edge.trigger && (
                          <div className="truncate text-[10px]" style={{ color: "var(--text-low)" }}>
                            {edge.trigger}
                          </div>
                        )}
                      </div>
                      <Button
                        variant="ghost"
                        size="xs"
                        aria-label={`Supprimer transition vers ${target?.title ?? edge.target_id}`}
                        onClick={() => void handleRemoveEdge(idx)}
                        className="h-6 w-6 shrink-0 p-0"
                      >
                        <X className="h-3 w-3" aria-hidden="true" />
                      </Button>
                    </li>
                  );
                })}
              </ul>

              <div className="space-y-1.5">
                <select
                  aria-label="Cible de la nouvelle transition"
                  value={newEdgeTarget}
                  onChange={(e) => setNewEdgeTarget(e.target.value)}
                  className="at-input w-full px-2 py-1.5 text-xs"
                >
                  <option value="">+ Ajouter une transition vers…</option>
                  {otherSurfaces.map((cand) => (
                    <option key={cand.id} value={cand.id}>
                      {cand.title}
                      {cand.code_binding?.route_pattern ? ` (${cand.code_binding.route_pattern})` : ""}
                    </option>
                  ))}
                </select>
                {newEdgeTarget && (
                  <div className="flex items-center gap-1.5">
                    <input
                      type="text"
                      value={newEdgeTrigger}
                      onChange={(e) => setNewEdgeTrigger(e.target.value)}
                      placeholder="Déclencheur (ex. Clic ligne)"
                      aria-label="Déclencheur de la transition"
                      className="at-input min-w-0 flex-1 px-2 py-1 text-[11px]"
                    />
                    <select
                      aria-label="Type de transition"
                      value={newEdgeKind}
                      onChange={(e) => setNewEdgeKind(e.target.value as EdgeKind)}
                      className="at-input px-1.5 py-1 text-[11px]"
                    >
                      <option value="navigation">Nav</option>
                      <option value="data_impact">Data</option>
                    </select>
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => void handleAddEdge()}
                    >
                      <Plus className="h-3 w-3" aria-hidden="true" />
                      <span>Ajouter</span>
                    </Button>
                  </div>
                )}
              </div>
            </div>

            {/* Surface Signals */}
            <div className="space-y-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5">
                  <Activity className="h-3.5 w-3.5" style={{ color: "var(--text-low)" }} aria-hidden="true" />
                  <p
                    className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                    style={{ color: "var(--text-low)" }}
                  >
                    Signaux utilisateurs ({(surface.signals ?? []).length})
                  </p>
                </div>
                <Button
                  variant="ghost"
                  size="xs"
                  aria-expanded={signalFormOpen}
                  aria-label={
                    signalFormOpen
                      ? "Fermer le formulaire de signal"
                      : "Ajouter un signal"
                  }
                  onClick={() => setSignalFormOpen((v) => !v)}
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  <span>{signalFormOpen ? "Fermer" : "Ajouter"}</span>
                </Button>
              </div>

              {signalFormOpen && (
                <form
                  onSubmit={(e) => void handleAddSignal(e)}
                  className="space-y-2 rounded-[10px] border p-2.5"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-med)",
                  }}
                >
                  <div className="grid grid-cols-3 gap-1.5">
                    <div>
                      <label htmlFor="signal-source" className="block text-[10px] font-medium">
                        Source
                      </label>
                      <select
                        id="signal-source"
                        value={newSignalSource}
                        onChange={(e) =>
                          setNewSignalSource(
                            e.target.value as "support" | "analytics" | "feedback",
                          )
                        }
                        className="at-input mt-0.5 w-full px-1.5 py-1 text-[11px]"
                      >
                        {SIGNAL_SOURCE_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label htmlFor="signal-severity" className="block text-[10px] font-medium">
                        Sévérité
                      </label>
                      <select
                        id="signal-severity"
                        value={newSignalSeverity}
                        onChange={(e) => setNewSignalSeverity(e.target.value)}
                        className="at-input mt-0.5 w-full px-1.5 py-1 text-[11px]"
                      >
                        {SIGNAL_SEVERITY_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label htmlFor="signal-count" className="block text-[10px] font-medium">
                        Occurrences
                      </label>
                      <input
                        id="signal-count"
                        type="number"
                        min={1}
                        value={newSignalCount}
                        onChange={(e) => {
                          const parsed = Number.parseInt(e.target.value, 10);
                          setNewSignalCount(Number.isFinite(parsed) && parsed > 0 ? parsed : 1);
                        }}
                        className="at-input tabular-nums mt-0.5 w-full px-1.5 py-1 text-[11px]"
                      />
                    </div>
                  </div>
                  <div>
                    <label htmlFor="signal-summary" className="block text-[10px] font-medium">
                      Résumé terrain
                    </label>
                    <input
                      id="signal-summary"
                      type="text"
                      required
                      value={newSignalSummary}
                      onChange={(e) => setNewSignalSummary(e.target.value)}
                      placeholder="ex. Bouton valider difficile à toucher sur mobile"
                      className="at-input mt-0.5 w-full px-2 py-1 text-[11px]"
                    />
                  </div>
                  <Button
                    type="submit"
                    variant="primary"
                    size="xs"
                    disabled={submittingSignal || !newSignalSummary.trim()}
                    className="w-full"
                  >
                    <Plus className="h-3 w-3" aria-hidden="true" />
                    <span>Enregistrer le signal</span>
                  </Button>
                </form>
              )}

              {(surface.signals ?? []).length === 0 ? (
                <p
                  className="rounded-[10px] border px-2.5 py-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                    color: "var(--text-med)",
                  }}
                >
                  Aucun signal terrain attaché à cette surface.
                </p>
              ) : (
                <ul className="space-y-1.5">
                  {(surface.signals ?? []).map((sig) => (
                    <li
                      key={sig.id}
                      className="space-y-1 rounded-[8px] border px-2.5 py-2 text-[11px]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                      }}
                    >
                      <div className="flex flex-wrap items-center gap-1">
                        <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                          {sig.source}
                        </Chip>
                        <Chip
                          tone={terrainSeverityTone(sig.severity)}
                          className="px-1.5 py-0 text-[10px]"
                        >
                          {sig.severity}
                        </Chip>
                        <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                          ×{sig.count}
                        </Chip>
                      </div>
                      <p className="leading-snug" style={{ color: "var(--text-high)" }}>
                        {sig.summary}
                      </p>
                    </li>
                  ))}
                </ul>
              )}
            </div>

            {/* DOM Probe Findings */}
            <div className="space-y-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
              <div className="flex items-center gap-1.5">
                <MonitorSmartphone
                  className="h-3.5 w-3.5"
                  style={{ color: "var(--text-low)" }}
                  aria-hidden="true"
                />
                <p
                  className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Sonde DOM ({(surface.dom_probe_findings ?? []).length})
                </p>
              </div>

              {(surface.dom_probe_findings ?? []).length > 0 && (
                <ul className="space-y-1.5">
                  {(surface.dom_probe_findings ?? []).map((finding, idx) => (
                    <li
                      key={`${finding.viewport}-${finding.kind}-${finding.selector}-${idx}`}
                      className="space-y-1 rounded-[8px] border px-2.5 py-2 text-[11px]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                      }}
                    >
                      <div className="flex flex-wrap items-center gap-1">
                        <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                          {finding.viewport}
                        </Chip>
                        <Chip
                          tone={terrainSeverityTone(finding.severity)}
                          className="px-1.5 py-0 text-[10px]"
                        >
                          {finding.kind}
                        </Chip>
                        <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
                          {finding.severity}
                        </Chip>
                      </div>
                      <code
                        className="font-mono-code block truncate text-[10px]"
                        style={{ color: "var(--text-med)" }}
                        title={finding.selector}
                      >
                        {finding.selector}
                      </code>
                      <p className="leading-snug" style={{ color: "var(--text-high)" }}>
                        {finding.message}
                      </p>
                    </li>
                  ))}
                </ul>
              )}

              <div
                className="space-y-1.5 rounded-[10px] border p-2"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                }}
              >
                <label
                  htmlFor="dom-probe-url"
                  className="block text-[10px] font-medium"
                  style={{ color: "var(--text-med)" }}
                >
                  URL loopback locale
                </label>
                <input
                  id="dom-probe-url"
                  type="url"
                  value={probeUrl}
                  onChange={(e) => setProbeUrl(e.target.value)}
                  placeholder="http://127.0.0.1:3000/"
                  className="at-input font-mono-code w-full px-2 py-1 text-[10px]"
                />
                <Button
                  variant="secondary"
                  size="xs"
                  className="w-full"
                  disabled={runningProbe || !probeUrl.trim()}
                  onClick={() => void handleRunLiveProbe()}
                >
                  <MonitorSmartphone className="h-3 w-3" aria-hidden="true" />
                  <span>
                    {runningProbe ? "Sonde DOM en cours…" : "Lancer sonde DOM live"}
                  </span>
                </Button>
              </div>

              <p
                className="rounded-[10px] border px-2.5 py-2 text-[10px] leading-relaxed"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-med)",
                }}
              >
                Import CLI :{" "}
                <code className="font-mono-code" style={{ color: "var(--text-high)" }}>
                  routeloom probe import &lt;file.json&gt;
                </code>
              </p>
            </div>

            {/* Delete Surface */}
            <div className="border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
              {confirmDelete ? (
                <div className="flex items-center gap-1.5">
                  <Button
                    variant="danger"
                    size="xs"
                    className="flex-1"
                    onClick={() => void deleteSurface(surface.id)}
                  >
                    <Trash2 className="h-3 w-3" aria-hidden="true" />
                    <span>Confirmer la suppression</span>
                  </Button>
                  <Button
                    variant="ghost"
                    size="xs"
                    onClick={() => setConfirmDelete(false)}
                  >
                    Annuler
                  </Button>
                </div>
              ) : (
                <Button
                  variant="ghost"
                  size="xs"
                  className="w-full"
                  onClick={() => {
                    if (guidanceProfile === "guided") {
                      setGuardDeleteOpen(true);
                    } else {
                      setConfirmDelete(true);
                    }
                  }}
                >
                  <Trash2 className="h-3 w-3" aria-hidden="true" />
                  <span>Supprimer cette Surface</span>
                </Button>
              )}
              <SocraticGuardDialog
                open={guardDeleteOpen}
                title={`Supprimer « ${surface.title} » ?`}
                question="Avez-vous vérifié qu'aucun parcours utilisateur, règle métier ou transition active ne dépend encore de cet écran ?"
                consequence={
                  surface.edges.length > 0 || linkedRules.length > 0 || linkedDecisions.length > 0
                    ? `${surface.edges.length} transition(s), ${linkedRules.length} règle(s) et ${linkedDecisions.length} décision(s) rattachée(s) pourraient devenir orphelines.`
                    : "Cette surface sera retirée du graphe produit et ses liaisons seront perdues."
                }
                confirmLabel="Supprimer définitivement"
                bypassKey="delete-surface"
                onConfirm={() => {
                  setGuardDeleteOpen(false);
                  void deleteSurface(surface.id);
                }}
                onCancel={() => setGuardDeleteOpen(false)}
              />
            </div>
          </>
        )}

        {decision && (
          <div>
            <p
              className="text-[11px] font-semibold uppercase tracking-[0.06em]"
              style={{ color: "var(--text-low)" }}
            >
              Énoncé
            </p>
            <p className="text-pretty mt-1.5 leading-relaxed" style={{ color: "var(--text-high)" }}>
              {decision.statement}
            </p>
          </div>
        )}
      </div>

      <div
        className="shrink-0 border-t p-4"
        style={{
          borderColor: "var(--outline-low)",
          backgroundColor: "var(--surface-s0)",
        }}
      >
        <Button
          variant="secondary"
          size="sm"
          onClick={() => void copyContextPack(selectedId)}
          className="w-full"
        >
          <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Copier Pack N2</span>
        </Button>
      </div>
    </aside>
  );
}
