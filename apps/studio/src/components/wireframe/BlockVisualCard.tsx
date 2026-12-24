import { GripVertical, Layers, Lock, MousePointerClick, ShieldAlert } from "lucide-react";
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
import { Chip, type Tone } from "../ui";

export const PRIORITY_GROUPS: readonly { key: ReadingPriority; title: string; tone: Tone }[] = [
  { key: "P1", title: "P1 — Décision immédiate", tone: "brand" },
  { key: "P2", title: "P2 — Corps & Onglets", tone: "neutral" },
  { key: "P3", title: "P3 — Drawer & Secondaire", tone: "warning" },
];

export type ViewportMode = "desktop" | "mobile";

export function getBlockPersonaVisibility(
  block: WireframeBlock,
  persona: Persona | null,
  objectsById: Map<string, DomainObject>,
): { hidden: boolean; readOnly: boolean } {
  if (!persona) return { hidden: false, readOnly: false };
  let hidden = block.hidden_for_personas.includes(persona.id);
  let readOnly = false;
  for (const ref of block.graph_refs) {
    if (!ref.startsWith("obj_")) continue;
    const obj = objectsById.get(ref);
    if (!obj || Object.keys(obj.rls_matrix).length === 0) continue;
    const perms = obj.rls_matrix[persona.id];
    if (!perms || (!perms.read && !perms.create && !perms.update && !perms.delete)) {
      hidden = true;
    } else if (perms.read && !perms.create && !perms.update && !perms.delete) {
      readOnly = true;
    }
  }
  return { hidden, readOnly: !hidden && readOnly };
}

export function resolveGraphRefLabel(
  ref: string,
  rulesById: Map<string, BusinessRule>,
  objectsById: Map<string, DomainObject>,
  decisionsById: Map<string, Decision>,
  surfacesById: Map<string, Surface>,
): { label: string; tone: Tone } {
  if (ref.startsWith("rm_")) {
    const r = rulesById.get(ref);
    return { label: r ? r.code : ref, tone: r?.severity === "must" ? "danger" : "warning" };
  }
  if (ref.startsWith("obj_")) return { label: objectsById.get(ref)?.name ?? ref, tone: "brand" };
  if (ref.startsWith("dec_")) return { label: decisionsById.get(ref)?.code ?? ref, tone: "info" };
  if (ref.startsWith("surf_")) {
    const s = surfacesById.get(ref);
    return { label: s ? s.code_binding?.route_pattern || s.title : ref, tone: "neutral" };
  }
  return { label: ref, tone: "neutral" };
}

const BAR = { backgroundColor: "var(--surface-s3)" };
const SOFT = { backgroundColor: "var(--surface-s2)" };
const SOLID = { backgroundColor: "var(--p-brand-500)" };
const ACCENT = { backgroundColor: "var(--brand-tint-strong)", borderColor: "var(--brand-border)" };
const FIELD = { backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-med)" };

