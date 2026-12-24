import { useEffect, useMemo, useRef, useState } from "react";
import {
  Background,
  BackgroundVariant,
  Controls,
  ReactFlow,
  useReactFlow,
  type Edge,
  type Node,
  type NodeChange,
} from "@xyflow/react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Eye,
  EyeOff,
  LayoutList,
  Play,
  Plus,
  ScanSearch,
  X,
} from "lucide-react";
import type { PersonaAccessLevel, SurfaceKind } from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { SurfaceNode } from "./SurfaceNode";
import { Button, Chip, InfoNote } from "./ui";

const NODE_TYPES = { surface: SurfaceNode };
const UNCLASSIFIED_ZONE = "non-classé";
const CHROME_AUTO_HIDE_THRESHOLD = 25;

function surfaceZoneKey(zone?: string): string {
  const trimmed = zone?.trim();
  return trimmed ? trimmed : UNCLASSIFIED_ZONE;
}

function WalkthroughViewportFocus({ surfaceId }: { surfaceId: string | null }) {
  const { fitView } = useReactFlow();

  useEffect(() => {
    if (!surfaceId) {
      return;
    }
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    void fitView({
      nodes: [{ id: surfaceId }],
      padding: 0.45,
      maxZoom: 1.05,
      duration: reduced ? 0 : 450,
    });
  }, [surfaceId, fitView]);

  return null;
}

