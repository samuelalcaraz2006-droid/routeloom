import { AlertTriangle, CheckCircle2, ClipboardCopy, X } from "lucide-react";
import type { StateCoverage, SurfaceStateKey } from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { SURFACE_STATES } from "./SurfaceNode";
import { Button, Chip, InfoNote } from "./ui";

const COVERAGE_OPTIONS: StateCoverage[] = ["missing", "draft", "covered", "na"];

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
            </div>

            {surface.summary && (
              <div>
                <p
                  className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Intention
                </p>
                <p className="text-pretty mt-1.5 leading-relaxed" style={{ color: "var(--text-med)" }}>
                  {surface.summary}
                </p>
              </div>
            )}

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