function LowFiWireframeBody({ block, viewport, hidden }: { block: WireframeBlock; viewport: ViewportMode; hidden: boolean }) {
  const isMobile = viewport === "mobile";
  const strike = hidden ? "line-through" : "";
  const titleCls = `truncate text-xs font-semibold ${strike}`;

  switch (block.block_type) {
    case "header":
      return (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="min-w-0 space-y-1">
            <div className="flex items-center gap-1.5" aria-hidden="true">
              <span className="h-1.5 w-8 rounded-full" style={BAR} /><span className="text-[10px]" style={{ color: "var(--text-low)" }}>/</span><span className="h-1.5 w-12 rounded-full" style={SOFT} />
            </div>
            <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Titre de la page"}</p>
          </div>
          <div className="flex items-center gap-1.5" aria-hidden="true">
            <div className="h-6 w-14 rounded-[6px] border" style={{ ...SOFT, borderColor: "var(--outline-low)" }} />
            <div className="h-6 w-6 rounded-full border" style={{ ...BAR, borderColor: "var(--outline-low)" }} />
          </div>
        </div>
      );
    case "toolbar":
      return (
        <div className={`flex ${isMobile ? "flex-col" : "flex-row items-center"} gap-2`}>
          <div className="flex h-7 flex-1 items-center gap-1.5 rounded-[7px] border px-2" style={FIELD}>
            <div className="h-2.5 w-2.5 rounded-full" style={BAR} aria-hidden="true" />
            <span className={`truncate text-[11px] ${strike}`} style={{ color: "var(--text-low)" }}>{block.label || "Rechercher…"}</span>
          </div>
          <div className="flex items-center gap-1" aria-hidden="true">
            <div className="h-6 w-14 rounded-[6px] border" style={ACCENT} />
            <div className="h-6 w-12 rounded-[6px] border" style={{ ...SOFT, borderColor: "var(--outline-low)" }} />
            {!isMobile && <div className="h-6 w-12 rounded-[6px] border" style={{ ...SOFT, borderColor: "var(--outline-low)" }} />}
          </div>
        </div>
      );
    case "primary_action":
      return (
        <div className="flex items-center justify-between gap-2">
          <div className="hidden h-2 w-24 rounded-full sm:block" style={SOFT} aria-hidden="true" />
          <div className="inline-flex h-8 items-center gap-1.5 rounded-[8px] px-3.5 text-[11px] font-semibold" style={{ backgroundColor: hidden ? "var(--surface-s3)" : "var(--brand-bg)", color: hidden ? "var(--text-low)" : "var(--brand-fg)" }}>
            <MousePointerClick className="h-3 w-3 shrink-0" aria-hidden="true" /><span className={`truncate ${strike}`}>{block.label || "Action principale"}</span>
          </div>
        </div>
      );
    case "kpi_strip":
      return (
        <div className="space-y-1.5">
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Indicateurs clés"}</p>
          <div className={`grid gap-2 ${isMobile ? "grid-cols-1" : "grid-cols-3"}`} aria-hidden="true">
            {[{ w: "w-3/4", b: "w-2/3", hi: false }, { w: "w-1/2", b: "w-5/6", hi: true }, { w: "w-2/3", b: "w-1/2", hi: false }].map((k, idx) => (
              <div key={idx} className="space-y-2 rounded-[8px] border p-2.5" style={{ backgroundColor: k.hi ? "var(--brand-tint)" : "var(--surface-s1)", borderColor: k.hi ? "var(--brand-border)" : "var(--outline-low)" }}>
                <div className="h-1.5 w-12 rounded-full" style={BAR} />
                <div className={`h-4 rounded-[4px] ${k.w}`} style={k.hi ? SOLID : BAR} />
                <div className="h-1 w-full overflow-hidden rounded-full" style={SOFT}><div className={`h-full rounded-full ${k.b}`} style={k.hi ? SOLID : BAR} /></div>
              </div>
            ))}
          </div>
        </div>
      );
    case "data_table":
      return (
        <div className="space-y-1.5">
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Liste structurée"}</p>
          <div className="overflow-hidden rounded-[8px] border" style={{ borderColor: "var(--outline-low)" }} aria-hidden="true">
            {isMobile ? (
              <div className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {[0, 1, 2].map((r) => (
                  <div key={r} className="flex items-center justify-between gap-2 p-2" style={{ backgroundColor: "var(--surface-s1)" }}>
                    <div className="min-w-0 flex-1 space-y-1"><div className="h-2 w-2/3 rounded-full" style={BAR} /><div className="h-1.5 w-1/2 rounded-full" style={SOFT} /></div>
                    <div className="h-4 w-10 rounded-full border" style={ACCENT} />
                  </div>
                ))}
              </div>
            ) : (
              <>
                <div className="grid grid-cols-[2fr_1fr_1fr_auto] gap-2 px-2.5 py-1.5" style={SOFT}>
                  {["w-16", "w-12", "w-10", "w-8"].map((w, i) => <div key={i} className={`h-1.5 rounded-full ${w}`} style={BAR} />)}
                </div>
                {[0, 1, 2].map((r) => (
                  <div key={r} className="grid grid-cols-[2fr_1fr_1fr_auto] items-center gap-2 border-t px-2.5 py-2" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                    <div className={`h-2 rounded-full ${r === 1 ? "w-4/5" : "w-3/5"}`} style={BAR} />
                    <div className="h-3.5 w-14 rounded-full border" style={r === 0 ? ACCENT : { ...SOFT, borderColor: "var(--outline-low)" }} />
                    <div className="h-1.5 w-12 rounded-full" style={SOFT} /><div className="h-4 w-6 rounded-[4px]" style={SOFT} />
                  </div>
                ))}
              </>
            )}
          </div>
        </div>
      );
    case "form_section":
      return (
        <div className="space-y-2">
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Formulaire métier"}</p>
          <div className={`grid gap-2 ${isMobile ? "grid-cols-1" : "grid-cols-2"}`} aria-hidden="true">
            {["w-14", "w-16", "w-20", "w-12"].map((lw, i) => (
              <div key={i} className={i === 2 && !isMobile ? "col-span-2 space-y-1" : "space-y-1"}>
                <div className={`h-1.5 rounded-full ${lw}`} style={BAR} />
                <div className={`${i === 2 ? "h-10" : "h-6"} w-full rounded-[6px] border`} style={FIELD} />
              </div>
            ))}
          </div>
        </div>
      );
    case "detail_panel":
      return (
        <div className="space-y-2">
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Panneau de détail"}</p>
          <div className="flex gap-1 border-b pb-1.5" style={{ borderColor: "var(--outline-low)" }} aria-hidden="true">
            <div className="h-4 w-14 rounded-[5px] border" style={ACCENT} /><div className="h-4 w-14 rounded-[5px]" style={SOFT} /><div className="h-4 w-12 rounded-[5px]" style={SOFT} />
          </div>
          <div className={`grid gap-2 ${isMobile ? "grid-cols-1" : "grid-cols-[1fr_1.6fr]"}`} aria-hidden="true">
            <div className="space-y-1.5 rounded-[7px] p-2" style={{ backgroundColor: "var(--surface-s1)" }}><div className="h-2 w-3/4 rounded-full" style={BAR} /><div className="h-1.5 w-full rounded-full" style={SOFT} /><div className="h-1.5 w-4/5 rounded-full" style={SOFT} /></div>
            <div className="space-y-1.5 rounded-[7px] border p-2" style={{ borderColor: "var(--outline-low)" }}><div className="h-2 w-1/2 rounded-full" style={BAR} /><div className="h-8 w-full rounded-[5px]" style={SOFT} /></div>
          </div>
        </div>
      );
    case "drawer":
      return (
        <div className="space-y-2">
          <div className="flex items-center justify-between gap-2"><p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "Tiroir latéral"}</p><div className="h-3.5 w-3.5 rounded-[4px]" style={SOFT} aria-hidden="true" /></div>
          <div className="space-y-1.5 rounded-[8px] border p-2" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }} aria-hidden="true">
            <div className="h-2 w-2/3 rounded-full" style={BAR} />
            <div className="h-5 w-full rounded-[5px] border" style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }} />
            <div className="h-5 w-5/6 rounded-[5px] border" style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }} />
            <div className="flex justify-end gap-1 pt-1"><div className="h-4 w-10 rounded-[4px]" style={SOFT} /><div className="h-4 w-12 rounded-[4px]" style={SOLID} /></div>
          </div>
        </div>
      );
    case "empty_state":
      return (
        <div className="flex flex-col items-center gap-1.5 rounded-[8px] border border-dashed px-3 py-4 text-center" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-high)" }}>
          <span className="flex h-7 w-7 items-center justify-center rounded-full" style={{ ...SOFT, color: "var(--text-low)" }} aria-hidden="true"><Layers className="h-3.5 w-3.5" /></span>
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || "État vide guidé"}</p>
          <div className="h-5 w-24 rounded-[6px] border" style={ACCENT} aria-hidden="true" />
        </div>
      );
    case "alert_banner":
      return (
        <div className="flex items-start gap-2 rounded-[8px] border px-2.5 py-2" style={{ backgroundColor: "var(--warning-tint)", borderColor: "var(--warning-border)" }}>
          <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: "var(--warning-text)" }} aria-hidden="true" />
          <div className="min-w-0 flex-1 space-y-1">
            <p className={`truncate text-[11px] font-semibold ${strike}`} style={{ color: "var(--warning-text)" }}>{block.label || "Bannière garde-fou"}</p>
            <div className="h-1.5 w-4/5 rounded-full opacity-40" style={{ backgroundColor: "var(--warning-text)" }} aria-hidden="true" />
          </div>
        </div>
      );
    default:
      return (
        <div className="space-y-1.5">
          <p className={titleCls} style={{ color: "var(--text-high)" }}>{block.label || block.block_type}</p>
          <div className="h-5 w-full rounded-[6px]" style={SOFT} aria-hidden="true" />
        </div>
      );
  }
}

