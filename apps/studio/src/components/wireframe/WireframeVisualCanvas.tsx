import { useState } from "react";
import { AlertTriangle, Inbox, Lock, Monitor, RefreshCw, Smartphone, Sparkles } from "lucide-react";
import type {
  BusinessRule,
  Decision,
  DomainObject,
  Persona,
  ReadingPriority,
  Surface,
  SurfaceArchetype,
  WireframeBlock,
} from "../../generated";
import { Button, Chip, InfoNote } from "../ui";
import { BlockVisualCard, PRIORITY_GROUPS, type ViewportMode } from "./BlockVisualCard";

export type MockupSimulatedState = "normal" | "empty" | "loading" | "error" | "unauthorized";

const STATE_OPTIONS: readonly { key: MockupSimulatedState; label: string }[] = [
  { key: "normal", label: "Normal" },
  { key: "empty", label: "Vide" },
  { key: "loading", label: "Chargement" },
  { key: "error", label: "Erreur" },
  { key: "unauthorized", label: "Non autorisé" },
];

const BAR = { backgroundColor: "var(--surface-s3)" };
const SOFT = { backgroundColor: "var(--surface-s2)" };
const CARD = { borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s0)" };

function SkeletonLayout({ archetype, viewport }: { archetype?: SurfaceArchetype; viewport: ViewportMode }) {
  const isMobile = viewport === "mobile";
  return (
    <div className="animate-pulse space-y-4 p-4" aria-label="Aperçu état chargement">
      <div className="flex items-center justify-between gap-3">
        <div className="space-y-1.5">
          <div className="h-2 w-20 rounded-full" style={SOFT} />
          <div className="h-5 w-44 rounded-[6px]" style={BAR} />
        </div>
        <div className="h-8 w-24 rounded-[8px]" style={BAR} />
      </div>
      {archetype === "dashboard" && (
        <div className={`grid gap-3 ${isMobile ? "grid-cols-1" : "grid-cols-3"}`}>
          {[0, 1, 2].map((i) => (
            <div key={i} className="space-y-2 rounded-[10px] border p-3" style={CARD}>
              <div className="h-2 w-16 rounded-full" style={SOFT} />
              <div className="h-6 w-20 rounded-[5px]" style={BAR} />
              <div className="h-1.5 w-full rounded-full" style={SOFT} />
            </div>
          ))}
        </div>
      )}
      {archetype === "editor" || archetype === "settings" ? (
        <div className={`grid gap-3 ${isMobile ? "grid-cols-1" : "grid-cols-[2fr_1fr]"}`}>
          <div className="space-y-3 rounded-[10px] border p-3.5" style={CARD}>
            {[0, 1, 2].map((i) => (
              <div key={i} className="space-y-1.5">
                <div className="h-2 w-24 rounded-full" style={BAR} />
                <div className="h-8 w-full rounded-[7px]" style={SOFT} />
              </div>
            ))}
          </div>
          <div className="space-y-2 rounded-[10px] border p-3.5" style={CARD}>
            <div className="h-2.5 w-20 rounded-full" style={BAR} />
            <div className="h-16 w-full rounded-[7px]" style={SOFT} />
          </div>
        </div>
      ) : archetype === "confirm_modal" ? (
        <div className="mx-auto max-w-sm space-y-3 rounded-[14px] border p-5" style={CARD}>
          <div className="h-4 w-3/4 rounded-[5px]" style={BAR} />
          <div className="h-10 w-full rounded-[8px]" style={SOFT} />
          <div className="flex justify-end gap-2 pt-2">
            <div className="h-7 w-16 rounded-[7px]" style={SOFT} />
            <div className="h-7 w-20 rounded-[7px]" style={BAR} />
          </div>
        </div>
      ) : (
        <div className="space-y-2 rounded-[10px] border p-3" style={CARD}>
          <div className="flex gap-2 pb-1">
            <div className="h-7 flex-1 rounded-[7px]" style={SOFT} />
            <div className="h-7 w-20 rounded-[7px]" style={SOFT} />
          </div>
          {[0, 1, 2, 3].map((row) => (
            <div key={row} className="flex items-center gap-3 border-t pt-2" style={{ borderColor: "var(--outline-low)" }}>
              <div className="h-3 flex-1 rounded-full" style={BAR} />
              <div className="h-4 w-16 rounded-full" style={SOFT} />
              {!isMobile && <div className="h-3 w-12 rounded-full" style={SOFT} />}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

function StateMockup({
  state, surfaceTitle, activeLensPersona,
}: {
  state: Exclude<MockupSimulatedState, "normal" | "loading">;
  surfaceTitle: string;
  activeLensPersona: Persona | null;
}) {
  if (state === "error") {
    return (
      <div className="p-5" aria-label="Aperçu état erreur">
        <InfoNote
          tone="danger"
          icon={<AlertTriangle className="h-4 w-4" />}
          title={`Impossible de charger « ${surfaceTitle} »`}
          action={<Button variant="secondary" size="xs" disabled><RefreshCw className="h-3 w-3" aria-hidden="true" /><span>Réessayer</span></Button>}
        >
          <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
            Une erreur serveur ou réseau a interrompu la récupération des données. Vérifiez votre connexion ou réessayez.
          </p>
        </InfoNote>
      </div>
    );
  }
  const isUnauth = state === "unauthorized";
  return (
    <div className="flex flex-col items-center justify-center gap-3 px-6 py-12 text-center" aria-label={isUnauth ? "Aperçu état non autorisé" : "Aperçu état vide"}>
      <span
        className="flex h-12 w-12 items-center justify-center rounded-[14px] border"
        style={isUnauth
          ? { backgroundColor: "var(--warning-tint)", borderColor: "var(--warning-border)", color: "var(--warning-text)" }
          : { backgroundColor: "var(--brand-tint)", borderColor: "var(--brand-border)", color: "var(--brand-text)" }}
        aria-hidden="true"
      >
        {isUnauth ? <Lock className="h-6 w-6" /> : <Inbox className="h-6 w-6" />}
      </span>
      <div className="max-w-xs space-y-1">
        <p className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
          {isUnauth ? "Accès restreint (403)" : `Aucun élément dans « ${surfaceTitle} »`}
        </p>
        <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
          {isUnauth
            ? activeLensPersona
              ? `Le rôle ${activeLensPersona.name} (${activeLensPersona.role}) n'a pas les droits nécessaires pour consulter cette page.`
              : "Votre rôle actuel ne permet pas d'accéder à cette Surface. Contactez un administrateur."
            : "Commencez par créer une première entrée ou ajustez vos filtres pour afficher des données."}
        </p>
      </div>
      <Button variant={isUnauth ? "secondary" : "primary"} size="xs" disabled>
        {isUnauth ? "Retour à l'accueil" : "Créer le premier élément"}
      </Button>
    </div>
  );
}

export interface WireframeVisualCanvasProps {
  surface: Surface;
  archetype?: SurfaceArchetype;
  blocks: WireframeBlock[];
  selectedIndex: number | null;
  compact?: boolean;
  activeLensPersona: Persona | null;
  rulesById: Map<string, BusinessRule>;
  objectsById: Map<string, DomainObject>;
  decisionsById: Map<string, Decision>;
  surfacesById: Map<string, Surface>;
  onSelectBlock: (index: number | null) => void;
  onReorderBlocks: (fromIndex: number, toIndex: number, nextPriority?: ReadingPriority) => void;
  onPrefillArchetype: () => void;
}

export function WireframeVisualCanvas({
  surface, archetype, blocks, selectedIndex, compact = false, activeLensPersona,
  rulesById, objectsById, decisionsById, surfacesById,
  onSelectBlock, onReorderBlocks, onPrefillArchetype,
}: WireframeVisualCanvasProps) {
  const [viewport, setViewport] = useState<ViewportMode>("desktop");
  const [simState, setSimState] = useState<MockupSimulatedState>("normal");
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);
  const [dragOverZone, setDragOverZone] = useState<ReadingPriority | null>(null);

  const isMobile = viewport === "mobile";
  const routePattern = surface.code_binding?.route_pattern || "/";
  const grouped = {
    P1: blocks.map((block, index) => ({ block, index })).filter((e) => e.block.priority === "P1"),
    P2: blocks.map((block, index) => ({ block, index })).filter((e) => e.block.priority === "P2"),
    P3: blocks.map((block, index) => ({ block, index })).filter((e) => e.block.priority === "P3"),
  };
  const hasP3Sidebar = !isMobile && !compact && grouped.P3.length > 0 && (grouped.P1.length > 0 || grouped.P2.length > 0);

  function readFromIndex(e: React.DragEvent): number {
    const raw = e.dataTransfer.getData("text/plain");
    return dragIndex ?? (raw !== "" ? Number.parseInt(raw, 10) : NaN);
  }

  function resetDrag() {
    setDragIndex(null);
    setDragOverIndex(null);
    setDragOverZone(null);
  }

  function handleCardDrop(targetIndex: number, e: React.DragEvent) {
    const fromIndex = readFromIndex(e);
    resetDrag();
    if (!Number.isNaN(fromIndex) && fromIndex !== targetIndex) {
      onReorderBlocks(fromIndex, targetIndex, blocks[targetIndex]?.priority);
    }
  }

  function handleZoneDrop(priority: ReadingPriority, e: React.DragEvent) {
    e.preventDefault();
    const fromIndex = readFromIndex(e);
    resetDrag();
    if (!Number.isNaN(fromIndex) && blocks[fromIndex]) {
      const zoneEntries = grouped[priority];
      const targetIndex = zoneEntries.length > 0 ? zoneEntries[zoneEntries.length - 1].index : blocks.length - 1;
      onReorderBlocks(fromIndex, targetIndex, priority);
    }
  }

  function renderCard(block: WireframeBlock, index: number) {
    return (
      <BlockVisualCard
        key={`${block.block_type}-${index}`}
        block={block}
        index={index}
        selected={selectedIndex === index}
        isDragging={dragIndex === index}
        isDragOver={dragOverIndex === index}
        viewport={viewport}
        activeLensPersona={activeLensPersona}
        rulesById={rulesById}
        objectsById={objectsById}
        decisionsById={decisionsById}
        surfacesById={surfacesById}
        onSelect={onSelectBlock}
        onDragStart={setDragIndex}
        onDragOver={setDragOverIndex}
        onDragLeave={() => setDragOverIndex(null)}
        onDrop={handleCardDrop}
        onDragEnd={resetDrag}
      />
    );
  }

  function renderZone(priority: ReadingPriority) {
    const group = PRIORITY_GROUPS.find((g) => g.key === priority)!;
    const entries = grouped[priority];
    if (entries.length === 0) return null;
    const headerRow = priority === "P1" && !isMobile && !compact && !hasP3Sidebar
      ? entries.filter((e) => e.block.block_type === "header" || e.block.block_type === "primary_action")
      : [];
    const headerIds = new Set(headerRow.map((e) => e.index));
    const remaining = entries.filter((e) => !headerIds.has(e.index));

    return (
      <div
        key={priority}
        onDragOver={(e) => { e.preventDefault(); setDragOverZone(priority); }}
        onDragLeave={() => setDragOverZone(null)}
        onDrop={(e) => handleZoneDrop(priority, e)}
        className={`min-w-0 space-y-2.5 rounded-[12px] border p-3 transition-colors ${priority === "P3" ? "border-dashed" : ""}`}
        style={{
          backgroundColor: priority === "P3" ? "var(--surface-s2)" : priority === "P1" ? "var(--brand-tint)" : "var(--surface-s1)",
          borderColor: dragOverZone === priority ? "var(--p-brand-500)" : "var(--outline-low)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <Chip tone={group.tone} mono className="px-2 py-0.5 text-[10px] font-semibold">{group.title}</Chip>
            <span className="shrink-0 tabular-nums text-[10px]" style={{ color: "var(--text-low)" }}>
              {entries.length} bloc{entries.length > 1 ? "s" : ""}
            </span>
          </div>
          {priority === "P3" && <span className="shrink-0 text-[10px] font-medium" style={{ color: "var(--text-low)" }}>Secondaire / Tiroir</span>}
        </div>
        {headerRow.length > 1 ? (
          <div className="grid grid-cols-1 items-start gap-2.5 xl:grid-cols-[minmax(0,1fr)_minmax(0,auto)]">
            {headerRow.map(({ block, index }) => renderCard(block, index))}
          </div>
        ) : headerRow.map(({ block, index }) => renderCard(block, index))}
        {remaining.length > 0 && <div className="min-w-0 space-y-2.5">{remaining.map(({ block, index }) => renderCard(block, index))}</div>}
      </div>
    );
  }

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="at-switcher" role="group" aria-label="Viewport du mockup">
          <button type="button" aria-pressed={viewport === "desktop"} onClick={() => setViewport("desktop")} className="at-switcher-item inline-flex items-center gap-1 px-2 text-[11px]">
            <Monitor className="h-3 w-3" aria-hidden="true" /><span>Desktop</span>
          </button>
          <button type="button" aria-pressed={viewport === "mobile"} onClick={() => setViewport("mobile")} className="at-switcher-item inline-flex items-center gap-1 px-2 text-[11px]">
            <Smartphone className="h-3 w-3" aria-hidden="true" /><span>Mobile</span>
          </button>
        </div>
        <div className="at-switcher flex-wrap" role="group" aria-label="État simulé">
          {STATE_OPTIONS.map((opt) => (
            <button key={opt.key} type="button" aria-pressed={simState === opt.key} onClick={() => setSimState(opt.key)} className="at-switcher-item px-2 text-[11px]">
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <div
        className={`transition-all ${isMobile ? "mx-auto max-w-[390px] rounded-[28px] border-2 p-2 shadow-lg" : "w-full rounded-[14px] border"}`}
        style={{ backgroundColor: isMobile ? "var(--surface-s2)" : "var(--surface-s0)", borderColor: isMobile ? "var(--outline-high)" : "var(--outline-med)" }}
      >
        {isMobile && <div className="mb-1.5 flex justify-center" aria-hidden="true"><div className="h-1.5 w-16 rounded-full" style={{ backgroundColor: "var(--outline-high)" }} /></div>}
        <div className={`overflow-hidden ${isMobile ? "rounded-[20px] border" : "rounded-[13px]"}`} style={{ backgroundColor: "var(--surface-s0)", borderColor: isMobile ? "var(--outline-low)" : "transparent" }}>
          <div className="flex items-center justify-between gap-2 border-b px-3 py-1.5 text-[10px]" style={{ backgroundColor: "var(--surface-s2)", borderColor: "var(--outline-low)", color: "var(--text-med)" }}>
            <div className="flex items-center gap-1" aria-hidden="true">
              <span className="h-2 w-2 rounded-full opacity-50" style={{ backgroundColor: "var(--p-danger-500)" }} />
              <span className="h-2 w-2 rounded-full opacity-50" style={{ backgroundColor: "var(--p-warning-500)" }} />
              <span className="h-2 w-2 rounded-full opacity-50" style={{ backgroundColor: "var(--p-success-500)" }} />
            </div>
            <code className="font-mono-code truncate">{routePattern}</code>
            <span className="shrink-0 font-medium" style={{ color: "var(--text-low)" }}>{isMobile ? "390px" : "Desktop"}</span>
          </div>

          {simState === "loading" && <SkeletonLayout archetype={archetype} viewport={viewport} />}
          {(simState === "empty" || simState === "error" || simState === "unauthorized") && (
            <StateMockup state={simState} surfaceTitle={surface.title} activeLensPersona={activeLensPersona} />
          )}
          {simState === "normal" && (
            <div className="p-3.5">
              {blocks.length === 0 ? (
                <InfoNote tone="brand" icon={<Sparkles className="h-4 w-4" />} title="Aucun bloc structurel défini" action={<Button variant="primary" size="xs" onClick={onPrefillArchetype}>Pré-remplir</Button>}>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
                    Ajoutez un bloc depuis la palette ci-dessus ou pré-remplissez un squelette cohérent selon l&apos;archétype sélectionné.
                  </p>
                </InfoNote>
              ) : (
                <div className="space-y-3">
                  <div className={hasP3Sidebar ? "grid grid-cols-1 items-start gap-3 xl:grid-cols-[minmax(0,1fr)_280px]" : "space-y-3"}>
                    <div className="min-w-0 space-y-3">{renderZone("P1")}{renderZone("P2")}</div>
                    {renderZone("P3")}
                  </div>
                  <p className="text-center text-[10px]" style={{ color: "var(--text-low)" }}>
                    Cliquez un bloc pour l&apos;inspecter ou glissez-déposez pour réordonner.
                  </p>
                </div>
              )}
            </div>
          )}
        </div>
        {isMobile && <div className="mt-1.5 flex justify-center" aria-hidden="true"><div className="h-1 w-24 rounded-full" style={{ backgroundColor: "var(--outline-high)" }} /></div>}
      </div>
    </div>
  );
}
