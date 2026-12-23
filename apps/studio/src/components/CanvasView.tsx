import { useMemo, useRef, useState } from "react";
import {
  Background,
  BackgroundVariant,
  Controls,
  ReactFlow,
  type Edge,
  type Node,
  type NodeChange,
} from "@xyflow/react";
import { AlertTriangle, Plus, ScanSearch, X } from "lucide-react";
import type { SurfaceKind } from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { SurfaceNode } from "./SurfaceNode";
import { Button, InfoNote } from "./ui";

const NODE_TYPES = { surface: SurfaceNode };

export function CanvasView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const statuses = useStudioStore((s) => s.statuses);
  const layout = useStudioStore((s) => s.layout);
  const selectedId = useStudioStore((s) => s.selectedId);
  const blastRadius = useStudioStore((s) => s.blastRadius);
  const clearBlastRadius = useStudioStore((s) => s.clearBlastRadius);
  const expandedSurfaceIds = useStudioStore((s) => s.expandedSurfaceIds);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const toggleSurfaceExpanded = useStudioStore((s) => s.toggleSurfaceExpanded);
  const updateNodePosition = useStudioStore((s) => s.updateNodePosition);
  const createSurface = useStudioStore((s) => s.createSurface);
  const runScan = useStudioStore((s) => s.runScan);

  const dialogRef = useRef<HTMLDialogElement>(null);
  const [title, setTitle] = useState("");
  const [summary, setSummary] = useState("");
  const [kind, setKind] = useState<SurfaceKind>("page");

  const impactedSet = useMemo(() => {
    const set = new Set<string>();
    if (blastRadius) {
      for (const item of blastRadius.impacted) {
        set.add(item.id);
      }
    }
    return set;
  }, [blastRadius]);

  const nodes: Node[] = useMemo(() => {
    return surfaces.map((surface, index) => {
      const pos = layout.nodes[surface.id];
      const col = index % 4;
      const row = Math.floor(index / 4);
      const stale = statuses[surface.id]?.state === "stale";
      return {
        id: surface.id,
        type: "surface",
        selected: selectedId === surface.id,
        position: {
          x: pos ? pos.x : col * 360 + 60,
          y: pos ? pos.y : row * 220 + 60,
        },
        data: {
          surface,
          isStale: stale,
          isImpacted: impactedSet.has(surface.id),
          isExpanded: Boolean(expandedSurfaceIds[surface.id]),
          onToggleExpand: toggleSurfaceExpanded,
          onSelect: (id: string) => selectEntity(id, true),
        },
      };
    });
  }, [
    surfaces,
    layout,
    statuses,
    selectedId,
    impactedSet,
    expandedSurfaceIds,
    toggleSurfaceExpanded,
    selectEntity,
  ]);

  const edges: Edge[] = useMemo(() => {
    const result: Edge[] = [];
    for (const surface of surfaces) {
      for (let i = 0; i < surface.edges.length; i += 1) {
        const edge = surface.edges[i];
        const sourceHandle = `state:${edge.from_state ?? "normal"}`;
        result.push({
          id: `${surface.id}->${edge.target_id}-${i}`,
          source: surface.id,
          sourceHandle,
          target: edge.target_id,
          label: edge.trigger,
          style: { stroke: "var(--outline-high)", strokeWidth: 1.5 },
          labelStyle: { fontSize: 10, fill: "var(--text-med)" },
          labelBgStyle: { fill: "var(--surface-s0)", fillOpacity: 0.94 },
          labelBgPadding: [6, 3],
          labelBgBorderRadius: 6,
        });
      }
    }
    return result;
  }, [surfaces]);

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

  return (
    <div className="relative h-full w-full" style={{ backgroundColor: "var(--surface-s1)" }}>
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
      </ReactFlow>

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

        <Button variant="secondary" size="sm" onClick={() => void runScan()}>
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
          {surfaces.length} surface{surfaces.length > 1 ? "s" : ""}
        </span>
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
