import { Handle, Position, useStore, type NodeProps } from "@xyflow/react";
import { Activity, ChevronDown, ChevronUp, MonitorSmartphone } from "lucide-react";
import type { PersonaAccessLevel, StateCoverage, Surface, SurfaceStateKey } from "../generated";
import { Chip, type Tone } from "./ui";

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
  parityScore?: number | null;
  personaAccess?: PersonaAccessLevel | null;
  walkthroughState?: "active" | "visited" | "dimmed" | null;
  walkthroughStepLabel?: string | null;
  onToggleExpand: (id: string) => void;
  onSelect: (id: string) => void;
}

const PERSONA_ACCESS_BADGE: Record<
  Exclude<PersonaAccessLevel, "allowed">,
  { label: string; tone: Tone }
> = {
  restricted: { label: "Limité", tone: "info" },
  paid: { label: "Payant", tone: "brand" },
  blocked: { label: "Bloqué", tone: "danger" },
};

function stateDotColor(coverage: StateCoverage): string {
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

function stateChipTone(coverage: StateCoverage): Tone {
  switch (coverage) {
    case "covered":
      return "success";
    case "draft":
      return "brand";
    case "na":
      return "neutral";
    case "missing":
      return "warning";
  }
}

function fidelityTone(surface: Surface): Tone {
  if (surface.status === "ghost") {
    return "neutral";
  }
  if (surface.status === "sandbox") {
    return "info";
  }
  switch (surface.fidelity) {
    case "live_mockup":
      return "success";
    case "wireframe":
      return "info";
    case "intention":
      return "brand";
    default:
      return "neutral";
  }
}

function severityIsCritical(severity: string): boolean {
  const s = severity.toLowerCase();
  return s === "critical" || s === "high" || s === "error";
}

export function SurfaceNode({ data, selected }: NodeProps) {
  const nodeData = data as SurfaceNodeData;
  const zoom = useStore((s) => s.transform[2]);
  const {
    surface,
    isStale,
    isImpacted,
    isExpanded,
    parityScore,
    personaAccess,
    walkthroughState,
    walkthroughStepLabel,
    onToggleExpand,
    onSelect,
  } = nodeData;

  const signals = surface.signals ?? [];
  const probeFindings = surface.dom_probe_findings ?? [];
  const signalsCount = signals.length;
  const probeCount = probeFindings.length;
  const hasCriticalSignal = signals.some((sig) => severityIsCritical(sig.severity));
  const hasCriticalProbe = probeFindings.some((f) => severityIsCritical(f.severity));

  const mode: "macro" | "atelier" | "focus" =
    isExpanded || zoom > 1.1 ? "focus" : zoom <= 0.5 ? "macro" : "atelier";

  const highlighted = isStale || isImpacted;
  const isWalkthroughActive = walkthroughState === "active";
  const isBlockedByLens = personaAccess === "blocked";
  const borderColor = isWalkthroughActive
    ? "var(--p-brand-500)"
    : isBlockedByLens
      ? "var(--danger-border)"
      : highlighted
        ? "var(--p-warning-600)"
        : selected
          ? "var(--p-brand-500)"
          : "var(--outline-med)";

  const shadow = isWalkthroughActive
    ? "var(--ring-primary), var(--shadow-e3)"
    : highlighted
      ? "var(--ring-warning), var(--shadow-e2)"
      : selected
        ? "var(--ring-primary), var(--shadow-e3)"
        : "var(--shadow-e2)";

  const opacity =
    walkthroughState === "dimmed"
      ? 0.48
      : isBlockedByLens && !isWalkthroughActive
        ? 0.68
        : 1;

  return (
    <div
      data-surface-id={surface.id}
      data-zoom-mode={mode}
      data-persona-access={personaAccess ?? undefined}
      data-walkthrough-state={walkthroughState ?? undefined}
      onClick={() => onSelect(surface.id)}
      className="relative min-w-56 max-w-68 rounded-[14px] border px-3.5 py-3 text-left transition-opacity duration-200"
      style={{
        backgroundColor: surface.status === "ghost" ? "var(--surface-s1)" : "var(--surface-s0)",
        borderColor,
        borderStyle: surface.status === "ghost" ? "dashed" : "solid",
        boxShadow: shadow,
        opacity,
      }}
    >
      {/* Target handle */}
      <Handle
        type="target"
        position={Position.Left}
        isConnectable
        title="Déposer un lien ici"
        className="transition-transform duration-150 hover:scale-125"
        style={{
          background: "var(--surface-s0)",
          border: "2px solid var(--p-brand-500)",
          width: 11,
          height: 11,
          boxShadow: "0 0 0 2px var(--surface-s0)",
        }}
      />

      {mode === "macro" ? (
        <div className="flex items-center justify-between gap-2">
          <span className="truncate text-sm font-semibold" style={{ color: "var(--text-high)" }}>
            {surface.title}
          </span>
          <div className="flex shrink-0 items-center gap-1.5">
            {surface.status === "sandbox" && (
              <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                Sandbox
              </Chip>
            )}
            {signalsCount > 0 && (
              <Chip
                tone={hasCriticalSignal ? "danger" : "info"}
                mono
                className="tabular-nums px-1.5 py-0 text-[10px]"
              >
                <Activity className="h-2.5 w-2.5" aria-hidden="true" />
                <span>{signalsCount}</span>
              </Chip>
            )}
            {probeCount > 0 && (
              <Chip
                tone={hasCriticalProbe ? "danger" : "warning"}
                mono
                className="tabular-nums px-1.5 py-0 text-[10px]"
              >
                <MonitorSmartphone className="h-2.5 w-2.5" aria-hidden="true" />
                <span>{probeCount}</span>
              </Chip>
            )}
            {highlighted && (
              <span
                className="h-2.5 w-2.5 shrink-0 rounded-full"
                style={{ backgroundColor: "var(--warning-dot)" }}
                aria-label="À réconcilier"
              />
            )}
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2.5">
          <div className="flex items-start justify-between gap-2">
            <span
              className="text-[13px] font-semibold leading-snug"
              style={{ color: "var(--text-high)" }}
            >
              {surface.title}
            </span>
            <Chip tone={fidelityTone(surface)} className="px-1.5 py-0 text-[10px]">
              {surface.status === "ghost"
                ? "Fantôme"
                : surface.status === "sandbox"
                  ? "Sandbox"
                  : surface.fidelity}
            </Chip>
          </div>

          {surface.code_binding?.route_pattern && (
            <code
              className="font-mono-code block truncate rounded-[6px] border px-2 py-0.5 text-[11px]"
              style={{
                backgroundColor: "var(--surface-s2)",
                borderColor: "var(--outline-low)",
                color: "var(--text-med)",
              }}
            >
              {surface.code_binding.route_pattern}
            </code>
          )}

          {(surface.zone?.trim() ||
            surface.external_entry ||
            typeof parityScore === "number" ||
            (surface.kind === "off_app" && surface.channel === "email")) && (
            <div className="flex flex-wrap items-center gap-1">
              {surface.zone?.trim() && (
                <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                  {surface.zone.trim()}
                </Chip>
              )}
              {typeof parityScore === "number" && (
                <Chip
                  tone={parityScore >= 80 ? "success" : parityScore >= 50 ? "warning" : "danger"}
                  mono
                  className="tabular-nums px-1.5 py-0 text-[10px]"
                >
                  V2 · {parityScore}%
                </Chip>
              )}
              {surface.external_entry && (
                <Chip tone="info" dot className="px-1.5 py-0 text-[10px]">
                  Entrée externe
                </Chip>
              )}
              {surface.kind === "off_app" && surface.channel === "email" && (
                <Chip tone="brand" className="px-1.5 py-0 text-[10px]">
                  Email
                </Chip>
              )}
            </div>
          )}

          {mode === "atelier" ? (
            <div className="flex items-center justify-between pt-0.5">
              <div className="flex items-center gap-1.5" aria-label="Couverture des 5 états">
                {SURFACE_STATES.map((key) => (
                  <span
                    key={key}
                    title={`${STATE_LABELS[key]}: ${surface.states[key]}`}
                    className="h-2.5 w-2.5 rounded-full"
                    style={{
                      backgroundColor: stateDotColor(surface.states[key]),
                      boxShadow: "inset 0 0 0 1px rgba(0, 0, 0, 0.12)",
                    }}
                  />
                ))}
              </div>
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleExpand(surface.id);
                }}
                className="inline-flex items-center gap-1 rounded-[6px] px-1.5 py-0.5 text-[11px] font-medium transition-colors"
                style={{ color: "var(--text-med)" }}
              >
                <span>Déplier</span>
                <ChevronDown className="h-3 w-3" aria-hidden="true" />
              </button>
            </div>
          ) : (
            <div
              className="flex flex-col gap-1.5 border-t pt-2.5"
              style={{ borderColor: "var(--outline-low)" }}
            >
              {SURFACE_STATES.map((key) => (
                <div
                  key={key}
                  className="flex items-center justify-between gap-2 text-[11px]"
                >
                  <span style={{ color: "var(--text-high)" }}>{STATE_LABELS[key]}</span>
                  <Chip
                    tone={stateChipTone(surface.states[key])}
                    dot
                    className="px-1.5 py-0 text-[10px]"
                  >
                    {surface.states[key]}
                  </Chip>
                </div>
              ))}
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onToggleExpand(surface.id);
                }}
                className="mt-1 inline-flex items-center gap-1 self-end rounded-[6px] px-1.5 py-0.5 text-[11px] font-medium transition-colors"
                style={{ color: "var(--text-med)" }}
              >
                <span>Replier</span>
                <ChevronUp className="h-3 w-3" aria-hidden="true" />
              </button>
            </div>
          )}

          {highlighted && (
            <Chip tone="warning" dot className="self-start px-2 py-0.5 text-[10px]">
              {isImpacted ? "Impact Blast Radius" : "À réconcilier"}
            </Chip>
          )}
          <div className="flex flex-wrap items-center gap-1.5">
            {walkthroughStepLabel && (
              <Chip tone="brand" dot className="tabular-nums px-2 py-0.5 text-[10px]">
                {walkthroughStepLabel}
              </Chip>
            )}
            {personaAccess && personaAccess !== "allowed" && (
              <Chip
                tone={PERSONA_ACCESS_BADGE[personaAccess].tone}
                dot
                className="px-2 py-0.5 text-[10px]"
              >
                {PERSONA_ACCESS_BADGE[personaAccess].label}
              </Chip>
            )}
            {(surface.wireframe?.blocks.length ?? 0) > 0 && (
              <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {surface.wireframe?.blocks.length} bloc
                {(surface.wireframe?.blocks.length ?? 0) > 1 ? "s" : ""}
              </Chip>
            )}
            {signalsCount > 0 && (
              <span
                title={`${signalsCount} ${signalsCount > 1 ? "signaux utilisateurs" : "signal utilisateur"}`}
                aria-label={`${signalsCount} ${signalsCount > 1 ? "signaux utilisateurs" : "signal utilisateur"}`}
              >
                <Chip
                  tone={hasCriticalSignal ? "danger" : "info"}
                  mono
                  className="tabular-nums px-1.5 py-0 text-[10px]"
                >
                  <Activity className="h-2.5 w-2.5" aria-hidden="true" />
                  <span>
                    {signalsCount} {signalsCount > 1 ? "signaux" : "signal"}
                  </span>
                </Chip>
              </span>
            )}
            {probeCount > 0 && (
              <span
                title={`${probeCount} constat${probeCount > 1 ? "s" : ""} sonde DOM`}
                aria-label={`${probeCount} constat${probeCount > 1 ? "s" : ""} sonde DOM`}
              >
                <Chip
                  tone={hasCriticalProbe ? "danger" : "warning"}
                  mono
                  className="tabular-nums px-1.5 py-0 text-[10px]"
                >
                  <MonitorSmartphone className="h-2.5 w-2.5" aria-hidden="true" />
                  <span>{probeCount} DOM</span>
                </Chip>
              </span>
            )}
          </div>
        </div>
      )}

      {/* Permanent 5 state handles so edges never detach when collapsed */}
      {SURFACE_STATES.map((key, index) => (
        <Handle
          key={key}
          id={`state:${key}`}
          type="source"
          position={Position.Right}
          isConnectable
          title={`Tirer pour relier depuis « ${STATE_LABELS[key]} »`}
          className="transition-transform duration-150 hover:scale-125"
          style={{
            top: `${20 + index * 15}%`,
            width: 10,
            height: 10,
            opacity: mode === "focus" ? 1 : 0.72,
            background: stateDotColor(surface.states[key]),
            border: "2px solid var(--surface-s0)",
            boxShadow: "0 0 0 1px var(--outline-med)",
          }}
        />
      ))}
    </div>
  );
}
