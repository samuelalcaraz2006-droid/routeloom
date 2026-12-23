import { Handle, Position, useStore, type NodeProps } from "@xyflow/react";
import type { StateCoverage, Surface, SurfaceStateKey } from "../generated";

export const SURFACE_STATES: SurfaceStateKey[] = [
  "normal",
  "empty",
  "loading",
  "error",
  "unauthorized",
];

const STATE_LABELS: Record<SurfaceStateKey, string> = {
  normal: "Normal",
  empty: "Vide",
  loading: "Chargement",
  error: "Erreur",
  unauthorized: "Non autorisé",
};

export interface SurfaceNodeData extends Record<string, unknown> {
  surface: Surface;
  isStale: boolean;
  isImpacted: boolean;
  isExpanded: boolean;
  onToggleExpand: (id: string) => void;
  onSelect: (id: string) => void;
}

function stateDotColor(coverage: StateCoverage): string {
  switch (coverage) {
    case "covered":
      return "var(--accent-sage)";
    case "draft":
      return "var(--accent-indigo)";
    case "na":
      return "var(--accent-muted)";
    case "missing":
      return "var(--accent-amber)";
  }
}

export function SurfaceNode({ data, selected }: NodeProps) {
  const nodeData = data as SurfaceNodeData;
  const zoom = useStore((s) => s.transform[2]);
  const { surface, isStale, isImpacted, isExpanded, onToggleExpand, onSelect } = nodeData;

  const mode: "macro" | "atelier" | "focus" =
    isExpanded || zoom > 1.1 ? "focus" : zoom <= 0.5 ? "macro" : "atelier";

  const highlighted = isStale || isImpacted;
  const borderColor = highlighted
    ? "var(--accent-amber)"
    : selected
      ? "var(--accent-indigo)"
      : "var(--border-subtle)";

  return (
    <div
      data-surface-id={surface.id}
      data-zoom-mode={mode}
      onClick={() => onSelect(surface.id)}
      className="relative min-w-52 max-w-64 rounded-lg border px-3 py-2.5 text-left"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor,
        borderStyle: surface.status === "ghost" ? "dashed" : "solid",
        boxShadow: highlighted ? "0 0 0 3px color-mix(in srgb, var(--accent-amber) 22%, transparent)" : "none",
      }}
    >
      {/* Target handle */}
      <Handle
        type="target"
        position={Position.Left}
        style={{ background: "var(--border-subtle)", width: 7, height: 7 }}
      />

      {mode === "macro" ? (
        <div className="flex items-center justify-between gap-2">
          <span className="truncate text-sm font-medium">{surface.title}</span>
          {highlighted && (
            <span
              className="h-2.5 w-2.5 shrink-0 rounded-full"
              style={{ backgroundColor: "var(--accent-amber)" }}
              aria-label="À réconcilier"
            />
          )}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          <div className="flex items-start justify-between gap-2">
            <span className="text-xs font-semibold leading-snug">{surface.title}</span>
            <span
              className="shrink-0 rounded px-1.5 py-0.5 text-[10px] font-medium"
              style={{
                backgroundColor: "var(--bg-canvas)",
                color:
                  surface.status === "ghost"
                    ? "var(--accent-muted)"
                    : "var(--text-secondary)",
              }}
            >
              {surface.status === "ghost" ? "Fantôme" : surface.fidelity}
            </span>
          </div>

          {surface.code_binding?.route_pattern && (
            <code
              className="font-mono-code truncate text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              {surface.code_binding.route_pattern}
            </code>
          )}

          {mode === "atelier" ? (
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-1" aria-label="Couverture des 5 états">
                {SURFACE_STATES.map((key) => (
                  <span
                    key={key}
                    title={`${STATE_LABELS[key]}: ${surface.states[key]}`}
                    className="h-2 w-2 rounded-full"
                    style={{ backgroundColor: stateDotColor(surface.states[key]) }}
                  />
                ))}
              </div>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleExpand(surface.id);
                }}
                className="text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                Déplier
              </button>
            </div>
          ) : (
            <div className="flex flex-col gap-1 border-t pt-2" style={{ borderColor: "var(--border-subtle)" }}>
              {SURFACE_STATES.map((key) => (
                <div
                  key={key}
                  className="flex items-center justify-between text-[11px]"
                >
                  <span>{STATE_LABELS[key]}</span>
                  <span className="flex items-center gap-1.5" style={{ color: "var(--text-secondary)" }}>
                    <span>{surface.states[key]}</span>
                    <span
                      className="h-2 w-2 rounded-full"
                      style={{ backgroundColor: stateDotColor(surface.states[key]) }}
                    />
                  </span>
                </div>
              ))}
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleExpand(surface.id);
                }}
                className="mt-1 self-end text-[11px] font-medium"
                style={{ color: "var(--text-secondary)" }}
              >
                Replier
              </button>
            </div>
          )}

          {highlighted && (
            <span
              className="text-[11px] font-medium"
              style={{ color: "var(--accent-amber)" }}
            >
              {isImpacted ? "Impact Blast Radius" : "À réconcilier"}
            </span>
          )}
        </div>
      )}

      {/* Permanent 5 state handles so edges never detach when collapsed */}
      {SURFACE_STATES.map((key, index) => (
        <Handle
          key={key}
          id={`state:${key}`}
          type="source"
          position={Position.Right}
          style={{
            top: `${20 + index * 15}%`,
            width: 6,
            height: 6,
            opacity: mode === "focus" ? 1 : 0.25,
            background: stateDotColor(surface.states[key]),
          }}
        />
      ))}
    </div>
  );
}
