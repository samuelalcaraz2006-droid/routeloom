import type { NodeProps } from "@xyflow/react";
import { StickyNote, Trash2 } from "lucide-react";

export type CanvasNoteColor = "amber" | "blue" | "green" | "rose";

export interface CanvasNoteNodeData extends Record<string, unknown> {
  id: string;
  text: string;
  color: CanvasNoteColor;
  onChangeText: (id: string, text: string) => void;
  onChangeColor: (id: string, color: CanvasNoteColor) => void;
  onDelete: (id: string) => void;
}

const NOTE_COLORS: {
  id: CanvasNoteColor;
  label: string;
  bg: string;
  border: string;
  text: string;
  swatch: string;
}[] = [
  {
    id: "amber",
    label: "Ambre",
    bg: "var(--warning-tint)",
    border: "var(--warning-border)",
    text: "var(--warning-text)",
    swatch: "var(--p-warning-500)",
  },
  {
    id: "blue",
    label: "Bleu",
    bg: "var(--info-tint)",
    border: "var(--info-border)",
    text: "var(--info-text)",
    swatch: "var(--p-info-500)",
  },
  {
    id: "green",
    label: "Vert",
    bg: "var(--success-tint)",
    border: "var(--success-border)",
    text: "var(--success-text)",
    swatch: "var(--p-success-500)",
  },
  {
    id: "rose",
    label: "Rose",
    bg: "var(--danger-tint)",
    border: "var(--danger-border)",
    text: "var(--danger-text)",
    swatch: "var(--p-danger-400)",
  },
];

export function CanvasNoteNode({ data, selected }: NodeProps) {
  const { id, text, color, onChangeText, onChangeColor, onDelete } = data as CanvasNoteNodeData;
  const palette = NOTE_COLORS.find((c) => c.id === color) ?? NOTE_COLORS[0];

  return (
    <div
      data-note-id={id}
      data-note-color={palette.id}
      className="flex w-56 flex-col gap-2 rounded-[14px] border p-2.5"
      style={{
        backgroundColor: palette.bg,
        borderColor: selected ? "var(--p-brand-500)" : palette.border,
        boxShadow: selected ? "var(--ring-primary), var(--shadow-e2)" : "var(--shadow-e2)",
      }}
    >
      <div className="flex items-center justify-between gap-1.5">
        <div className="flex items-center gap-1" style={{ color: palette.text }}>
          <StickyNote className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          <div className="nodrag flex items-center gap-1" role="group" aria-label="Couleur de la note">
            {NOTE_COLORS.map((c) => {
              const active = c.id === palette.id;
              return (
                <button
                  key={c.id}
                  type="button"
                  aria-label={`Couleur ${c.label}`}
                  aria-pressed={active}
                  onClick={() => onChangeColor(id, c.id)}
                  className="h-3 w-3 cursor-pointer rounded-full border transition-transform hover:scale-110"
                  style={{
                    backgroundColor: c.swatch,
                    borderColor: active ? "var(--text-high)" : "rgba(0, 0, 0, 0.16)",
                    boxShadow: active ? "0 0 0 1px var(--surface-s0)" : undefined,
                  }}
                />
              );
            })}
          </div>
        </div>
        <button
          type="button"
          onClick={() => onDelete(id)}
          aria-label="Supprimer la note"
          title="Supprimer la note"
          className="nodrag inline-flex h-5 w-5 cursor-pointer items-center justify-center rounded-[6px] transition-opacity hover:opacity-100"
          style={{ color: palette.text, opacity: 0.78 }}
        >
          <Trash2 className="h-3 w-3" aria-hidden="true" />
        </button>
      </div>

      <textarea
        value={text}
        onChange={(e) => onChangeText(id, e.target.value)}
        placeholder="Écrire une note…"
        aria-label="Contenu de la note"
        rows={3}
        className="nodrag nowheel w-full resize-none rounded-[8px] border border-transparent bg-transparent px-1 py-0.5 text-xs leading-relaxed outline-none focus:border-[var(--outline-high)]"
        style={{
          color: "var(--text-high)",
        }}
      />
    </div>
  );
}
