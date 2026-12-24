import { ArrowDown, ArrowUp, Lock, Trash2, X } from "lucide-react";
import { blockTypeLabel } from "../../data/wireframeCatalog";
import type {
  BusinessRule,
  Decision,
  DomainObject,
  Persona,
  ReadingPriority,
  Surface,
  WireframeBlock,
} from "../../generated";
import { Button, Chip } from "../ui";
import {
  getBlockPersonaVisibility,
  resolveGraphRefLabel,
} from "./BlockVisualCard";

const PLACEMENT_OPTIONS = [
  { value: "", label: "Par défaut" },
  { value: "main", label: "main" },
  { value: "header", label: "header" },
  { value: "tabs", label: "tabs" },
  { value: "drawer", label: "drawer" },
  { value: "sidebar", label: "sidebar" },
  { value: "modal", label: "modal" },
  { value: "footer", label: "footer" },
] as const;

export interface BlockInspectorPanelProps {
  block: WireframeBlock;
  index: number;
  totalBlocks: number;
  surfaces: Surface[];
  activeLensPersona: Persona | null;
  rulesById: Map<string, BusinessRule>;
  objectsById: Map<string, DomainObject>;
  decisionsById: Map<string, Decision>;
  surfacesById: Map<string, Surface>;
  onUpdate: (index: number, patch: Partial<WireframeBlock>) => void;
  onMove: (index: number, delta: -1 | 1) => void;
  onRemove: (index: number) => void;
  onClose: () => void;
}

