import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Background,
  BackgroundVariant,
  ConnectionMode,
  Controls,
  MiniMap,
  ReactFlow,
  useReactFlow,
  type Connection,
  type Edge,
  type Node,
  type NodeChange,
  type OnNodeDrag,
} from "@xyflow/react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Eye,
  EyeOff,
  LayoutGrid,
  LayoutList,
  Play,
  Plus,
  Redo2,
  ScanSearch,
  Search,
  StickyNote,
  Undo2,
  X,
} from "lucide-react";
import type {
  EdgeKind,
  PersonaAccessLevel,
  SurfaceEdge,
  SurfaceKind,
  SurfaceStateKey,
} from "../generated";
import { api, type HubStatusResponse } from "../api/client";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { CanvasEdgePopover } from "./CanvasEdgePopover";
import { CanvasNoteNode, type CanvasNoteColor } from "./CanvasNoteNode";
import { CanvasZoneFrame } from "./CanvasZoneFrame";
import { HubRadarDrawer } from "./HubRadarDrawer";
import { SURFACE_STATES, SurfaceNode } from "./SurfaceNode";
import { Button, Chip, InfoNote, InlineMarkdown } from "./ui";

const NODE_TYPES = {
  surface: SurfaceNode,
  zoneFrame: CanvasZoneFrame,
  note: CanvasNoteNode,
};
const UNCLASSIFIED_ZONE = "non-classé";
const CHROME_AUTO_HIDE_THRESHOLD = 25;
const MAX_HISTORY = 20;

const ZONE_CARD_WIDTH = 272;
const ZONE_CARD_HEIGHT = 156;
const NOTE_NODE_WIDTH = 224;
const NOTE_NODE_HEIGHT = 132;
const ZONE_PAD_X = 28;
const ZONE_PAD_TOP = 46;
const ZONE_PAD_BOTTOM = 28;

interface FitRequest {
  mode: "all" | "node";
  nodeId?: string;
  nonce: number;
}

interface SelectedEdgeRef {
  sourceId: string;
  edgeIndex: number;
  position: { x: number; y: number } | null;
}

type CanvasHistoryEntry =
  | {
      kind: "position";
      id: string;
      before: { x: number; y: number };
      after: { x: number; y: number };
    }
  | {
      kind: "edges";
      id: string;
      before: SurfaceEdge[];
      after: SurfaceEdge[];
    };

function surfaceZoneKey(zone?: string): string {
  const trimmed = zone?.trim();
  return trimmed ? trimmed : UNCLASSIFIED_ZONE;
}

function parseSourceStateHandle(handleId: string | null | undefined): SurfaceStateKey {
  if (handleId && handleId.startsWith("state:")) {
    const candidate = handleId.slice("state:".length) as SurfaceStateKey;
    if (SURFACE_STATES.includes(candidate)) {
      return candidate;
    }
  }
  return "normal";
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  ) {
    return true;
  }
  if (target instanceof HTMLElement && target.isContentEditable) {
    return true;
  }
  return target instanceof Element && Boolean(target.closest("dialog[open]"));
}