export interface BlockVisualCardProps {
  block: WireframeBlock;
  index: number;
  selected: boolean;
  isDragging: boolean;
  isDragOver: boolean;
  viewport: ViewportMode;
  activeLensPersona: Persona | null;
  rulesById: Map<string, BusinessRule>;
  objectsById: Map<string, DomainObject>;
  decisionsById: Map<string, Decision>;
  surfacesById: Map<string, Surface>;
  onSelect: (index: number) => void;
  onDragStart: (index: number) => void;
  onDragOver: (index: number, e: React.DragEvent) => void;
  onDragLeave: () => void;
  onDrop: (index: number, e: React.DragEvent) => void;
  onDragEnd: () => void;
}

export function BlockVisualCard({
  block, index, selected, isDragging, isDragOver, viewport, activeLensPersona,
  rulesById, objectsById, decisionsById, surfacesById,
  onSelect, onDragStart, onDragOver, onDragLeave, onDrop, onDragEnd,
}: BlockVisualCardProps) {
  const vis = getBlockPersonaVisibility(block, activeLensPersona, objectsById);
  const targetSurface = block.target_surface_id ? surfacesById.get(block.target_surface_id) : undefined;
  const hasProvenance = block.graph_refs.length > 0 || Boolean(block.target_surface_id);

  return (
    <div
      role="button"
      tabIndex={0}
      draggable
      aria-pressed={selected}
      aria-label={`Bloc ${index + 1} : ${block.label || blockTypeLabel(block.block_type)}`}
      data-persona-hidden={vis.hidden ? "true" : undefined}
      onClick={() => onSelect(index)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onSelect(index); }
      }}
      onDragStart={(e) => { e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", String(index)); onDragStart(index); }}
      onDragOver={(e) => { e.preventDefault(); e.stopPropagation(); e.dataTransfer.dropEffect = "move"; onDragOver(index, e); }}
      onDragLeave={(e) => { e.stopPropagation(); onDragLeave(); }}
      onDrop={(e) => { e.preventDefault(); e.stopPropagation(); onDrop(index, e); }}
      onDragEnd={onDragEnd}
      className={`group min-w-0 cursor-pointer rounded-[12px] border p-3 text-left transition-all ${vis.hidden ? "border-dashed opacity-55" : ""} ${isDragging ? "opacity-40" : ""}`}
      style={{
        backgroundColor: "var(--surface-s0)",
        borderColor: isDragOver || selected ? "var(--p-brand-500)" : "var(--outline-med)",
        boxShadow: selected ? "var(--ring-primary), var(--shadow-e2)" : isDragOver ? "0 0 0 2px var(--brand-border)" : "var(--shadow-e1)",
      }}
    >
      <div className="mb-2 flex flex-wrap items-center justify-between gap-1.5">
        <div className="flex flex-wrap items-center gap-1">
          <GripVertical className="h-3.5 w-3.5 shrink-0 cursor-grab opacity-45 group-hover:opacity-90" style={{ color: "var(--text-low)" }} aria-hidden="true" />
          <Chip tone={selected ? "brand" : "neutral"} mono className="px-1.5 py-0 text-[10px]">
            {index + 1} · {blockTypeLabel(block.block_type)}
          </Chip>
          {block.placement && <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">{block.placement}</Chip>}
        </div>
        <div className="flex flex-wrap items-center gap-1">
          {vis.hidden && activeLensPersona && (
            <Chip tone="danger" className="px-1.5 py-0 text-[10px]">
              <Lock className="h-2.5 w-2.5" aria-hidden="true" />
              <span>Masqué pour {activeLensPersona.name}</span>
            </Chip>
          )}
          {vis.readOnly && <Chip tone="info" className="px-1.5 py-0 text-[10px]">Lecture seule</Chip>}
        </div>
      </div>

      <LowFiWireframeBody block={block} viewport={viewport} hidden={vis.hidden} />

      {(block.intent || block.constraint || hasProvenance) && (
        <div className="mt-2.5 space-y-1.5 border-t pt-2" style={{ borderColor: "var(--outline-low)" }}>
          {block.intent && <p className="line-clamp-2 text-[11px] leading-snug" style={{ color: "var(--text-med)" }}>{block.intent}</p>}
          {block.constraint && <p className="text-[10px] italic" style={{ color: "var(--text-low)" }}>Contrainte : {block.constraint}</p>}
          {hasProvenance && (
            <div className="flex flex-wrap items-center gap-1">
              {block.graph_refs.map((ref) => {
                const resolved = resolveGraphRefLabel(ref, rulesById, objectsById, decisionsById, surfacesById);
                return (
                  <Chip key={ref} tone={resolved.tone} mono={ref.startsWith("rm_") || ref.startsWith("dec_")} className="px-1.5 py-0 text-[10px]">
                    {resolved.label}
                  </Chip>
                );
              })}
              {block.target_surface_id && (
                <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                  → {targetSurface?.code_binding?.route_pattern || targetSurface?.title || block.target_surface_id}
                </Chip>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
