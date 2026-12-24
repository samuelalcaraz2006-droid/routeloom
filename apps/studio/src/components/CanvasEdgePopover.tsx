import { useEffect, useState } from "react";
import { ArrowRight, Trash2, X } from "lucide-react";
import type { EdgeKind, SurfaceEdge } from "../generated";
import { Button } from "./ui";

export interface CanvasEdgePopoverProps {
  sourceTitle: string;
  targetTitle: string;
  edge: SurfaceEdge;
  position: { x: number; y: number } | null;
  onSave: (patch: { trigger: string; kind: EdgeKind }) => void;
  onDelete: () => void;
  onClose: () => void;
}

const EDGE_KIND_OPTIONS: { value: EdgeKind; label: string }[] = [
  { value: "navigation", label: "Navigation" },
  { value: "data_impact", label: "Impact données" },
];

export function CanvasEdgePopover({
  sourceTitle,
  targetTitle,
  edge,
  position,
  onSave,
  onDelete,
  onClose,
}: CanvasEdgePopoverProps) {
  const [trigger, setTrigger] = useState(edge.trigger ?? "");
  const [kind, setKind] = useState<EdgeKind>(edge.kind);

  useEffect(() => {
    setTrigger(edge.trigger ?? "");
    setKind(edge.kind);
  }, [edge]);

  const kindOptions =
    EDGE_KIND_OPTIONS.some((o) => o.value === kind)
      ? EDGE_KIND_OPTIONS
      : [...EDGE_KIND_OPTIONS, { value: kind, label: kind }];

  function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    onSave({ trigger: trigger.trim(), kind });
  }

  return (
    <div
      role="region"
      aria-label="Éditer la transition"
      className="absolute z-30 w-72 rounded-[14px] border p-3"
      style={{
        left: position ? `${position.x}px` : undefined,
        top: position ? `${position.y}px` : 60,
        right: position ? undefined : 16,
        backgroundColor: "var(--surface-s0)",
        borderColor: "var(--brand-border)",
        boxShadow: "var(--shadow-dialog)",
      }}
    >
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <div
            className="text-[10px] font-semibold uppercase tracking-wide"
            style={{ color: "var(--text-low)" }}
          >
            Transition
          </div>
          <div
            className="mt-0.5 flex items-center gap-1 text-xs font-semibold"
            style={{ color: "var(--text-high)" }}
          >
            <span className="truncate">{sourceTitle}</span>
            <ArrowRight
              className="h-3 w-3 shrink-0"
              style={{ color: "var(--text-low)" }}
              aria-hidden="true"
            />
            <span className="truncate">{targetTitle}</span>
          </div>
        </div>
        <Button variant="ghost" size="xs" aria-label="Fermer l'édition de transition" onClick={onClose}>
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </Button>
      </div>

      <form onSubmit={handleSubmit} className="mt-3 space-y-2.5">
        <div>
          <label
            htmlFor="edge-popover-trigger"
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Déclencheur
          </label>
          <input
            id="edge-popover-trigger"
            autoFocus
            value={trigger}
            onChange={(e) => setTrigger(e.target.value)}
            placeholder="ex. Ouvrir le détail"
            className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
          />
        </div>

        <div>
          <label
            htmlFor="edge-popover-kind"
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Type de lien
          </label>
          <select
            id="edge-popover-kind"
            value={kind}
            onChange={(e) => {
              const nextKind = e.target.value as EdgeKind;
              setKind(nextKind);
              onSave({ trigger: trigger.trim(), kind: nextKind });
            }}
            className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
          >
            {kindOptions.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </div>

        <div
          className="flex items-center justify-between gap-2 border-t pt-2.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <Button
            variant="danger"
            size="xs"
            onClick={onDelete}
            title="Supprimer cette transition (Suppr)"
          >
            <Trash2 className="h-3 w-3" aria-hidden="true" />
            <span>Supprimer</span>
          </Button>
          <div className="flex items-center gap-1.5">
            <Button variant="ghost" size="xs" onClick={onClose}>
              Fermer
            </Button>
            <Button type="submit" variant="primary" size="xs">
              Appliquer
            </Button>
          </div>
        </div>
      </form>
    </div>
  );
}