export function CanvasView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const personas = useStudioStore((s) => s.personas);
  const scenarios = useStudioStore((s) => s.scenarios);
  const diagnostics = useStudioStore((s) => s.diagnostics);
  const statuses = useStudioStore((s) => s.statuses);
  const layout = useStudioStore((s) => s.layout);
  const parityReports = useStudioStore((s) => s.parityReports);
  const applyFlowLayout = useStudioStore((s) => s.applyFlowLayout);
  const selectedId = useStudioStore((s) => s.selectedId);
  const blastRadius = useStudioStore((s) => s.blastRadius);
  const clearBlastRadius = useStudioStore((s) => s.clearBlastRadius);
  const activePersonaId = useStudioStore((s) => s.activePersonaId);
  const setActivePersonaId = useStudioStore((s) => s.setActivePersonaId);
  const walkthroughScenarioId = useStudioStore((s) => s.walkthroughScenarioId);
  const walkthroughStepIndex = useStudioStore((s) => s.walkthroughStepIndex);
  const startWalkthrough = useStudioStore((s) => s.startWalkthrough);
  const stepWalkthrough = useStudioStore((s) => s.stepWalkthrough);
  const setWalkthroughStepIndex = useStudioStore((s) => s.setWalkthroughStepIndex);
  const stopWalkthrough = useStudioStore((s) => s.stopWalkthrough);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const expandedSurfaceIds = useStudioStore((s) => s.expandedSurfaceIds);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const toggleSurfaceExpanded = useStudioStore((s) => s.toggleSurfaceExpanded);
  const updateNodePosition = useStudioStore((s) => s.updateNodePosition);
  const createSurface = useStudioStore((s) => s.createSurface);
  const selectedZone = useStudioStore((s) => s.canvasZoneFilter);
  const setSelectedZone = useStudioStore((s) => s.setCanvasZoneFilter);
  const setScanModalOpen = useStudioStore((s) => s.setScanModalOpen);

  const dialogRef = useRef<HTMLDialogElement>(null);
  const [title, setTitle] = useState("");
  const [summary, setSummary] = useState("");
  const [kind, setKind] = useState<SurfaceKind>("page");
  const [chromeOverride, setChromeOverride] = useState<boolean | null>(null);
  const [reorganizing, setReorganizing] = useState(false);

  const parityScoreBySurface = useMemo(() => {
    const map = new Map<string, number>();
    for (const report of parityReports) {
      if (!report.is_suggested) {
        map.set(report.replacement_id, report.parity_score);
      }
    }
    return map;
  }, [parityReports]);

  const activePersona = useMemo(
    () => personas.find((p) => p.id === activePersonaId) ?? null,
    [personas, activePersonaId],
  );

  const activeScenario = useMemo(
    () => scenarios.find((s) => s.id === walkthroughScenarioId) ?? null,
    [scenarios, walkthroughScenarioId],
  );

  const activeStep = activeScenario?.steps[walkthroughStepIndex] ?? null;
  const prevStep =
    activeScenario && walkthroughStepIndex > 0
      ? activeScenario.steps[walkthroughStepIndex - 1]
      : null;

  const activeStepSurface = useMemo(
    () => (activeStep ? surfaces.find((s) => s.id === activeStep.surface_id) ?? null : null),
    [activeStep, surfaces],
  );

  const stepAlerts = useMemo(() => {
    if (!activeScenario || !diagnostics) {
      return [];
    }
    const stepNum = walkthroughStepIndex + 1;
    const prefix = `${activeScenario.code} étape ${stepNum}:`;
    const transitionPrefix = `${activeScenario.code} étapes ${walkthroughStepIndex}→${stepNum}:`;
    return diagnostics.items.filter(
      (i) =>
        i.entity_id === activeScenario.id &&
        (i.message.startsWith(prefix) || i.message.startsWith(transitionPrefix)),
    );
  }, [activeScenario, diagnostics, walkthroughStepIndex]);

  useEffect(() => {
    if (!activeScenario) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        (target instanceof Element && Boolean(target.closest("dialog[open]")))
      ) {
        return;
      }
      if (e.key === "ArrowRight") {
        e.preventDefault();
        stepWalkthrough(1);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        stepWalkthrough(-1);
      } else if (e.key === "Escape") {
        e.preventDefault();
        stopWalkthrough();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeScenario, stepWalkthrough, stopWalkthrough]);

  const impactedSet = useMemo(() => {
    const set = new Set<string>();
    if (blastRadius) {
      for (const item of blastRadius.impacted) {
        set.add(item.id);
      }
    }
    return set;
  }, [blastRadius]);

  const visitedStepIds = useMemo(() => {
    const set = new Set<string>();
    if (activeScenario) {
      for (let i = 0; i < walkthroughStepIndex; i += 1) {
        set.add(activeScenario.steps[i].surface_id);
      }
    }
    return set;
  }, [activeScenario, walkthroughStepIndex]);

  const zoneCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const s of surfaces) {
      const key = surfaceZoneKey(s.zone);
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return Array.from(counts.entries()).sort(([a], [b]) => {
      if (a === UNCLASSIFIED_ZONE) return 1;
      if (b === UNCLASSIFIED_ZONE) return -1;
      return a.localeCompare(b, "fr");
    });
  }, [surfaces]);

  const effectiveZone =
    selectedZone === "all" || zoneCounts.some(([z]) => z === selectedZone)
      ? selectedZone
      : "all";

  const visibleSurfaces = useMemo(() => {
    if (effectiveZone === "all") {
      return surfaces;
    }
    return surfaces.filter((s) => surfaceZoneKey(s.zone) === effectiveZone);
  }, [surfaces, effectiveZone]);

  const visibleSurfaceIds = useMemo(
    () => new Set(visibleSurfaces.map((s) => s.id)),
    [visibleSurfaces],
  );

  const totalChromeEdges = useMemo(() => {
    let count = 0;
    for (const surface of surfaces) {
      for (const edge of surface.edges) {
        if (edge.kind === "navigation_chrome") {
          count += 1;
        }
      }
    }
    return count;
  }, [surfaces]);

  const visibleChromeEdges = useMemo(() => {
    let count = 0;
    for (const surface of visibleSurfaces) {
      for (const edge of surface.edges) {
        if (edge.kind === "navigation_chrome" && visibleSurfaceIds.has(edge.target_id)) {
          count += 1;
        }
      }
    }
    return count;
  }, [visibleSurfaces, visibleSurfaceIds]);

  const hideChromeEdges = chromeOverride ?? totalChromeEdges > CHROME_AUTO_HIDE_THRESHOLD;

  const fallbackPositions = useMemo(() => {
    const grouped = new Map<string, typeof visibleSurfaces>();
    for (const surface of visibleSurfaces) {
      const key = surfaceZoneKey(surface.zone);
      const list = grouped.get(key) ?? [];
      list.push(surface);
      grouped.set(key, list);
    }
    const sortedZones = Array.from(grouped.keys()).sort((a, b) => {
      if (a === UNCLASSIFIED_ZONE) return 1;
      if (b === UNCLASSIFIED_ZONE) return -1;
      return a.localeCompare(b, "fr");
    });
    const positions = new Map<string, { x: number; y: number }>();
    const cols = 4;
    let cursorY = 60;
    for (const zone of sortedZones) {
      const list = grouped.get(zone) ?? [];
      for (let i = 0; i < list.length; i += 1) {
        const col = i % cols;
        const row = Math.floor(i / cols);
        positions.set(list[i].id, {
          x: col * 340 + 60,
          y: cursorY + row * 210,
        });
      }
      const rows = Math.max(1, Math.ceil(list.length / cols));
      cursorY += rows * 210 + 90;
    }
    return positions;
  }, [visibleSurfaces]);

  const nodes: Node[] = useMemo(() => {
    return visibleSurfaces.map((surface, index) => {
      const pos = layout.nodes[surface.id];
      const fallback = fallbackPositions.get(surface.id) ?? {
        x: (index % 4) * 340 + 60,
        y: Math.floor(index / 4) * 210 + 60,
      };
      const stale = statuses[surface.id]?.state === "stale";
      const personaAccess: PersonaAccessLevel | null = activePersona
        ? activePersona.surface_access[surface.id] ?? "allowed"
        : null;

      let walkthroughState: "active" | "visited" | "dimmed" | null = null;
      let walkthroughStepLabel: string | null = null;
      if (activeScenario && activeStep) {
        if (surface.id === activeStep.surface_id) {
          walkthroughState = "active";
          walkthroughStepLabel = `Étape ${walkthroughStepIndex + 1}/${activeScenario.steps.length}`;
        } else if (visitedStepIds.has(surface.id)) {
          walkthroughState = "visited";
        } else {
          walkthroughState = "dimmed";
        }
      }

      return {
        id: surface.id,
        type: "surface",
        selected: selectedId === surface.id,
        position: {
          x: pos ? pos.x : fallback.x,
          y: pos ? pos.y : fallback.y,
        },
        data: {
          surface,
          isStale: stale,
          isImpacted: impactedSet.has(surface.id),
          isExpanded: Boolean(expandedSurfaceIds[surface.id]),
          parityScore: parityScoreBySurface.get(surface.id) ?? null,
          personaAccess,
          walkthroughState,
          walkthroughStepLabel,
          onToggleExpand: toggleSurfaceExpanded,
          onSelect: (id: string) => selectEntity(id, true),
        },
      };
    });
  }, [
    visibleSurfaces,
    fallbackPositions,
    layout,
    statuses,
    selectedId,
    impactedSet,
    expandedSurfaceIds,
    parityScoreBySurface,
    activePersona,
    activeScenario,
    activeStep,
    walkthroughStepIndex,
    visitedStepIds,
    toggleSurfaceExpanded,
    selectEntity,
  ]);

  const edges: Edge[] = useMemo(() => {
    const result: Edge[] = [];
    let matchedActiveTransition = false;
    for (const surface of visibleSurfaces) {
      for (let i = 0; i < surface.edges.length; i += 1) {
        const edge = surface.edges[i];
        if (!visibleSurfaceIds.has(edge.target_id)) {
          continue;
        }
        const isChrome = edge.kind === "navigation_chrome";
        if (isChrome && hideChromeEdges) {
          continue;
        }
        const sourceHandle = `state:${edge.from_state ?? "normal"}`;
        const isActiveTransition = Boolean(
          prevStep &&
            activeStep &&
            prevStep.surface_id === surface.id &&
            activeStep.surface_id === edge.target_id,
        );
        if (isActiveTransition) {
          matchedActiveTransition = true;
        }
        result.push({
          id: `${surface.id}->${edge.target_id}-${i}`,
          source: surface.id,
          sourceHandle,
          target: edge.target_id,
          label: edge.trigger,
          style: isActiveTransition
            ? { stroke: "var(--p-brand-500)", strokeWidth: 2.5 }
            : isChrome
              ? {
                  stroke: "var(--outline-med)",
                  strokeWidth: 1,
                  strokeDasharray: "4 4",
                  opacity: 0.6,
                }
              : { stroke: "var(--outline-high)", strokeWidth: 1.5 },
          labelStyle: { fontSize: 10, fill: "var(--text-med)" },
          labelBgStyle: { fill: "var(--surface-s0)", fillOpacity: 0.94 },
          labelBgPadding: [6, 3],
          labelBgBorderRadius: 6,
        });
      }
    }

    if (
      prevStep &&
      activeStep &&
      prevStep.surface_id !== activeStep.surface_id &&
      !matchedActiveTransition &&
      visibleSurfaceIds.has(prevStep.surface_id) &&
      visibleSurfaceIds.has(activeStep.surface_id)
    ) {
      result.push({
        id: `walkthrough-missing-${prevStep.surface_id}->${activeStep.surface_id}`,
        source: prevStep.surface_id,
        sourceHandle: `state:${prevStep.state}`,
        target: activeStep.surface_id,
        label: "Lien manquant",
        style: {
          stroke: "var(--p-warning-600)",
          strokeWidth: 2,
          strokeDasharray: "6 4",
        },
        labelStyle: { fontSize: 10, fill: "var(--warning-text)" },
        labelBgStyle: { fill: "var(--warning-tint)", fillOpacity: 0.96 },
        labelBgPadding: [6, 3],
        labelBgBorderRadius: 6,
      });
    }

    return result;
  }, [visibleSurfaces, visibleSurfaceIds, hideChromeEdges, prevStep, activeStep]);

  const debounceRef = useRef<number | null>(null);
  function handleNodesChange(changes: NodeChange[]) {
    for (const change of changes) {
      if (change.type === "position" && change.position && !change.dragging) {
        const { id, position } = change;
        if (debounceRef.current) {
          window.clearTimeout(debounceRef.current);
        }
        debounceRef.current = window.setTimeout(() => {
          void updateNodePosition(id, position.x, position.y);
        }, 250);
      }
    }
  }

  async function handleCreateGhost(e: React.FormEvent) {
    e.preventDefault();
    if (!title.trim()) {
      return;
    }
    const now = new Date().toISOString();
    await createSurface({
      id: generateUlidId("surf"),
      title: title.trim(),
      summary: summary.trim(),
      kind,
      channel: kind === "off_app" ? "email" : undefined,
      fidelity: "intention",
      status: "ghost",
      external_entry: false,
      object_refs: [],
      direct_object_refs: [],
      states: {
        normal: "draft",
        empty: "missing",
        loading: "missing",
        error: "missing",
        unauthorized: "missing",
      },
      edges: [],
      validated_refs: {},
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
    });
    setTitle("");
    setSummary("");
    setKind("page");
    dialogRef.current?.close();
  }

  const firstScenarioWithSteps = scenarios.find((s) => s.steps.length > 0) ?? null;

  return (
    <div className="flex h-full w-full flex-col" style={{ backgroundColor: "var(--surface-s1)" }}>
      {/* Zone filter pills & chrome edges toggle */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-4 py-2"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-low)",
        }}
      >
        <div
          role="group"
          aria-label="Filtrer par zone"
          className="flex min-w-0 items-center gap-1.5 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
        >
          <button
            type="button"
            aria-pressed={effectiveZone === "all"}
            onClick={() => setSelectedZone("all")}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium transition-colors"
            style={{
              backgroundColor:
                effectiveZone === "all" ? "var(--brand-tint)" : "var(--surface-s1)",
              borderColor:
                effectiveZone === "all" ? "var(--brand-border)" : "var(--outline-low)",
              color: effectiveZone === "all" ? "var(--brand-text)" : "var(--text-med)",
            }}
          >
            <span>Toutes</span>
            <span className="tabular-nums font-mono-code text-[10px] opacity-80">
              {surfaces.length}
            </span>
          </button>
          {zoneCounts.map(([zone, count]) => {
            const active = effectiveZone === zone;
            return (
              <button
                key={zone}
                type="button"
                aria-pressed={active}
                onClick={() => setSelectedZone(zone)}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium transition-colors"
                style={{
                  backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s1)",
                  borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                  color: active ? "var(--brand-text)" : "var(--text-med)",
                }}
              >
                <span>{zone}</span>
                <span className="tabular-nums font-mono-code text-[10px] opacity-80">
                  {count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <Button
            variant="secondary"
            size="xs"
            disabled={reorganizing || visibleSurfaces.length === 0}
            onClick={() => {
              setReorganizing(true);
              void applyFlowLayout(effectiveZone === "all" ? undefined : effectiveZone).finally(() =>
                setReorganizing(false),
              );
            }}
            className="shrink-0"
            title="Calculer un placement topologique gauche → droite par zone"
          >
            <LayoutList className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{reorganizing ? "Organisation…" : "Réorganiser en flux"}</span>
          </Button>
          <Button
            variant={hideChromeEdges ? "secondary" : "ghost"}
            size="xs"
            aria-pressed={hideChromeEdges}
            onClick={() => setChromeOverride(!hideChromeEdges)}
            className="shrink-0"
            title="Masquer ou afficher les liens issus des layouts, navbars et sidebars"
          >
            {hideChromeEdges ? (
              <EyeOff className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Eye className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span>Masquer nav globale</span>
            {visibleChromeEdges > 0 && (
              <Chip
                tone={hideChromeEdges ? "brand" : "neutral"}
                mono
                className="tabular-nums px-1.5 py-0 text-[10px]"
              >
                {hideChromeEdges ? `${visibleChromeEdges} masqué${visibleChromeEdges > 1 ? "s" : ""}` : visibleChromeEdges}
              </Chip>
            )}
          </Button>
        </div>
      </div>

      <div className="relative min-h-0 flex-1">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={NODE_TYPES}
          onNodesChange={handleNodesChange}
          fitView
          fitViewOptions={{ padding: 0.22 }}
          minZoom={0.25}
          maxZoom={2}
          proOptions={{ hideAttribution: true }}
        >
        <Background
          variant={BackgroundVariant.Dots}
          gap={22}
          size={1.25}
          color="var(--outline-high)"
        />
        <Controls showInteractive={false} />
        <WalkthroughViewportFocus surfaceId={activeStep?.surface_id ?? null} />
      </ReactFlow>

      {/* Top floating Persona Lens & Walkthrough trigger */}
      <div
        className="absolute left-4 top-4 z-10 flex items-center gap-2 rounded-[12px] border p-1.5"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-med)",
          boxShadow: "var(--shadow-e2)",
        }}
      >
        <div className="flex items-center gap-1.5 pl-1.5">
          <Eye className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
          <label htmlFor="canvas-persona-lens" className="visually-hidden">
            Lentille Persona
          </label>
          <select
            id="canvas-persona-lens"
            value={activePersonaId ?? ""}
            onChange={(e) => setActivePersonaId(e.target.value || null)}
            className="at-input px-2 py-1 text-xs"
          >
            <option value="">Vue complète</option>
            {personas.map((p) => (
              <option key={p.id} value={p.id}>
                Lentille : {p.name}
              </option>
            ))}
          </select>
          {activePersona && (
            <Button
              variant="ghost"
              size="xs"
              aria-label="Désactiver la lentille"
              onClick={() => setActivePersonaId(null)}
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </Button>
          )}
        </div>

        <div className="h-4 w-px" style={{ backgroundColor: "var(--outline-med)" }} aria-hidden="true" />

        <Button
          variant={activeScenario ? "primary" : "secondary"}
          size="xs"
          onClick={() => {
            if (activeScenario) {
              stopWalkthrough();
            } else if (firstScenarioWithSteps) {
              startWalkthrough(firstScenarioWithSteps.id);
            } else {
              setActiveTab("scenarios");
            }
          }}
        >
          <Play className="h-3 w-3" aria-hidden="true" />
          <span>{activeScenario ? "Quitter (W)" : "Walkthrough (W)"}</span>
        </Button>
      </div>

      {blastRadius && (
        <div className="absolute left-1/2 top-4 z-10 w-full max-w-md -translate-x-1/2 px-4">
          <InfoNote
            tone="warning"
            icon={<AlertTriangle className="h-4 w-4" />}
            title={
              <span className="tabular-nums">
                Blast Radius actif : {blastRadius.total} élément(s)
              </span>
            }
            action={
              <Button variant="ghost" size="xs" onClick={clearBlastRadius}>
                <X className="h-3 w-3" aria-hidden="true" />
                <span>Effacer</span>
              </Button>
            }
            className="py-2.5"
          />
        </div>
      )}

      {activeScenario && activeStep ? (
        <div
          role="region"
          aria-label="Walkthrough pas-à-pas"
          className="absolute bottom-4 left-1/2 z-20 w-[min(42rem,calc(100%-2rem))] -translate-x-1/2 rounded-[16px] border p-4"
          style={{
            backgroundColor: "var(--surface-s0)",
            borderColor: "var(--brand-border)",
            boxShadow: "var(--shadow-dialog)",
          }}
        >
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <Chip tone="brand" mono className="tabular-nums px-2 py-0 text-[10px]">
                {activeScenario.code} · {walkthroughStepIndex + 1}/{activeScenario.steps.length}
              </Chip>
              <span className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
                {activeScenario.title}
              </span>
              {activePersona && (
                <Chip tone="neutral" className="px-2 py-0 text-[10px]">
                  {activePersona.name}
                </Chip>
              )}
            </div>
            <Button variant="ghost" size="xs" onClick={stopWalkthrough}>
              <X className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Quitter (Échap)</span>
            </Button>
          </div>

          <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-2">
            <div
              className="rounded-[10px] border p-2.5"
              style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
            >
              <div className="text-[10px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
                Surface · État {activeStep.state}
              </div>
              <div className="mt-0.5 text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                {activeStepSurface?.title ?? activeStep.surface_id}
                {activeStepSurface?.code_binding?.route_pattern && (
                  <code className="font-mono-code ml-1.5 text-[10px]" style={{ color: "var(--text-med)" }}>
                    {activeStepSurface.code_binding.route_pattern}
                  </code>
                )}
              </div>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                {activeStep.action || "Action humaine non renseignée"}
              </p>
            </div>
            <div
              className="rounded-[10px] border p-2.5"
              style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
            >
              <div className="text-[10px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
                Résultat attendu
              </div>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-high)" }}>
                {activeStep.expected_outcome || "Non renseigné"}
              </p>
              {activeStep.friction_note && (
                <p className="mt-1 text-[11px]" style={{ color: "var(--warning-text)" }}>
                  Friction : {activeStep.friction_note}
                </p>
              )}
            </div>
          </div>

          {stepAlerts.length > 0 && (
            <div className="mt-2.5">
              <InfoNote tone="warning" icon={<AlertTriangle className="h-3.5 w-3.5" />} className="py-2">
                {stepAlerts.map((a, idx) => (
                  <div key={`${a.code}-${idx}`} className="text-[11px]">
                    {a.message}
                  </div>
                ))}
              </InfoNote>
            </div>
          )}

          <div
            className="mt-3 flex flex-wrap items-center justify-between gap-2 border-t pt-3"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button
              variant="secondary"
              size="xs"
              disabled={walkthroughStepIndex === 0}
              onClick={() => stepWalkthrough(-1)}
            >
              <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Précédent</span>
            </Button>

            <div className="flex items-center gap-1.5" aria-label="Étapes du scénario">
              {activeScenario.steps.map((_, idx) => (
                <button
                  key={idx}
                  type="button"
                  aria-label={`Aller à l'étape ${idx + 1}`}
                  aria-current={idx === walkthroughStepIndex ? "step" : undefined}
                  onClick={() => setWalkthroughStepIndex(idx)}
                  className="h-2 rounded-full transition-all"
                  style={{
                    width: idx === walkthroughStepIndex ? 18 : 8,
                    backgroundColor:
                      idx === walkthroughStepIndex
                        ? "var(--p-brand-500)"
                        : idx < walkthroughStepIndex
                          ? "var(--brand-border)"
                          : "var(--outline-high)",
                  }}
                />
              ))}
            </div>

            <div className="flex items-center gap-1.5">
              {activeStepSurface && (
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => selectEntity(activeStepSurface.id, true)}
                >
                  Inspecter
                </Button>
              )}
              <Button
                variant="primary"
                size="xs"
                disabled={walkthroughStepIndex >= activeScenario.steps.length - 1}
                onClick={() => stepWalkthrough(1)}
              >
                <span>Suivant</span>
                <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
              </Button>
            </div>
          </div>
        </div>
      ) : (
        <div
          className="absolute bottom-4 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1.5 rounded-[14px] border p-1.5"
          style={{
            backgroundColor: "var(--surface-s0)",
            borderColor: "var(--outline-med)",
            boxShadow: "var(--shadow-e3)",
          }}
        >
          <Button
            variant="primary"
            size="sm"
            onClick={() => dialogRef.current?.showModal()}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Surface fantôme</span>
          </Button>

          <Button variant="secondary" size="sm" onClick={() => setScanModalOpen(true)}>
            <ScanSearch className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <span>Scanner</span>
          </Button>

          <div
            className="mx-1 h-5 w-px"
            style={{ backgroundColor: "var(--outline-med)" }}
            aria-hidden="true"
          />

          <span
            className="tabular-nums px-2 text-xs font-medium"
            style={{ color: "var(--text-med)" }}
          >
            {effectiveZone === "all"
              ? `${surfaces.length} surface${surfaces.length > 1 ? "s" : ""}`
              : `${visibleSurfaces.length}/${surfaces.length} surface${surfaces.length > 1 ? "s" : ""}`}
          </span>
        </div>
      )}
      </div>

      <dialog ref={dialogRef} aria-labelledby="new-surface-title">
        <form onSubmit={(e) => void handleCreateGhost(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-surface-title" className="font-display text-lg font-semibold">
                Nouvelle Surface fantôme
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Esquissez un écran ou flux hors-app avant d&apos;écrire le code.
              </p>
            </div>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => dialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="space-y-4">
            <div>
              <label htmlFor="ghost-title" className="block text-xs font-medium">
                Titre
              </label>
              <input
                id="ghost-title"
                autoFocus
                required
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                placeholder="ex. Création de devis"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label htmlFor="ghost-kind" className="block text-xs font-medium">
                Type
              </label>
              <select
                id="ghost-kind"
                value={kind}
                onChange={(e) => setKind(e.target.value as SurfaceKind)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              >
                <option value="page">Page</option>
                <option value="drawer">Tiroir (Drawer)</option>
                <option value="modal">Modale</option>
                <option value="command">Commande</option>
                <option value="off_app">Hors-app (Email / Notification)</option>
              </select>
            </div>

            <div>
              <label htmlFor="ghost-summary" className="block text-xs font-medium">
                Intention
              </label>
              <textarea
                id="ghost-summary"
                rows={3}
                value={summary}
                onChange={(e) => setSummary(e.target.value)}
                placeholder="Quel besoin utilisateur couvre cette Surface ?"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button variant="secondary" size="sm" onClick={() => dialogRef.current?.close()}>
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Créer
            </Button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
