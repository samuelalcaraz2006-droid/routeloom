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
import { Plus, ScanSearch } from "lucide-react";
import type { SurfaceKind } from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { SurfaceNode } from "./SurfaceNode";

const NODE_TYPES = { surface: SurfaceNode };

export function CanvasView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const statuses = useStudioStore((s) => s.statuses);
  const layout = useStudioStore((s) => s.layout);
  const selectedId = useStudioStore((s) => s.selectedId);
  const blastRadius = useStudioStore((s) => s.blastRadius);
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
          x: pos ? pos.x : col * 290 + 60,
          y: pos ? pos.y : row * 190 + 60,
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
          style: { stroke: "var(--border-subtle)", strokeWidth: 1.5 },
          labelStyle: { fontSize: 10, fill: "var(--text-secondary)" },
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
    <div className="relative h-full w-full" style={{ backgroundColor: "var(--bg-canvas)" }}>
      <ReactFlow
        nodes={nodes}
        edges={edges}
        nodeTypes={NODE_TYPES}
        onNodesChange={handleNodesChange}
        fitView
        minZoom={0.25}
        maxZoom={2}
        proOptions={{ hideAttribution: true }}
      >
        <Background
          variant={BackgroundVariant.Dots}
          gap={20}
          size={1}
          color="var(--border-subtle)"
        />
        <Controls showInteractive={false} />
      </ReactFlow>

      <div className="absolute bottom-4 left-14 z-10 flex items-center gap-2">
        <button
          type="button"
          onClick={() => dialogRef.current?.showModal()}
          className="inline-flex min-h-8 items-center gap-1.5 rounded-lg border px-3 text-xs font-medium"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-primary)",
          }}
        >
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Surface fantôme</span>
        </button>

        <button
          type="button"
          onClick={() => void runScan()}
          className="inline-flex min-h-8 items-center gap-1.5 rounded-lg border px-3 text-xs font-medium"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <ScanSearch className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Scanner</span>
        </button>
      </div>

      <dialog ref={dialogRef} aria-labelledby="new-surface-title">
        <form onSubmit={(e) => void handleCreateGhost(e)} className="flex flex-col gap-4 p-6">
          <h1 id="new-surface-title" className="text-base font-semibold">
            Nouvelle Surface fantôme
          </h1>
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
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--border-subtle)",
              }}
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
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--border-subtle)",
              }}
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
              rows={2}
              value={summary}
              onChange={(e) => setSummary(e.target.value)}
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor: "var(--border-subtle)",
              }}
            />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => dialogRef.current?.close()}
              className="min-h-8 rounded-md border px-3 text-xs font-medium"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              Annuler
            </button>
            <button
              type="submit"
              className="min-h-8 rounded-md px-3.5 text-xs font-medium text-white"
              style={{ backgroundColor: "var(--accent-indigo)" }}
            >
              Créer
            </button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