export function BlockInspectorPanel({
  block,
  index,
  totalBlocks,
  surfaces,
  activeLensPersona,
  rulesById,
  objectsById,
  decisionsById,
  surfacesById,
  onUpdate,
  onMove,
  onRemove,
  onClose,
}: BlockInspectorPanelProps) {
  const num = index + 1;
  const vis = getBlockPersonaVisibility(block, activeLensPersona, objectsById);

  return (
    <aside
      aria-label={`Inspecteur du bloc ${num}`}
      className="at-card space-y-3 rounded-[12px] p-3.5"
      style={{ backgroundColor: "var(--surface-s0)" }}
    >
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b pb-2.5"
        style={{ borderColor: "var(--outline-low)" }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
            {num} · {blockTypeLabel(block.block_type)}
          </Chip>
          {vis.hidden && activeLensPersona && (
            <Chip tone="danger" className="px-1.5 py-0 text-[10px]">
              <Lock className="h-2.5 w-2.5" aria-hidden="true" />
              <span>Masqué pour {activeLensPersona.name}</span>
            </Chip>
          )}
          {vis.readOnly && (
            <Chip tone="info" className="px-1.5 py-0 text-[10px]">
              Lecture seule
            </Chip>
          )}
        </div>

        <div className="flex items-center gap-1">
          <Button
            variant="ghost"
            size="xs"
            disabled={index === 0}
            aria-label={`Monter le bloc ${num}`}
            onClick={() => onMove(index, -1)}
            className="h-6 w-6 p-0"
          >
            <ArrowUp className="h-3 w-3" aria-hidden="true" />
          </Button>
          <Button
            variant="ghost"
            size="xs"
            disabled={index === totalBlocks - 1}
            aria-label={`Descendre le bloc ${num}`}
            onClick={() => onMove(index, 1)}
            className="h-6 w-6 p-0"
          >
            <ArrowDown className="h-3 w-3" aria-hidden="true" />
          </Button>
          <Button
            variant="ghost"
            size="xs"
            aria-label={`Supprimer le bloc ${num}`}
            onClick={() => onRemove(index)}
            className="h-6 w-6 p-0"
          >
            <Trash2 className="h-3 w-3" aria-hidden="true" />
          </Button>
          <Button
            variant="ghost"
            size="xs"
            aria-label="Fermer l'inspecteur de bloc"
            onClick={onClose}
            className="h-6 w-6 p-0"
          >
            <X className="h-3 w-3" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        <div className="space-y-1 sm:col-span-2">
          <label
            htmlFor={`block-label-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Libellé
          </label>
          <input
            id={`block-label-${num}`}
            type="text"
            aria-label={`Libellé du bloc ${num}`}
            value={block.label}
            onChange={(e) => onUpdate(index, { label: e.target.value })}
            placeholder="Nom du bloc"
            className={`at-input w-full px-2.5 py-1.5 text-xs font-medium ${
              vis.hidden ? "line-through" : ""
            }`}
          />
        </div>

        <div className="space-y-1 sm:col-span-2">
          <label
            htmlFor={`block-intent-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Intention utilisateur
          </label>
          <textarea
            id={`block-intent-${num}`}
            rows={2}
            aria-label={`Intention du bloc ${num}`}
            value={block.intent}
            onChange={(e) => onUpdate(index, { intent: e.target.value })}
            placeholder="Quelle intention utilisateur sert ce bloc ?"
            className="at-input w-full px-2.5 py-1.5 text-xs"
          />
        </div>

        <div className="space-y-1">
          <label
            htmlFor={`block-priority-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Priorité de lecture
          </label>
          <select
            id={`block-priority-${num}`}
            aria-label={`Priorité du bloc ${num}`}
            value={block.priority}
            onChange={(e) =>
              onUpdate(index, { priority: e.target.value as ReadingPriority })
            }
            className="at-input font-mono-code w-full px-2.5 py-1.5 text-xs"
          >
            <option value="P1">P1 — Décision immédiate</option>
            <option value="P2">P2 — Corps &amp; Onglets</option>
            <option value="P3">P3 — Drawer &amp; Secondaire</option>
          </select>
        </div>

        <div className="space-y-1">
          <label
            htmlFor={`block-placement-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Emplacement
          </label>
          <select
            id={`block-placement-${num}`}
            aria-label={`Emplacement du bloc ${num}`}
            value={block.placement ?? ""}
            onChange={(e) =>
              onUpdate(index, {
                placement: e.target.value ? e.target.value : undefined,
              })
            }
            className="at-input font-mono-code w-full px-2.5 py-1.5 text-xs"
          >
            {PLACEMENT_OPTIONS.map((opt) => (
              <option key={opt.value || "default"} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        <div className="space-y-1 sm:col-span-2">
          <label
            htmlFor={`block-constraint-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Contrainte ergonomique / layout
          </label>
          <input
            id={`block-constraint-${num}`}
            type="text"
            aria-label={`Contrainte du bloc ${num}`}
            value={block.constraint ?? ""}
            onChange={(e) =>
              onUpdate(index, {
                constraint: e.target.value.trim() ? e.target.value : undefined,
              })
            }
            placeholder="Contrainte optionnelle (ex. max 4 colonnes, sticky header)"
            className="at-input w-full px-2.5 py-1.5 text-xs"
          />
        </div>

        <div className="space-y-1 sm:col-span-2">
          <label
            htmlFor={`block-target-${num}`}
            className="block text-[11px] font-medium"
            style={{ color: "var(--text-med)" }}
          >
            Surface cible (navigation)
          </label>
          <select
            id={`block-target-${num}`}
            aria-label={`Surface cible du bloc ${num}`}
            value={block.target_surface_id ?? ""}
            onChange={(e) =>
              onUpdate(index, {
                target_surface_id: e.target.value ? e.target.value : undefined,
              })
            }
            className="at-input w-full px-2.5 py-1.5 text-xs"
          >
            <option value="">Aucune navigation liée</option>
            {surfaces.map((s) => (
              <option key={s.id} value={s.id}>
                {s.title}
                {s.code_binding?.route_pattern ? ` (${s.code_binding.route_pattern})` : ""}
              </option>
            ))}
          </select>
        </div>
      </div>

      {block.graph_refs.length > 0 && (
        <div
          className="space-y-1.5 border-t pt-2.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <span className="block text-[10px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
            Références du graphe
          </span>
          <div className="flex flex-wrap gap-1">
            {block.graph_refs.map((ref) => {
              const resolved = resolveGraphRefLabel(
                ref,
                rulesById,
                objectsById,
                decisionsById,
                surfacesById,
              );
              return (
                <Chip
                  key={ref}
                  tone={resolved.tone}
                  mono={ref.startsWith("rm_") || ref.startsWith("dec_")}
                  className="px-1.5 py-0 text-[10px]"
                >
                  {resolved.label}
                </Chip>
              );
            })}
          </div>
        </div>
      )}
    </aside>
  );
}
