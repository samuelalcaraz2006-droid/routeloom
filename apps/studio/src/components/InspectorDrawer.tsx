import { CheckCircle2, ClipboardCopy, X } from "lucide-react";
import type { StateCoverage, SurfaceStateKey } from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { SURFACE_STATES } from "./SurfaceNode";

const COVERAGE_OPTIONS: StateCoverage[] = ["missing", "draft", "covered", "na"];

export function InspectorDrawer() {
  const inspectorOpen = useStudioStore((s) => s.inspectorOpen);
  const selectedId = useStudioStore((s) => s.selectedId);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const statuses = useStudioStore((s) => s.statuses);
  const setInspectorOpen = useStudioStore((s) => s.setInspectorOpen);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const reconcileSurface = useStudioStore((s) => s.reconcileSurface);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);

  if (!inspectorOpen || !selectedId) {
    return null;
  }

  const surface = surfaces.find((s) => s.id === selectedId);
  const decision = decisions.find((d) => d.id === selectedId);
  const stale = statuses[selectedId];
  const isStale = stale?.state === "stale";

  if (!surface && !decision) {
    return null;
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

  return (
    <aside
      aria-label="Inspecteur d'élément"
      className="flex h-full w-80 shrink-0 flex-col border-l"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div
        className="flex h-11 shrink-0 items-center justify-between border-b px-4"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <span className="truncate text-xs font-semibold">
          {surface ? surface.title : decision?.code}
        </span>
        <button
          type="button"
          onClick={() => setInspectorOpen(false)}
          aria-label="Fermer l'inspecteur"
          className="inline-flex h-7 w-7 items-center justify-center rounded-md"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <div className="flex-1 space-y-5 overflow-y-auto p-4 text-xs">
        {isStale && (
          <div
            className="rounded-lg border p-3"
            style={{ borderColor: "var(--accent-amber)" }}
          >
            <p className="font-semibold" style={{ color: "var(--accent-amber)" }}>
              À réconcilier ({stale.reasons.length})
            </p>
            {surface && (
              <button
                type="button"
                onClick={() => void reconcileSurface(surface.id)}
                className="mt-2 inline-flex min-h-7 items-center gap-1 rounded-md px-2.5 text-xs font-medium text-white"
                style={{ backgroundColor: "var(--accent-amber)" }}
              >
                <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Réconcilier</span>
              </button>
            )}
          </div>
        )}

        {surface && (
          <>
            <div>
              <p className="font-medium" style={{ color: "var(--text-secondary)" }}>
                Route
              </p>
              <p className="font-mono-code mt-1">
                {surface.code_binding?.route_pattern ?? "Non liée au code"}
              </p>
            </div>

            {surface.summary && (
              <div>
                <p className="font-medium" style={{ color: "var(--text-secondary)" }}>
                  Intention
                </p>
                <p className="mt-1 leading-relaxed">{surface.summary}</p>
              </div>
            )}

            <div>
              <p className="mb-2 font-medium" style={{ color: "var(--text-secondary)" }}>
                États de la Surface
              </p>
              <div className="space-y-2">
                {SURFACE_STATES.map((key) => (
                  <div key={key} className="flex items-center justify-between gap-2">
                    <label htmlFor={`state-select-${key}`} className="capitalize">
                      {key}
                    </label>
                    <select
                      id={`state-select-${key}`}
                      value={surface.states[key]}
                      onChange={(e) =>
                        void handleStateChange(key, e.target.value as StateCoverage)
                      }
                      className="rounded border px-2 py-1 text-xs"
                      style={{
                        backgroundColor: "var(--bg-canvas)",
                        borderColor: "var(--border-subtle)",
                      }}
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
          </>
        )}

        {decision && (
          <div>
            <p className="font-medium" style={{ color: "var(--text-secondary)" }}>
              Énoncé
            </p>
            <p className="mt-1 leading-relaxed">{decision.statement}</p>
          </div>
        )}

        <div className="border-t pt-4" style={{ borderColor: "var(--border-subtle)" }}>
          <button
            type="button"
            onClick={() => void copyContextPack(selectedId)}
            className="inline-flex min-h-8 w-full items-center justify-center gap-1.5 rounded-md border px-3 text-xs font-medium"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Copier Pack N2</span>
          </button>
        </div>
      </div>
    </aside>
  );
}