function CanvasViewportController({
  walkthroughSurfaceId,
  effectiveZone,
  visibleNodeIds,
  fitRequest,
  containerRef,
  getFlowCenterRef,
}: {
  walkthroughSurfaceId: string | null;
  effectiveZone: string;
  visibleNodeIds: string[];
  fitRequest: FitRequest | null;
  containerRef: React.RefObject<HTMLDivElement | null>;
  getFlowCenterRef: React.MutableRefObject<(() => { x: number; y: number } | null)>;
}) {
  const { fitView, getNode, screenToFlowPosition } = useReactFlow();
  const prevZoneRef = useRef(effectiveZone);
  const visibleNodeIdsRef = useRef(visibleNodeIds);
  visibleNodeIdsRef.current = visibleNodeIds;

  useEffect(() => {
    getFlowCenterRef.current = () => {
      const rect = containerRef.current?.getBoundingClientRect();
      if (!rect || rect.width === 0 || rect.height === 0) {
        return null;
      }
      return screenToFlowPosition({
        x: rect.left + rect.width / 2,
        y: rect.top + rect.height / 2,
      });
    };
    return () => {
      getFlowCenterRef.current = () => null;
    };
  }, [containerRef, getFlowCenterRef, screenToFlowPosition]);

  const getDuration = () => {
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
    return reduced ? 0 : 400;
  };

  useEffect(() => {
    if (!walkthroughSurfaceId) {
      return;
    }
    void fitView({
      nodes: [{ id: walkthroughSurfaceId }],
      padding: 0.45,
      maxZoom: 1.05,
      duration: getDuration(),
    });
  }, [walkthroughSurfaceId, fitView]);

  useEffect(() => {
    if (prevZoneRef.current === effectiveZone) {
      return;
    }
    prevZoneRef.current = effectiveZone;
    const ids = visibleNodeIdsRef.current;
    if (ids.length === 0) {
      return;
    }
    const raf = window.requestAnimationFrame(() => {
      void fitView({
        nodes: ids.map((id) => ({ id })),
        padding: 0.22,
        duration: getDuration(),
      });
    });
    return () => window.cancelAnimationFrame(raf);
  }, [effectiveZone, fitView]);

  useEffect(() => {
    if (!fitRequest) {
      return;
    }
    let cancelled = false;
    let raf = 0;
    let attempts = 0;
    const run = () => {
      if (cancelled) {
        return;
      }
      if (fitRequest.mode === "node" && fitRequest.nodeId) {
        const target = getNode(fitRequest.nodeId);
        if (!target && attempts < 5) {
          attempts += 1;
          raf = window.requestAnimationFrame(run);
          return;
        }
        void fitView({
          nodes: [{ id: fitRequest.nodeId }],
          padding: 0.5,
          maxZoom: 1.05,
          duration: getDuration(),
        });
      } else {
        const ids = visibleNodeIdsRef.current;
        void fitView({
          nodes: ids.length > 0 ? ids.map((id) => ({ id })) : undefined,
          padding: 0.22,
          duration: getDuration(),
        });
      }
    };
    raf = window.requestAnimationFrame(run);
    return () => {
      cancelled = true;
      window.cancelAnimationFrame(raf);
    };
  }, [fitRequest, fitView, getNode]);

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
  const addCanvasNote = useStudioStore((s) => s.addCanvasNote);
  const updateCanvasNote = useStudioStore((s) => s.updateCanvasNote);
  const deleteCanvasNote = useStudioStore((s) => s.deleteCanvasNote);
  const createSurface = useStudioStore((s) => s.createSurface);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const selectedZone = useStudioStore((s) => s.canvasZoneFilter);
  const setSelectedZone = useStudioStore((s) => s.setCanvasZoneFilter);
  const setScanModalOpen = useStudioStore((s) => s.setScanModalOpen);

  const canvasContainerRef = useRef<HTMLDivElement>(null);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const debounceRef = useRef<number | null>(null);
  const dragStartPosRef = useRef<Map<string, { x: number; y: number }>>(new Map());
  const fitNonceRef = useRef(0);
  const getFlowCenterRef = useRef<() => { x: number; y: number } | null>(() => null);

  const [title, setTitle] = useState("");
  const [summary, setSummary] = useState("");
  const [kind, setKind] = useState<SurfaceKind>("page");
  const [chromeOverride, setChromeOverride] = useState<boolean | null>(null);
  const [reorganizing, setReorganizing] = useState(false);
  const [selectedEdgeRef, setSelectedEdgeRef] = useState<SelectedEdgeRef | null>(null);
  const [jumpQuery, setJumpQuery] = useState("");
  const [jumpOpen, setJumpOpen] = useState(false);
  const [zoneOverviewOpen, setZoneOverviewOpen] = useState(false);
  const [hubDrawerOpen, setHubDrawerOpen] = useState(false);
  const [hubStatus, setHubStatus] = useState<HubStatusResponse | null>(null);
  const [fitRequest, setFitRequest] = useState<FitRequest | null>(null);

  useEffect(() => {
    let active = true;
    const poll = () => {
      void api
        .fetchHubStatus()
        .then((next) => {
          if (active && next && typeof next.connected === "boolean") {
            setHubStatus(next);
          }
        })
        .catch(() => {
          // Graceful silent fallback when offline or in unit tests.
        });
    };
    poll();
    const timer = window.setInterval(poll, 15000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);
  const [history, setHistory] = useState<{
    past: CanvasHistoryEntry[];
    future: CanvasHistoryEntry[];
  }>({ past: [], future: [] });

  const requestFit = useCallback((mode: "all" | "node", nodeId?: string) => {
    fitNonceRef.current += 1;
    setFitRequest({ mode, nodeId, nonce: fitNonceRef.current });
  }, []);

  const pushHistory = useCallback((entry: CanvasHistoryEntry) => {
    setHistory((prev) => ({
      past: [...prev.past, entry].slice(-MAX_HISTORY),
      future: [],
    }));
  }, []);

  const handleUndo = useCallback(() => {
    setHistory((prev) => {
      if (prev.past.length === 0) {
        return prev;
      }
      const entry = prev.past[prev.past.length - 1];
      if (entry.kind === "position") {
        void updateNodePosition(entry.id, entry.before.x, entry.before.y);
      } else {
        const currentSurface = useStudioStore.getState().surfaces.find((s) => s.id === entry.id);
        if (currentSurface) {
          void updateSurface({ ...currentSurface, edges: entry.before });
        }
      }
      return {
        past: prev.past.slice(0, -1),
        future: [entry, ...prev.future].slice(0, MAX_HISTORY),
      };
    });
  }, [updateNodePosition, updateSurface]);

  const handleRedo = useCallback(() => {
    setHistory((prev) => {
      if (prev.future.length === 0) {
        return prev;
      }
      const entry = prev.future[0];
      if (entry.kind === "position") {
        void updateNodePosition(entry.id, entry.after.x, entry.after.y);
      } else {
        const currentSurface = useStudioStore.getState().surfaces.find((s) => s.id === entry.id);
        if (currentSurface) {
          void updateSurface({ ...currentSurface, edges: entry.after });
        }
      }
      return {
        past: [...prev.past, entry].slice(-MAX_HISTORY),
        future: prev.future.slice(1),
      };
    });
  }, [updateNodePosition, updateSurface]);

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

  const selectedEdgeDetails = useMemo(() => {
    if (!selectedEdgeRef) {
      return null;
    }
    const sourceSurface = surfaces.find((s) => s.id === selectedEdgeRef.sourceId);
    const edge = sourceSurface?.edges[selectedEdgeRef.edgeIndex];
    if (!sourceSurface || !edge || edge.kind === "navigation_chrome") {
      return null;
    }
    const targetSurface = surfaces.find((s) => s.id === edge.target_id);
    return { sourceSurface, targetSurface, edge, edgeIndex: selectedEdgeRef.edgeIndex };
  }, [selectedEdgeRef, surfaces]);

  const handleSaveSelectedEdge = useCallback(
    (patch: { trigger: string; kind: EdgeKind }) => {
      if (!selectedEdgeDetails) {
        return;
      }
      const { sourceSurface, edgeIndex, edge } = selectedEdgeDetails;
      const before = sourceSurface.edges;
      const after = before.map((item, idx) =>
        idx === edgeIndex
          ? {
              ...item,
              kind: patch.kind,
              trigger: patch.trigger || undefined,
            }
          : item,
      );
      if (
        (edge.trigger ?? "") === (patch.trigger ?? "") &&
        edge.kind === patch.kind
      ) {
        return;
      }
      pushHistory({ kind: "edges", id: sourceSurface.id, before, after });
      void updateSurface({ ...sourceSurface, edges: after });
    },
    [selectedEdgeDetails, pushHistory, updateSurface],
  );

  const handleDeleteSelectedEdge = useCallback(() => {
    if (!selectedEdgeDetails) {
      return;
    }
    const { sourceSurface, edgeIndex } = selectedEdgeDetails;
    const before = sourceSurface.edges;
    const after = before.filter((_, idx) => idx !== edgeIndex);
    pushHistory({ kind: "edges", id: sourceSurface.id, before, after });
    setSelectedEdgeRef(null);
    void updateSurface({ ...sourceSurface, edges: after });
  }, [selectedEdgeDetails, pushHistory, updateSurface]);

  // Global keyboard shortcuts for walkthrough, edge deletion, and undo/redo
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (isEditableTarget(e.target)) {
        return;
      }
      const lowerKey = e.key.toLowerCase();
      if ((e.metaKey || e.ctrlKey) && lowerKey === "z") {
        e.preventDefault();
        if (e.shiftKey) {
          handleRedo();
        } else {
          handleUndo();
        }
        return;
      }
      if (activeScenario) {
        if (e.key === "ArrowRight") {
          e.preventDefault();
          stepWalkthrough(1);
          return;
        }
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          stepWalkthrough(-1);
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          stopWalkthrough();
          return;
        }
      }
      if (selectedEdgeDetails) {
        if (e.key === "Delete" || e.key === "Backspace") {
          e.preventDefault();
          handleDeleteSelectedEdge();
        } else if (e.key === "Escape") {
          e.preventDefault();
          setSelectedEdgeRef(null);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activeScenario,
    stepWalkthrough,
    stopWalkthrough,
    selectedEdgeDetails,
    handleDeleteSelectedEdge,
    handleUndo,
    handleRedo,
  ]);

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

  const zoneSummaries = useMemo(() => {
    const map = new Map<
      string,
      { zone: string; surfaceCount: number; sandboxCount: number; signalCount: number }
    >();
    for (const s of surfaces) {
      const key = surfaceZoneKey(s.zone);
      const existing = map.get(key) ?? {
        zone: key,
        surfaceCount: 0,
        sandboxCount: 0,
        signalCount: 0,
      };
      existing.surfaceCount += 1;
      if (s.status === "sandbox") {
        existing.sandboxCount += 1;
      }
      existing.signalCount += s.signals?.length ?? 0;
      map.set(key, existing);
    }
    return Array.from(map.values()).sort((a, b) => {
      if (a.zone === UNCLASSIFIED_ZONE) return 1;
      if (b.zone === UNCLASSIFIED_ZONE) return -1;
      return a.zone.localeCompare(b.zone, "fr");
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

  const visibleNodeIdList = useMemo(
    () => visibleSurfaces.map((s) => s.id),
    [visibleSurfaces],
  );

  const visibleNotes = useMemo(() => {
    const allNotes = layout.notes ?? [];
    if (effectiveZone === "all") {
      return allNotes;
    }
    return allNotes.filter((note) => surfaceZoneKey(note.zone) === effectiveZone);
  }, [layout.notes, effectiveZone]);

  const noteIdSet = useMemo(
    () => new Set((layout.notes ?? []).map((n) => n.id)),
    [layout.notes],
  );

  const handleAddNote = useCallback(() => {
    const count = (layout.notes ?? []).length;
    const cascade = (count % 5) * 24;
    const selectedPos =
      selectedId && visibleSurfaceIds.has(selectedId)
        ? layout.nodes[selectedId]
        : undefined;
    const center = getFlowCenterRef.current?.() ?? null;
    const x = selectedPos
      ? selectedPos.x + ZONE_CARD_WIDTH + 32 + cascade
      : center
        ? Math.round(center.x - NOTE_NODE_WIDTH / 2 + cascade)
        : 120 + cascade;
    const y = selectedPos
      ? selectedPos.y + cascade
      : center
        ? Math.round(center.y - NOTE_NODE_HEIGHT / 2 + cascade)
        : 96 + cascade;
    const noteId = generateUlidId("note");
    void addCanvasNote({
      id: noteId,
      x,
      y,
      text: "",
      color: "amber",
      zone: effectiveZone === "all" ? undefined : effectiveZone,
      created_at: new Date().toISOString(),
    });
    requestFit("node", noteId);
  }, [layout.notes, layout.nodes, selectedId, visibleSurfaceIds, addCanvasNote, effectiveZone, requestFit]);

  const handleNoteTextChange = useCallback(
    (id: string, text: string) => {
      void updateCanvasNote(id, { text });
    },
    [updateCanvasNote],
  );

  const handleNoteColorChange = useCallback(
    (id: string, color: CanvasNoteColor) => {
      void updateCanvasNote(id, { color });
    },
    [updateCanvasNote],
  );

  const handleNoteDelete = useCallback(
    (id: string) => {
      void deleteCanvasNote(id);
    },
    [deleteCanvasNote],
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
    const surfaceNodes: Node[] = visibleSurfaces.map((surface, index) => {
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
        initialWidth: ZONE_CARD_WIDTH,
        initialHeight: ZONE_CARD_HEIGHT,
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
          onSelect: (id: string) => {
            setSelectedEdgeRef(null);
            selectEntity(id, true);
          },
        },
      };
    });

    const noteNodes: Node[] = visibleNotes.map((note) => {
      const normalizedColor: CanvasNoteColor =
        note.color === "amber" ||
        note.color === "blue" ||
        note.color === "green" ||
        note.color === "rose"
          ? note.color
          : "amber";
      return {
        id: note.id,
        type: "note",
        initialWidth: NOTE_NODE_WIDTH,
        initialHeight: NOTE_NODE_HEIGHT,
        position: { x: note.x, y: note.y },
        data: {
          id: note.id,
          text: note.text,
          color: normalizedColor,
          onChangeText: handleNoteTextChange,
          onChangeColor: handleNoteColorChange,
          onDelete: handleNoteDelete,
        },
      };
    });

    if (effectiveZone !== "all" || zoneCounts.length < 2) {
      return [...surfaceNodes, ...noteNodes];
    }

    const boundsByZone = new Map<
      string,
      { minX: number; minY: number; maxX: number; maxY: number; count: number }
    >();
    for (const node of surfaceNodes) {
      const surface = (node.data as { surface: (typeof visibleSurfaces)[number] }).surface;
      const zone = surfaceZoneKey(surface.zone);
      const x1 = node.position.x;
      const y1 = node.position.y;
      const x2 = x1 + ZONE_CARD_WIDTH;
      const y2 = y1 + ZONE_CARD_HEIGHT;
      const existing = boundsByZone.get(zone);
      if (!existing) {
        boundsByZone.set(zone, { minX: x1, minY: y1, maxX: x2, maxY: y2, count: 1 });
      } else {
        existing.minX = Math.min(existing.minX, x1);
        existing.minY = Math.min(existing.minY, y1);
        existing.maxX = Math.max(existing.maxX, x2);
        existing.maxY = Math.max(existing.maxY, y2);
        existing.count += 1;
      }
    }

    const zoneFrames: Node[] = Array.from(boundsByZone.entries()).map(([zone, b]) => ({
      id: `zone-frame:${zone}`,
      type: "zoneFrame",
      position: { x: b.minX - ZONE_PAD_X, y: b.minY - ZONE_PAD_TOP },
      zIndex: -1,
      selectable: false,
      draggable: false,
      focusable: false,
      connectable: false,
      className: "pointer-events-none",
      style: { pointerEvents: "none" },
      data: {
        zone,
        count: b.count,
        width: b.maxX - b.minX + ZONE_PAD_X * 2,
        height: b.maxY - b.minY + ZONE_PAD_TOP + ZONE_PAD_BOTTOM,
      },
    }));

    return [...zoneFrames, ...surfaceNodes, ...noteNodes];
  }, [
    visibleSurfaces,
    visibleNotes,
    effectiveZone,
    zoneCounts.length,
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
    handleNoteTextChange,
    handleNoteColorChange,
    handleNoteDelete,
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
        const isSelectedEdge = Boolean(
          selectedEdgeRef &&
            selectedEdgeRef.sourceId === surface.id &&
            selectedEdgeRef.edgeIndex === i,
        );
        if (isActiveTransition) {
          matchedActiveTransition = true;
        }
        const isDataImpact = edge.kind === "data_impact";
        result.push({
          id: `${surface.id}->${edge.target_id}-${i}`,
          source: surface.id,
          sourceHandle,
          target: edge.target_id,
          selected: isSelectedEdge,
          label: edge.trigger,
          interactionWidth: 20,
          data: { sourceId: surface.id, edgeIndex: i, isChrome },
          style: isActiveTransition || isSelectedEdge
            ? { stroke: "var(--p-brand-500)", strokeWidth: 2.5 }
            : isChrome
              ? {
                  stroke: "var(--outline-med)",
                  strokeWidth: 1,
                  strokeDasharray: "4 4",
                  opacity: 0.6,
                }
              : isDataImpact
                ? {
                    stroke: "var(--p-info-600)",
                    strokeWidth: 1.75,
                    strokeDasharray: "5 3",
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
  }, [visibleSurfaces, visibleSurfaceIds, hideChromeEdges, prevStep, activeStep, selectedEdgeRef]);

  function handleNodesChange(changes: NodeChange[]) {
    for (const change of changes) {
      if (change.type === "position" && change.position && !change.dragging) {
        if (change.id.startsWith("zone-frame:")) {
          continue;
        }
        const { id, position } = change;
        if (debounceRef.current) {
          window.clearTimeout(debounceRef.current);
        }
        debounceRef.current = window.setTimeout(() => {
          if (noteIdSet.has(id)) {
            void updateCanvasNote(id, { x: position.x, y: position.y });
          } else {
            void updateNodePosition(id, position.x, position.y);
          }
        }, 250);
      }
    }
  }

  const handleNodeDragStart: OnNodeDrag = (_event, node) => {
    if (node.id.startsWith("zone-frame:")) {
      return;
    }
    dragStartPosRef.current.set(node.id, { x: node.position.x, y: node.position.y });
  };

  const handleNodeDragStop: OnNodeDrag = (_event, node) => {
    if (node.id.startsWith("zone-frame:")) {
      return;
    }
    const before = dragStartPosRef.current.get(node.id);
    dragStartPosRef.current.delete(node.id);
    const after = { x: node.position.x, y: node.position.y };
    if (before && (Math.abs(after.x - before.x) > 1 || Math.abs(after.y - before.y) > 1)) {
      if (debounceRef.current) {
        window.clearTimeout(debounceRef.current);
        debounceRef.current = null;
      }
      if (noteIdSet.has(node.id)) {
        void updateCanvasNote(node.id, { x: after.x, y: after.y });
      } else {
        pushHistory({ kind: "position", id: node.id, before, after });
        void updateNodePosition(node.id, after.x, after.y);
      }
    }
  };

  function handleConnect(connection: Connection) {
    const { source, target, sourceHandle } = connection;
    if (!source || !target || source === target) {
      return;
    }
    const sourceSurface = surfaces.find((s) => s.id === source);
    if (!sourceSurface) {
      return;
    }
    const fromState = parseSourceStateHandle(sourceHandle);
    const isDuplicate = sourceSurface.edges.some(
      (edge) =>
        edge.target_id === target &&
        edge.kind === "navigation" &&
        (edge.from_state ?? "normal") === fromState,
    );
    if (isDuplicate) {
      return;
    }
    const nextEdge: SurfaceEdge = {
      target_id: target,
      kind: "navigation",
      trigger: "Navigation",
      from_state: fromState,
      to_state: "normal",
      preserves_context: false,
    };
    const before = sourceSurface.edges;
    const after = [...before, nextEdge];
    pushHistory({ kind: "edges", id: sourceSurface.id, before, after });
    void updateSurface({ ...sourceSurface, edges: after });
  }

  function handleEdgeClick(event: React.MouseEvent, edge: Edge) {
    const data = edge.data as
      | { sourceId?: string; edgeIndex?: number; isChrome?: boolean }
      | undefined;
    if (!data || data.isChrome || typeof data.sourceId !== "string" || typeof data.edgeIndex !== "number") {
      return;
    }
    event.stopPropagation();
    const containerRect = canvasContainerRef.current?.getBoundingClientRect();
    let position: { x: number; y: number } | null = null;
    if (containerRect) {
      const popoverW = 288;
      const popoverH = 220;
      const rawX = event.clientX - containerRect.left + 12;
      const rawY = event.clientY - containerRect.top + 12;
      position = {
        x: Math.max(12, Math.min(rawX, containerRect.width - popoverW - 12)),
        y: Math.max(56, Math.min(rawY, containerRect.height - popoverH - 12)),
      };
    }
    setSelectedEdgeRef({
      sourceId: data.sourceId,
      edgeIndex: data.edgeIndex,
      position,
    });
  }

  const jumpMatches = useMemo(() => {
    const q = jumpQuery.trim().toLowerCase();
    const filtered = q
      ? surfaces.filter(
          (s) =>
            s.title.toLowerCase().includes(q) ||
            (s.code_binding?.route_pattern?.toLowerCase().includes(q) ?? false) ||
            (s.zone?.toLowerCase().includes(q) ?? false),
        )
      : surfaces;
    return filtered.slice(0, 8);
  }, [surfaces, jumpQuery]);

  function handleJumpToSurface(surfaceId: string) {
    const target = surfaces.find((s) => s.id === surfaceId);
    if (!target) {
      return;
    }
    if (effectiveZone !== "all" && surfaceZoneKey(target.zone) !== effectiveZone) {
      setSelectedZone("all");
    }
    setSelectedEdgeRef(null);
    selectEntity(target.id, true);
    requestFit("node", target.id);
    setJumpQuery("");
    setJumpOpen(false);
  }

  async function handleCreateGhost(e: React.FormEvent) {
    e.preventDefault();
    if (!title.trim()) {
      return;
    }
    const now = new Date().toISOString();
    const newId = generateUlidId("surf");
    const created = await createSurface({
      id: newId,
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
      signals: [],
      dom_probe_findings: [],
      validated_refs: {},
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
    });
    const createdId = created?.id ?? newId;
    setTitle("");
    setSummary("");
    setKind("page");
    dialogRef.current?.close();
    if (effectiveZone !== "all") {
      setSelectedZone("all");
    }
    selectEntity(createdId, true);
    requestFit("node", createdId);
  }

  const firstScenarioWithSteps = scenarios.find((s) => s.steps.length > 0) ?? null;

  return (
    <div className="flex h-full w-full flex-col" style={{ backgroundColor: "var(--surface-s1)" }}>
      {/* Compact wrappable toolbar: zone pills, quick jump, undo/redo, layout, chrome toggle */}
      <div
        className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-3 py-2"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-low)",
        }}
      >
        <div
          role="group"
          aria-label="Filtrer par zone"
          className="flex min-w-0 flex-wrap items-center gap-1"
        >
          <button
            type="button"
            aria-pressed={effectiveZone === "all"}
            onClick={() => setSelectedZone("all")}
            className="inline-flex shrink-0 items-center gap-1 rounded-[7px] border px-2 py-0.5 text-[11px] font-medium transition-colors max-sm:min-h-[44px] max-sm:min-w-[44px] max-sm:justify-center"
            style={{
              backgroundColor:
                effectiveZone === "all" ? "var(--brand-tint)" : "var(--surface-s1)",
              borderColor:
                effectiveZone === "all" ? "var(--brand-border)" : "var(--outline-low)",
              color: effectiveZone === "all" ? "var(--brand-text)" : "var(--text-med)",
            }}
          >
            <span>Toutes</span>
            <span className="tabular-nums font-mono-code text-[10px]">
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
                className="inline-flex shrink-0 items-center gap-1 rounded-[7px] border px-2 py-0.5 text-[11px] font-medium transition-colors max-sm:min-h-[44px] max-sm:min-w-[44px] max-sm:justify-center"
                style={{
                  backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s1)",
                  borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                  color: active ? "var(--brand-text)" : "var(--text-med)",
                }}
              >
                <span>{zone}</span>
                <span className="tabular-nums font-mono-code text-[10px]">
                  {count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {(() => {
            const hubConnected = Boolean(hubStatus?.connected);
            const leaseCount = hubStatus?.active_leases?.length ?? 0;
            const collisionCount =
              (hubStatus?.collision_matrix?.length ?? 0) +
              (hubStatus?.recent_collisions?.length ?? 0);
            const hubTone = !hubConnected
              ? "neutral"
              : collisionCount > 0
                ? "warning"
                : "success";
            const hubLabel = !hubConnected
              ? "Hub: mode local-first"
              : collisionCount > 0
                ? `Hub Live · ${leaseCount} lease${leaseCount > 1 ? "s" : ""} · ${collisionCount} collision${collisionCount > 1 ? "s" : ""}`
                : `Hub Live · ${leaseCount} lease${leaseCount > 1 ? "s" : ""}`;
            return (
              <button
                type="button"
                onClick={() => setHubDrawerOpen(true)}
                title="Ouvrir le radar live routeloom-hub (leases sémantiques, collisions et ordre de merge)."
                className="inline-flex shrink-0 cursor-pointer items-center rounded-full focus:outline-none focus-visible:ring-2 max-sm:min-h-[44px] max-sm:min-w-[44px] max-sm:justify-center"
              >
                <Chip tone={hubTone} dot className="px-2 py-0.5 text-[10px]">
                  {hubLabel}
                </Chip>
              </button>
            );
          })()}

          <Button
            variant={zoneOverviewOpen ? "primary" : "secondary"}
            size="xs"
            aria-pressed={zoneOverviewOpen}
            onClick={() => setZoneOverviewOpen((v) => !v)}
            className="shrink-0"
            title="Afficher un aperçu synthétique de toutes les zones (idéal pour 60–300+ surfaces)"
          >
            <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Vue Multi-Domaines (Zones)</span>
          </Button>

          {/* Quick node jump */}
          <div className="relative">
            <Search
              className="pointer-events-none absolute left-2 top-1/2 h-3 w-3 -translate-y-1/2"
              style={{ color: "var(--text-low)" }}
              aria-hidden="true"
            />
            <input
              type="search"
              value={jumpQuery}
              aria-label="Aller à une page"
              placeholder="Aller à une page…"
              onFocus={() => setJumpOpen(true)}
              onBlur={() => window.setTimeout(() => setJumpOpen(false), 140)}
              onChange={(e) => {
                setJumpQuery(e.target.value);
                setJumpOpen(true);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && jumpMatches.length > 0) {
                  e.preventDefault();
                  handleJumpToSurface(jumpMatches[0].id);
                } else if (e.key === "Escape") {
                  setJumpOpen(false);
                }
              }}
              className="at-input h-7 w-40 pl-7 pr-2 text-[11px] sm:w-44"
            />
            {jumpOpen && jumpMatches.length > 0 && (
              <ul
                role="listbox"
                aria-label="Pages correspondantes"
                className="absolute right-0 top-8 z-40 max-h-60 w-64 overflow-y-auto rounded-[10px] border p-1"
                style={{
                  backgroundColor: "var(--surface-s0)",
                  borderColor: "var(--outline-med)",
                  boxShadow: "var(--shadow-dialog)",
                }}
              >
                {jumpMatches.map((item) => (
                  <li key={item.id} role="option" aria-selected={selectedId === item.id}>
                    <button
                      type="button"
                      onMouseDown={(e) => {
                        e.preventDefault();
                        handleJumpToSurface(item.id);
                      }}
                      className="flex w-full cursor-pointer items-center justify-between gap-2 rounded-[7px] px-2 py-1.5 text-left text-[11px] transition-colors hover:bg-[var(--surface-s2)]"
                    >
                      <span className="truncate font-medium" style={{ color: "var(--text-high)" }}>
                        {item.title}
                      </span>
                      {item.code_binding?.route_pattern && (
                        <code
                          className="font-mono-code max-w-24 truncate text-[10px]"
                          style={{ color: "var(--text-low)" }}
                        >
                          {item.code_binding.route_pattern}
                        </code>
                      )}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>

          <div
            className="inline-flex items-center rounded-[8px] border"
            style={{ borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s1)" }}
          >
            <Button
              variant="ghost"
              size="xs"
              disabled={history.past.length === 0}
              onClick={handleUndo}
              aria-label="Annuler"
              title="Annuler (⌘Z / Ctrl+Z)"
              className="px-1.5"
            >
              <Undo2 className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
            <Button
              variant="ghost"
              size="xs"
              disabled={history.future.length === 0}
              onClick={handleRedo}
              aria-label="Rétablir"
              title="Rétablir (⌘⇧Z / Ctrl+Shift+Z)"
              className="px-1.5"
            >
              <Redo2 className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
          </div>

          <Button
            variant="secondary"
            size="xs"
            onClick={handleAddNote}
            className="shrink-0"
            title="Ajouter une note adhésive sur le Canvas"
          >
            <StickyNote className="h-3.5 w-3.5" aria-hidden="true" />
            <span>+ Note</span>
          </Button>
          <Button
            variant="secondary"
            size="xs"
            disabled={reorganizing || visibleSurfaces.length === 0}
            onClick={() => {
              setReorganizing(true);
              void applyFlowLayout(effectiveZone === "all" ? undefined : effectiveZone)
                .then(() => requestFit("all"))
                .finally(() => setReorganizing(false));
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
                {hideChromeEdges
                  ? `${visibleChromeEdges} masqué${visibleChromeEdges > 1 ? "s" : ""}`
                  : visibleChromeEdges}
              </Chip>
            )}
          </Button>
        </div>
      </div>

      {zoneOverviewOpen && (
        <section
          aria-label="Vue Multi-Domaines (Zones)"
          className="shrink-0 border-b px-3 py-2.5"
          style={{
            backgroundColor: "var(--surface-s0)",
            borderColor: "var(--outline-med)",
          }}
        >
          <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <LayoutGrid
                className="h-3.5 w-3.5"
                style={{ color: "var(--brand-text)" }}
                aria-hidden="true"
              />
              <span
                className="text-xs font-semibold"
                style={{ color: "var(--text-high)" }}
              >
                Vue Multi-Domaines (Zones)
              </span>
              <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {zoneSummaries.length} zone{zoneSummaries.length > 1 ? "s" : ""} ·{" "}
                {surfaces.length} surface{surfaces.length > 1 ? "s" : ""}
              </Chip>
            </div>
            <div className="flex items-center gap-1.5">
              {effectiveZone !== "all" && (
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => {
                    setSelectedZone("all");
                    requestFit("all");
                  }}
                >
                  Afficher toutes les zones
                </Button>
              )}
              <Button
                variant="ghost"
                size="xs"
                aria-label="Fermer la vue multi-domaines"
                onClick={() => setZoneOverviewOpen(false)}
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
              </Button>
            </div>
          </div>

          {zoneSummaries.length === 0 ? (
            <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
              Aucune zone disponible.
            </p>
          ) : (
            <div className="grid max-h-48 grid-cols-2 gap-2 overflow-y-auto sm:grid-cols-3 lg:grid-cols-5">
              {zoneSummaries.map((item) => {
                const active = effectiveZone === item.zone;
                return (
                  <button
                    key={item.zone}
                    type="button"
                    aria-pressed={active}
                    onClick={() => {
                      setSelectedZone(item.zone);
                      requestFit("all");
                    }}
                    className="flex cursor-pointer flex-col gap-1.5 rounded-[10px] border p-2.5 text-left transition-colors"
                    style={{
                      backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s1)",
                      borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                    }}
                  >
                    <div className="flex items-center justify-between gap-1.5">
                      <code
                        className="font-mono-code truncate text-[11px] font-semibold"
                        style={{ color: active ? "var(--brand-text)" : "var(--text-high)" }}
                      >
                        {item.zone}
                      </code>
                      <Chip
                        tone={active ? "brand" : "neutral"}
                        mono
                        className="tabular-nums shrink-0 px-1.5 py-0 text-[10px]"
                      >
                        {item.surfaceCount}
                      </Chip>
                    </div>
                    <div
                      className="tabular-nums flex flex-wrap items-center gap-1.5 text-[10px]"
                      style={{ color: "var(--text-med)" }}
                    >
                      <span>
                        {item.surfaceCount} surface{item.surfaceCount > 1 ? "s" : ""}
                      </span>
                      {item.sandboxCount > 0 ? (
                        <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                          {item.sandboxCount} sandbox
                        </Chip>
                      ) : (
                        <span style={{ color: "var(--text-low)" }}>0 sandbox</span>
                      )}
                      {item.signalCount > 0 ? (
                        <Chip tone="warning" className="px-1.5 py-0 text-[10px]">
                          {item.signalCount} signal{item.signalCount > 1 ? "s" : ""}
                        </Chip>
                      ) : (
                        <span style={{ color: "var(--text-low)" }}>0 signal</span>
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </section>
      )}

      <div ref={canvasContainerRef} className="relative min-h-0 flex-1">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          nodeTypes={NODE_TYPES}
          connectionMode={ConnectionMode.Loose}
          onNodesChange={handleNodesChange}
          onNodeDragStart={handleNodeDragStart}
          onNodeDragStop={handleNodeDragStop}
          onConnect={handleConnect}
          onEdgeClick={handleEdgeClick}
          onPaneClick={() => setSelectedEdgeRef(null)}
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
          <MiniMap
            pannable
            zoomable
            bgColor="var(--surface-s0)"
            maskColor="color-mix(in srgb, var(--surface-s2) 65%, transparent)"
            nodeColor={(node) => {
              if (node.type === "zoneFrame") {
                return "transparent";
              }
              if (node.type === "note") {
                return "var(--p-warning-500)";
              }
              if (node.selected) {
                return "var(--p-brand-500)";
              }
              const data = node.data as { isStale?: boolean; isImpacted?: boolean } | undefined;
              if (data?.isStale || data?.isImpacted) {
                return "var(--warning-dot)";
              }
              return "var(--p-gray-400)";
            }}
            nodeStrokeColor={(node) =>
              node.type === "zoneFrame" ? "transparent" : "var(--outline-high)"
            }
            style={{
              border: "1px solid var(--outline-med)",
              borderRadius: 12,
              boxShadow: "var(--shadow-e2)",
            }}
          />
          <CanvasViewportController
            walkthroughSurfaceId={activeStep?.surface_id ?? null}
            effectiveZone={effectiveZone}
            visibleNodeIds={visibleNodeIdList}
            fitRequest={fitRequest}
            containerRef={canvasContainerRef}
            getFlowCenterRef={getFlowCenterRef}
          />
        </ReactFlow>

        {selectedEdgeDetails && (
          <CanvasEdgePopover
            sourceTitle={selectedEdgeDetails.sourceSurface.title}
            targetTitle={
              selectedEdgeDetails.targetSurface?.title ?? selectedEdgeDetails.edge.target_id
            }
            edge={selectedEdgeDetails.edge}
            position={selectedEdgeRef?.position ?? null}
            onSave={handleSaveSelectedEdge}
            onDelete={handleDeleteSelectedEdge}
            onClose={() => setSelectedEdgeRef(null)}
          />
        )}

        {/* Top floating Persona Lens & Walkthrough trigger */}
        <div
          className="absolute left-4 top-4 z-10 flex max-w-[calc(100%-2rem)] flex-wrap items-center gap-2 rounded-[12px] border p-1.5"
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

          <div
            className="h-4 w-px"
            style={{ backgroundColor: "var(--outline-med)" }}
            aria-hidden="true"
          />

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
                <span
                  className="font-display text-sm font-semibold"
                  style={{ color: "var(--text-high)" }}
                >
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
                <div
                  className="text-[10px] font-semibold uppercase tracking-wide"
                  style={{ color: "var(--text-low)" }}
                >
                  Surface · État {activeStep.state}
                </div>
                <div className="mt-0.5 text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                  {activeStepSurface?.title ?? activeStep.surface_id}
                  {activeStepSurface?.code_binding?.route_pattern && (
                    <code
                      className="font-mono-code ml-1.5 text-[10px]"
                      style={{ color: "var(--text-med)" }}
                    >
                      {activeStepSurface.code_binding.route_pattern}
                    </code>
                  )}
                </div>
                <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                  <InlineMarkdown text={activeStep.action || "Action humaine non renseignée"} />
                </p>
              </div>
              <div
                className="rounded-[10px] border p-2.5"
                style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
              >
                <div
                  className="text-[10px] font-semibold uppercase tracking-wide"
                  style={{ color: "var(--text-low)" }}
                >
                  Résultat attendu
                </div>
                <p className="mt-0.5 text-xs" style={{ color: "var(--text-high)" }}>
                  <InlineMarkdown text={activeStep.expected_outcome || "Non renseigné"} />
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
                <InfoNote
                  tone="warning"
                  icon={<AlertTriangle className="h-3.5 w-3.5" />}
                  className="py-2"
                >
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
              <ScanSearch
                className="h-3.5 w-3.5"
                style={{ color: "var(--text-med)" }}
                aria-hidden="true"
              />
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

      <HubRadarDrawer
        open={hubDrawerOpen}
        status={hubStatus}
        onStatusChange={setHubStatus}
        onClose={() => setHubDrawerOpen(false)}
      />
    </div>
  );
}
