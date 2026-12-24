import { useState } from "react";
import { ChevronDown, Info, Lightbulb } from "lucide-react";
import { PEDAGOGY_CATALOG, type PedagogyKey } from "../../data/pedagogyCatalog";
import { useStudioStore } from "../../store/useStudioStore";

export interface PedagogyTipProps {
  topic: PedagogyKey;
  className?: string;
}

export function PedagogyTip({ topic, className = "" }: PedagogyTipProps) {
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const [expanded, setExpanded] = useState(false);

  if (guidanceProfile === "expert") {
    return null;
  }

  const entry = PEDAGOGY_CATALOG[topic];

  if (guidanceProfile === "guided") {
    return (
      <aside
        aria-label={`Comprendre en 15s : ${entry.title}`}
        className={`rounded-[12px] border p-3.5 text-xs ${className}`.trim()}
        style={{
          backgroundColor: "var(--warning-tint)",
          borderColor: "var(--warning-border)",
          color: "var(--text-high)",
        }}
      >
        <div className="flex items-start gap-2">
          <Lightbulb
            className="mt-0.5 h-4 w-4 shrink-0"
            style={{ color: "var(--warning-text)" }}
            aria-hidden="true"
          />
          <div className="min-w-0 space-y-1.5">
            <div className="flex flex-wrap items-center gap-1.5">
              <span
                className="text-[11px] font-semibold uppercase tracking-wide"
                style={{ color: "var(--warning-text)" }}
              >
                Comprendre en 15s
              </span>
              <span style={{ color: "var(--text-low)" }} aria-hidden="true">
                ·
              </span>
              <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                {entry.title}
              </span>
            </div>
            <p className="text-pretty leading-relaxed" style={{ color: "var(--text-high)" }}>
              <span className="font-semibold">Risque :</span> {entry.risk}
            </p>
            <p className="text-pretty leading-relaxed" style={{ color: "var(--text-med)" }}>
              <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                Exemple :
              </span>{" "}
              {entry.example}
            </p>
            <p className="text-pretty leading-relaxed" style={{ color: "var(--text-med)" }}>
              <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                Action :
              </span>{" "}
              {entry.actionHint}
            </p>
          </div>
        </div>
      </aside>
    );
  }

  // Standard profile: compact clickable info pill expanding inline on click.
  return (
    <div className={`inline-flex max-w-full flex-col gap-1.5 ${className}`.trim()}>
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((prev) => !prev)}
        className="inline-flex w-fit items-center gap-1 rounded-full border px-2 py-0.5 text-[11px] font-medium transition-colors"
        style={{
          backgroundColor: expanded ? "var(--warning-tint)" : "var(--surface-s2)",
          borderColor: expanded ? "var(--warning-border)" : "var(--outline-med)",
          color: expanded ? "var(--warning-text)" : "var(--text-med)",
        }}
      >
        <Info className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span>{entry.shortLabel}</span>
        <ChevronDown
          className={`h-3 w-3 shrink-0 transition-transform ${expanded ? "rotate-180" : ""}`}
          aria-hidden="true"
        />
      </button>
      {expanded && (
        <div
          className="rounded-[10px] border p-3 text-xs leading-relaxed"
          style={{
            backgroundColor: "var(--warning-tint)",
            borderColor: "var(--warning-border)",
            color: "var(--text-high)",
          }}
        >
          <div className="font-semibold" style={{ color: "var(--warning-text)" }}>
            {entry.title}
          </div>
          <p className="mt-1">
            <span className="font-semibold">Risque :</span> {entry.risk}
          </p>
          <p className="mt-1" style={{ color: "var(--text-med)" }}>
            <span className="font-semibold" style={{ color: "var(--text-high)" }}>
              Exemple :
            </span>{" "}
            {entry.example}
          </p>
          <p className="mt-1" style={{ color: "var(--text-med)" }}>
            <span className="font-semibold" style={{ color: "var(--text-high)" }}>
              Action :
            </span>{" "}
            {entry.actionHint}
          </p>
        </div>
      )}
    </div>
  );
}
