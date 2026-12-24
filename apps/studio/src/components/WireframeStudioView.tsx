import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ClipboardCheck,
  Copy,
  ExternalLink,
  Eye,
  Info,
  Layers,
  LogIn,
  Plus,
  RefreshCw,
  Save,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import type { PreviewSimulationMode } from "../api/client";
import {
  ARCHETYPE_OPTIONS,
  ARCHETYPE_WIREFRAME_PRESETS,
  FIDELITY_OPTIONS,
  WIREFRAME_BLOCK_CATALOG,
  archetypeLabel,
  createBlockFromTemplate,
  resolvePreviewRoute,
  validateLoopbackPreviewOrigin,
} from "../data/wireframeCatalog";
import type {
  Fidelity,
  PageIaBlueprint,
  ReadingPriority,
  SurfaceArchetype,
  WireframeBlock,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, type Tone } from "./ui";
import { BlockInspectorPanel } from "./wireframe/BlockInspectorPanel";
import { InteractiveGrillPanel } from "./wireframe/InteractiveGrillPanel";
import { WireframeVisualCanvas } from "./wireframe/WireframeVisualCanvas";

type ViewMode = "wireframe" | "split" | "preview";

const PREVIEW_ORIGIN_KEY = "routeloom-preview-origin";

const COGNITIVE_LEVEL_META: Record<string, { label: string; tone: Tone }> = {
  calm: { label: "Calme", tone: "success" },
  dense: { label: "Dense", tone: "warning" },
  overloaded: { label: "Surchargé", tone: "danger" },
};

function cloneWireframeBlock(block: WireframeBlock): WireframeBlock {
  return {
    ...block,
    graph_refs: [...(block.graph_refs ?? [])],
    hidden_for_personas: [...(block.hidden_for_personas ?? [])],
  };
}

const SIMULATION_OPTIONS: readonly { mode: PreviewSimulationMode; label: string }[] = [
  { mode: "normal", label: "Normal" },
  { mode: "loading", label: "Chargement" },
  { mode: "error_500", label: "Erreur 500" },
  { mode: "unauthorized_403", label: "403" },
];

const SLUG_RE = /^[a-z0-9][a-z0-9-]{0,30}$/;

function readStoredPreviewOrigin(): string {
  try {
    return window.localStorage.getItem(PREVIEW_ORIGIN_KEY) ?? "";
  } catch {
    return "";
  }
}

function storePreviewOrigin(value: string) {
  try {
    if (value) {
      window.localStorage.setItem(PREVIEW_ORIGIN_KEY, value);
    } else {
      window.localStorage.removeItem(PREVIEW_ORIGIN_KEY);
    }
  } catch {
    // Ignore storage errors in restricted environments.
  }
}

export function WireframeStudioView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const personas = useStudioStore((s) => s.personas);
  const objects = useStudioStore((s) => s.objects);
  const rules = useStudioStore((s) => s.rules);
  const decisions = useStudioStore((s) => s.decisions);
  const previewProfiles = useStudioStore((s) => s.previewProfiles);
  const activePreviewProfileId = useStudioStore((s) => s.activePreviewProfileId);
  const setActivePreviewProfileId = useStudioStore((s) => s.setActivePreviewProfileId);
  const createPreviewProfile = useStudioStore((s) => s.createPreviewProfile);
  const simulatePreviewProfile = useStudioStore((s) => s.simulatePreviewProfile);
  const clearPreviewCookies = useStudioStore((s) => s.clearPreviewCookies);
  const selectedId = useStudioStore((s) => s.selectedId);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const fetchPageIa = useStudioStore((s) => s.fetchPageIa);
  const fetchPageIaPack = useStudioStore((s) => s.fetchPageIaPack);
  const copyPageContract = useStudioStore((s) => s.copyPageContract);
  const setToast = useStudioStore((s) => s.setToast);

  const surface = useMemo(
    () => surfaces.find((s) => s.id === selectedId) ?? surfaces[0] ?? null,
    [surfaces, selectedId],
  );

  const activeProfile = useMemo(
    () => previewProfiles.find((p) => p.id === activePreviewProfileId) ?? null,
    [previewProfiles, activePreviewProfileId],
  );

  const objectsById = useMemo(() => new Map(objects.map((o) => [o.id, o])), [objects]);
  const rulesById = useMemo(() => new Map(rules.map((r) => [r.id, r])), [rules]);
  const decisionsById = useMemo(() => new Map(decisions.map((d) => [d.id, d])), [decisions]);
  const surfacesById = useMemo(() => new Map(surfaces.map((s) => [s.id, s])), [surfaces]);

  const [viewMode, setViewMode] = useState<ViewMode>("split");
  const [draftBlocks, setDraftBlocks] = useState<WireframeBlock[]>(
    () => surface?.wireframe?.blocks ?? [],
  );
  const [draftArchetype, setDraftArchetype] = useState<SurfaceArchetype | undefined>(undefined);
  const [selectedBlockIndex, setSelectedBlockIndex] = useState<number | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  const [blueprint, setBlueprint] = useState<PageIaBlueprint | null>(null);
  const [lensPersonaId, setLensPersonaId] = useState<string>("");
  const [packCopied, setPackCopied] = useState(false);
  const [copyingPack, setCopyingPack] = useState(false);
  const [contractCopied, setContractCopied] = useState(false);
  const [copyingContract, setCopyingContract] = useState(false);
  const [iaPanelOpen, setIaPanelOpen] = useState(false);

  const activeLensPersona = useMemo(
    () => personas.find((p) => p.id === lensPersonaId) ?? null,
    [personas, lensPersonaId],
  );

  const [originInput, setOriginInput] = useState(() => readStoredPreviewOrigin());
  const [appliedOrigin, setAppliedOrigin] = useState(() => {
    const check = validateLoopbackPreviewOrigin(readStoredPreviewOrigin());
    return check.ok ? check.origin : "";
  });
  const [originError, setOriginError] = useState<string | null>(null);
  const [paramValue, setParamValue] = useState("demo-1");
  const [iframeKey, setIframeKey] = useState(0);

  const profileDialogRef = useRef<HTMLDialogElement>(null);
  const [newProfileId, setNewProfileId] = useState("");
  const [newProfileName, setNewProfileName] = useState("");
  const [newProfilePersonaId, setNewProfilePersonaId] = useState("");
  const [newProfileOrigin, setNewProfileOrigin] = useState("http://127.0.0.1:3000");
  const [newProfileError, setNewProfileError] = useState<string | null>(null);
  const [simulating, setSimulating] = useState(false);

  useEffect(() => {
    setDraftBlocks(surface?.wireframe?.blocks ?? []);
    setDraftArchetype(undefined);
    setSelectedBlockIndex(null);
    setDirty(false);
    setPackCopied(false);
  }, [surface?.id]);

  useEffect(() => {
    const surfaceId = surface?.id;
    if (!surfaceId) {
      setBlueprint(null);
      return;
    }
    let cancelled = false;
    setBlueprint(null);
    Promise.resolve()
      .then(() => fetchPageIa(surfaceId))
      .then((res) => {
        if (!cancelled) {
          setBlueprint(res ?? null);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setBlueprint(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [surface?.id, fetchPageIa]);

  if (!surface) {
    return (
      <div className="mx-auto max-w-lg p-12">
        <InfoNote tone="info" title="Aucune Surface disponible">
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Créez ou scannez une Surface pour ouvrir l&apos;atelier Wireframe sémantique.
          </p>
        </InfoNote>
      </div>
    );
  }

  const activeSurface = surface;
  const routePattern = activeSurface.code_binding?.route_pattern ?? "";
  const hasDynamicParam = /\[[^\]]+\]/.test(routePattern);
  const resolvedRoute = routePattern ? resolvePreviewRoute(routePattern, paramValue) : "";
  const studioPort =
    (typeof window !== "undefined" && window.location.port) || "4747";
  const profileBaseOrigin = activeProfile
    ? `http://${activeProfile.id}.localhost:${studioPort}`
    : "";
  const previewUrl = activeProfile
    ? `${profileBaseOrigin}${resolvedRoute || "/"}`
    : appliedOrigin && resolvedRoute
      ? `${appliedOrigin}${resolvedRoute}`
      : "";
  const assistedLoginUrl = activeProfile ? `${profileBaseOrigin}/login` : "";

  function mutateBlocks(updater: (prev: WireframeBlock[]) => WireframeBlock[]) {
    setDraftBlocks((prev) => updater(prev));
    setDirty(true);
  }

  function handleAddBlock(blockType: string) {
    const nextIdx = draftBlocks.length;
    mutateBlocks((prev) => [...prev, createBlockFromTemplate(blockType)]);
    setSelectedBlockIndex(nextIdx);
  }

  function handleAddP2Block(block: WireframeBlock) {
    const nextIdx = draftBlocks.length;
    mutateBlocks((prev) => [...prev, block]);
    setSelectedBlockIndex(nextIdx);
  }

  function handlePrefillArchetype() {
    const key: SurfaceArchetype = activeSurface.archetype ?? draftArchetype ?? "bulk_list";
    const preset = ARCHETYPE_WIREFRAME_PRESETS[key].map(cloneWireframeBlock);
    setDraftBlocks(preset);
    setSelectedBlockIndex(null);
    setDirty(true);
  }

  function handleComposeFromGraph() {
    if (!blueprint) {
      return;
    }
    setDraftBlocks(blueprint.proposed_blocks.map(cloneWireframeBlock));
    if (!activeSurface.archetype && blueprint.inferred_archetype) {
      setDraftArchetype(blueprint.inferred_archetype);
    }
    setSelectedBlockIndex(null);
    setDirty(true);
  }

  async function handleCopyPageContract() {
    setCopyingContract(true);
    try {
      await copyPageContract(activeSurface.id);
      setContractCopied(true);
      window.setTimeout(() => setContractCopied(false), 2000);
    } finally {
      setCopyingContract(false);
    }
  }

  async function handleCopyPageIaPack() {
    setCopyingPack(true);
    try {
      const pack = await fetchPageIaPack(activeSurface.id);
      if (!pack) {
        return;
      }
      const text = JSON.stringify(pack, null, 2);
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
      setPackCopied(true);
      const tokens =
        typeof pack.estimated_tokens === "number" ? ` (${pack.estimated_tokens} tokens)` : "";
      setToast(`Pack Page IA copié${tokens}.`);
      window.setTimeout(() => setPackCopied(false), 2000);
    } finally {
      setCopyingPack(false);
    }
  }

  function handleMove(index: number, delta: -1 | 1) {
    const nextIdx = index + delta;
    if (nextIdx < 0 || nextIdx >= draftBlocks.length) {
      return;
    }
    mutateBlocks((prev) => {
      const copy = [...prev];
      const [moved] = copy.splice(index, 1);
      copy.splice(nextIdx, 0, moved);
      return copy;
    });
    if (selectedBlockIndex === index) {
      setSelectedBlockIndex(nextIdx);
    } else if (selectedBlockIndex === nextIdx) {
      setSelectedBlockIndex(index);
    }
  }

  function handleReorderBlocks(
    fromIndex: number,
    toIndex: number,
    nextPriority?: ReadingPriority,
  ) {
    if (fromIndex < 0 || fromIndex >= draftBlocks.length) {
      return;
    }
    const clampedTo = Math.max(0, Math.min(draftBlocks.length - 1, toIndex));
    if (fromIndex === clampedTo && !nextPriority) {
      return;
    }
    mutateBlocks((prev) => {
      const copy = [...prev];
      const [moved] = copy.splice(fromIndex, 1);
      const updated = nextPriority ? { ...moved, priority: nextPriority } : moved;
      copy.splice(clampedTo, 0, updated);
      return copy;
    });
    if (selectedBlockIndex === fromIndex) {
      setSelectedBlockIndex(clampedTo);
    }
  }

  function handleUpdateBlock(index: number, patch: Partial<WireframeBlock>) {
    mutateBlocks((prev) =>
      prev.map((block, idx) => (idx === index ? { ...block, ...patch } : block)),
    );
  }

  function handleRemoveBlock(index: number) {
    mutateBlocks((prev) => prev.filter((_, idx) => idx !== index));
    if (selectedBlockIndex === index) {
      setSelectedBlockIndex(null);
    } else if (selectedBlockIndex !== null && selectedBlockIndex > index) {
      setSelectedBlockIndex(selectedBlockIndex - 1);
    }
  }

  async function handleSaveWireframe() {
    setSaving(true);
    try {
      const nextFidelity: Fidelity =
        activeSurface.fidelity === "intention" && draftBlocks.length > 0
          ? "wireframe"
          : activeSurface.fidelity;
      const nextArchetype = activeSurface.archetype ?? draftArchetype;
      await updateSurface({
        ...activeSurface,
        fidelity: nextFidelity,
        archetype: nextArchetype,
        wireframe: { blocks: draftBlocks },
      });
      setDraftArchetype(undefined);
      setDirty(false);
    } finally {
      setSaving(false);
    }
  }

  async function handleFidelitySelect(fidelity: Fidelity) {
    await updateSurface({ ...activeSurface, fidelity });
  }

  async function handleArchetypeSelect(raw: string) {
    await updateSurface({
      ...activeSurface,
      archetype: raw === "" ? undefined : (raw as SurfaceArchetype),
    });
  }

  function handleApplyOrigin(e: React.FormEvent) {
    e.preventDefault();
    const res = validateLoopbackPreviewOrigin(originInput);
    if (!res.ok) {
      setOriginError(res.error);
      setAppliedOrigin("");
      return;
    }
    setOriginError(null);
    setAppliedOrigin(res.origin);
    storePreviewOrigin(res.origin);
    setIframeKey((k) => k + 1);
  }

  async function handleCreateProfile(e: React.FormEvent) {
    e.preventDefault();
    const slug = newProfileId.trim().toLowerCase();
    if (!SLUG_RE.test(slug)) {
      setNewProfileError(
        "Slug invalide : utilisez uniquement lettres minuscules, chiffres et tirets (ex. admin-pro).",
      );
      return;
    }
    const originCheck = validateLoopbackPreviewOrigin(newProfileOrigin);
    if (!originCheck.ok || !originCheck.origin) {
      setNewProfileError(
        originCheck.ok
          ? "Indiquez une URL loopback locale (ex. http://127.0.0.1:3000)."
          : originCheck.error,
      );
      return;
    }
    setNewProfileError(null);
    try {
      await createPreviewProfile({
        id: slug,
        name: newProfileName.trim() || slug,
        persona_id: newProfilePersonaId || null,
        upstream_origin: originCheck.origin,
        simulation_mode: "normal",
      });
      setOriginError(null);
      setNewProfileId("");
      setNewProfileName("");
      setNewProfilePersonaId("");
      setNewProfileOrigin("http://127.0.0.1:3000");
      setIframeKey((k) => k + 1);
      profileDialogRef.current?.close();
    } catch (err) {
      setNewProfileError(
        err instanceof Error ? err.message : "Impossible de créer le profil de preview.",
      );
    }
  }

  async function handleSimulate(mode: PreviewSimulationMode) {
    if (!activeProfile) {
      return;
    }
    setSimulating(true);
    try {
      await simulatePreviewProfile(activeProfile.id, mode);
      setIframeKey((k) => k + 1);
    } finally {
      setSimulating(false);
    }
  }

  async function handleClearCookies() {
    if (!activeProfile) {
      return;
    }
    await clearPreviewCookies(activeProfile.id);
    setIframeKey((k) => k + 1);
  }

  return (
    <div className="flex h-full flex-col" style={{ backgroundColor: "var(--surface-s1)" }}>
      {/* Atelier Top Controls */}
      <div
        className="flex flex-wrap items-center justify-between gap-3 border-b px-4 py-2.5"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-med)",
        }}
      >
        <div className="flex flex-wrap items-center gap-3">
          <label htmlFor="wireframe-surface-select" className="visually-hidden">
            Choisir une Surface
          </label>
          <select
            id="wireframe-surface-select"
            value={activeSurface.id}
            onChange={(e) => selectEntity(e.target.value, false)}
            className="at-input px-2.5 py-1.5 text-xs font-medium"
          >
            {surfaces.map((s) => (
              <option key={s.id} value={s.id}>
                {s.title}
                {s.code_binding?.route_pattern ? ` (${s.code_binding.route_pattern})` : ""}
              </option>
            ))}
          </select>

          <div
            className="inline-flex items-center gap-1 rounded-[9px] border p-0.5"
            style={{
              backgroundColor: "var(--surface-s1)",
              borderColor: "var(--outline-low)",
            }}
            aria-label="Fidélité progressive"
          >
            {FIDELITY_OPTIONS.map((opt) => {
              const active = activeSurface.fidelity === opt.value;
              return (
                <button
                  key={opt.value}
                  type="button"
                  aria-pressed={active}
                  onClick={() => void handleFidelitySelect(opt.value)}
                  className="rounded-[6px] px-2 py-1 text-[11px] font-medium transition-colors"
                  style={{
                    backgroundColor: active ? "var(--brand-tint)" : "transparent",
                    color: active ? "var(--brand-text)" : "var(--text-med)",
                  }}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          <label htmlFor="wireframe-archetype-select" className="visually-hidden">
            Archétype de la Surface
          </label>
          <select
            id="wireframe-archetype-select"
            value={activeSurface.archetype ?? ""}
            onChange={(e) => void handleArchetypeSelect(e.target.value)}
            className="at-input px-2.5 py-1.5 text-xs"
          >
            <option value="">Archétype : Aucun</option>
            {ARCHETYPE_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        <div className="at-switcher" role="group" aria-label="Mode d'affichage">
          {(
            [
              ["wireframe", "Wireframe"],
              ["split", "Split"],
              ["preview", "Aperçu live"],
            ] as const
          ).map(([mode, label]) => (
            <button
              key={mode}
              type="button"
              aria-pressed={viewMode === mode}
              onClick={() => setViewMode(mode)}
              className="at-switcher-item"
            >
              {label}
            </button>
          ))}
        </div>
      </div>

      {/* Main Workspace */}
      <div
        className={`grid min-h-0 flex-1 ${
          viewMode === "split" ? "grid-cols-1 lg:grid-cols-2" : "grid-cols-1"
        }`}
      >
        {viewMode !== "preview" && (
          <section
            aria-label="Wireframe sémantique"
            className={`min-h-0 min-w-0 space-y-4 overflow-y-auto p-5 ${
              viewMode === "split" ? "lg:border-r" : ""
            }`}
            style={{ borderColor: "var(--outline-med)" }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <h1 className="font-display text-base font-semibold">
                  Wireframe sémantique
                </h1>
                <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                  {draftBlocks.length} bloc{draftBlocks.length > 1 ? "s" : ""}
                </Chip>
                {dirty && (
                  <Chip tone="warning" dot className="px-1.5 py-0 text-[10px]">
                    Non enregistré
                  </Chip>
                )}
              </div>

              <div className="flex items-center gap-2">
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={handlePrefillArchetype}
                >
                  <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Pré-remplir selon l&apos;archétype</span>
                </Button>
                <Button
                  variant="primary"
                  size="xs"
                  disabled={!dirty || saving}
                  onClick={() => void handleSaveWireframe()}
                >
                  <Save className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>{saving ? "Enregistrement..." : "Enregistrer le Wireframe"}</span>
                </Button>
              </div>
            </div>

            {/* Bandeau Page IA */}
            {(blueprint || personas.length > 0) && (
              <div
                data-testid="page-ia-banner"
                className="at-card space-y-2.5 rounded-[12px] p-3"
                style={{ backgroundColor: "var(--surface-s0)" }}
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    {blueprint && (() => {
                      const budget = blueprint.cognitive_budget;
                      const levelMeta = COGNITIVE_LEVEL_META[budget.level] ?? {
                        label: budget.level,
                        tone: "neutral" as Tone,
                      };
                      return (
                        <>
                          <Chip tone={levelMeta.tone} dot className="px-2 py-0.5 text-[11px]">
                            Budget : {levelMeta.label}
                          </Chip>
                          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                            P1 {budget.p1_blocks}/{budget.p1_max}
                          </Chip>
                          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                            Objets {budget.object_count}
                          </Chip>
                          <Chip
                            tone={budget.divergent_personas > 0 ? "warning" : "neutral"}
                            mono
                            className="tabular-nums px-1.5 py-0 text-[10px]"
                          >
                            Divergences rôles {budget.divergent_personas}
                          </Chip>
                          {!activeSurface.archetype && draftArchetype && (
                            <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                              Archétype proposé : {archetypeLabel(draftArchetype)}
                            </Chip>
                          )}
                        </>
                      );
                    })()}
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    <div className="flex items-center gap-1.5">
                      <Eye
                        className="h-3.5 w-3.5"
                        style={{ color: activeLensPersona ? "var(--brand-text)" : "var(--text-low)" }}
                        aria-hidden="true"
                      />
                      <label htmlFor="wireframe-persona-lens" className="visually-hidden">
                        Lentille Persona
                      </label>
                      <select
                        id="wireframe-persona-lens"
                        aria-label="Lentille Persona"
                        value={lensPersonaId}
                        onChange={(e) => setLensPersonaId(e.target.value)}
                        className="at-input px-2 py-1 text-[11px]"
                      >
                        <option value="">Tous les rôles</option>
                        {personas.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.name} ({p.role})
                          </option>
                        ))}
                      </select>
                    </div>

                    {blueprint && (
                      <>
                        <Button
                          variant="primary"
                          size="xs"
                          onClick={handleComposeFromGraph}
                        >
                          <Layers className="h-3.5 w-3.5" aria-hidden="true" />
                          <span>Composer depuis le graphe (P1/P2/P3)</span>
                        </Button>
                        <Button
                          variant="secondary"
                          size="xs"
                          disabled={copyingPack}
                          onClick={() => void handleCopyPageIaPack()}
                        >
                          {packCopied ? (
                            <ClipboardCheck className="h-3.5 w-3.5" aria-hidden="true" />
                          ) : (
                            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                          )}
                          <span>{packCopied ? "Copié !" : "Copier Pack Page IA"}</span>
                        </Button>
                        <Button
                          variant="secondary"
                          size="xs"
                          disabled={copyingContract}
                          onClick={() => void handleCopyPageContract()}
                          title="Copier un prompt Markdown complet (architecture, RLS, règles, tokens) prêt pour un agent codeur"
                        >
                          {contractCopied ? (
                            <ClipboardCheck className="h-3.5 w-3.5" aria-hidden="true" />
                          ) : (
                            <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                          )}
                          <span>{contractCopied ? "Copié !" : "Copier Contrat de Page"}</span>
                        </Button>
                      </>
                    )}
                  </div>
                </div>

                {blueprint && blueprint.cognitive_budget.warnings.length > 0 && (
                  <ul className="space-y-1 border-t pt-2 text-[11px]" style={{ borderColor: "var(--outline-low)", color: "var(--warning-text)" }}>
                    {blueprint.cognitive_budget.warnings.map((warn, i) => (
                      <li key={i} className="flex items-center gap-1.5">
                        <AlertTriangle className="h-3 w-3 shrink-0" aria-hidden="true" />
                        <span>{warn}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}

            {/* 10 Typed Blocks Palette */}
            <div className="flex flex-wrap gap-1.5" aria-label="Palette des 10 blocs sémantiques">
              {WIREFRAME_BLOCK_CATALOG.map((tpl) => (
                <button
                  key={tpl.type}
                  type="button"
                  title={tpl.description}
                  onClick={() => handleAddBlock(tpl.type)}
                  className="inline-flex cursor-pointer items-center gap-1 rounded-[8px] border px-2 py-1 text-[11px] font-medium transition-colors hover:bg-[var(--brand-tint)]"
                  style={{
                    backgroundColor: "var(--surface-s0)",
                    borderColor: "var(--outline-med)",
                    color: "var(--text-high)",
                  }}
                >
                  <Plus className="h-3 w-3" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                  <span>{tpl.label}</span>
                </button>
              ))}
            </div>

            {/* Visual Low-Fi Wireframe Canvas + Selected Block Inspector */}
            {(() => {
              const selectedBlock =
                selectedBlockIndex !== null ? draftBlocks[selectedBlockIndex] ?? null : null;
              const sideBySideInspector = viewMode === "wireframe" && selectedBlock !== null;

              return (
                <div
                  className={
                    sideBySideInspector
                      ? "grid grid-cols-1 items-start gap-4 lg:grid-cols-[minmax(0,1fr)_320px]"
                      : "space-y-4"
                  }
                >
                  <WireframeVisualCanvas
                    surface={activeSurface}
                    archetype={activeSurface.archetype ?? draftArchetype}
                    blocks={draftBlocks}
                    selectedIndex={selectedBlockIndex}
                    compact={viewMode === "split"}
                    activeLensPersona={activeLensPersona}
                    rulesById={rulesById}
                    objectsById={objectsById}
                    decisionsById={decisionsById}
                    surfacesById={surfacesById}
                    onSelectBlock={setSelectedBlockIndex}
                    onReorderBlocks={handleReorderBlocks}
                    onPrefillArchetype={handlePrefillArchetype}
                  />

                  {selectedBlock && selectedBlockIndex !== null && (
                    <BlockInspectorPanel
                      block={selectedBlock}
                      index={selectedBlockIndex}
                      totalBlocks={draftBlocks.length}
                      surfaces={surfaces}
                      activeLensPersona={activeLensPersona}
                      rulesById={rulesById}
                      objectsById={objectsById}
                      decisionsById={decisionsById}
                      surfacesById={surfacesById}
                      onUpdate={handleUpdateBlock}
                      onMove={handleMove}
                      onRemove={handleRemoveBlock}
                      onClose={() => setSelectedBlockIndex(null)}
                    />
                  )}
                </div>
              );
            })()}

            {/* Panneau pliable interactif « Objets classés & Grill-me de cette page » */}
            {blueprint && (
              <InteractiveGrillPanel
                surface={activeSurface}
                blueprint={blueprint}
                open={iaPanelOpen}
                onToggleOpen={() => setIaPanelOpen((prev) => !prev)}
                onAddP2Block={handleAddP2Block}
              />
            )}
          </section>
        )}

        {viewMode !== "wireframe" && (
          <section
            aria-label="Aperçu maquette vivante locale"
            className="flex min-h-0 flex-col gap-3 p-5"
          >
            {/* Auth Preview Profiles (*.localhost) & Zero-code Simulator */}
            <div className="at-card space-y-2.5 rounded-[12px] p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <ShieldCheck
                    className="h-3.5 w-3.5"
                    style={{ color: activeProfile ? "var(--brand-text)" : "var(--text-med)" }}
                    aria-hidden="true"
                  />
                  <label htmlFor="preview-profile-select" className="text-xs font-medium">
                    Profil de preview
                  </label>
                  <select
                    id="preview-profile-select"
                    value={activeProfile?.id ?? ""}
                    onChange={(e) => {
                      setActivePreviewProfileId(e.target.value || null);
                      setOriginError(null);
                      setIframeKey((k) => k + 1);
                    }}
                    className="at-input px-2.5 py-1 text-xs"
                  >
                    <option value="">Direct loopback</option>
                    {previewProfiles.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name} ({p.id}.localhost)
                      </option>
                    ))}
                  </select>
                </div>

                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => {
                    setNewProfileError(null);
                    profileDialogRef.current?.showModal();
                  }}
                >
                  <Plus className="h-3 w-3" aria-hidden="true" />
                  <span>Profil</span>
                </Button>
              </div>

              {activeProfile && (
                <div
                  className="flex flex-wrap items-center justify-between gap-2 border-t pt-2.5"
                  style={{ borderColor: "var(--outline-low)" }}
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <a
                      href={assistedLoginUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="at-btn at-btn-xs at-btn-secondary"
                    >
                      <LogIn className="h-3 w-3" aria-hidden="true" />
                      <span>Connexion assistée</span>
                    </a>
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => void handleClearCookies()}
                    >
                      <span className="tabular-nums">
                        Effacer session ({activeProfile.cookie_count} cookie
                        {activeProfile.cookie_count > 1 ? "s" : ""})
                      </span>
                    </Button>
                  </div>

                  <div
                    className="at-switcher"
                    role="group"
                    aria-label="Simulateur zéro-code"
                  >
                    {SIMULATION_OPTIONS.map((opt) => {
                      const active = activeProfile.simulation_mode === opt.mode;
                      return (
                        <button
                          key={opt.mode}
                          type="button"
                          disabled={simulating}
                          aria-pressed={active}
                          onClick={() => void handleSimulate(opt.mode)}
                          className="at-switcher-item px-2 text-[11px]"
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>

            {!activeProfile ? (
              <form
                onSubmit={handleApplyOrigin}
                className="at-card flex flex-wrap items-center gap-2 rounded-[12px] p-2.5"
              >
                <label htmlFor="preview-origin-input" className="visually-hidden">
                  URL du serveur local
                </label>
                <input
                  id="preview-origin-input"
                  type="text"
                  value={originInput}
                  onChange={(e) => setOriginInput(e.target.value)}
                  placeholder="http://127.0.0.1:3000"
                  className="at-input font-mono-code min-w-44 flex-1 px-2.5 py-1.5 text-xs"
                />
                {hasDynamicParam && (
                  <>
                    <label htmlFor="preview-param-input" className="visually-hidden">
                      Paramètre dynamique
                    </label>
                    <input
                      id="preview-param-input"
                      type="text"
                      value={paramValue}
                      onChange={(e) => setParamValue(e.target.value)}
                      placeholder="demo-1"
                      className="at-input font-mono-code w-24 px-2 py-1.5 text-xs"
                    />
                  </>
                )}
                <Button type="submit" variant="secondary" size="xs">
                  Appliquer
                </Button>
                {previewUrl && (
                  <>
                    <Button
                      variant="ghost"
                      size="xs"
                      aria-label="Recharger l'aperçu"
                      onClick={() => setIframeKey((k) => k + 1)}
                    >
                      <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                    <a
                      href={previewUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="at-btn at-btn-xs at-btn-ghost"
                      aria-label="Ouvrir dans un nouvel onglet"
                    >
                      <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                    </a>
                  </>
                )}
              </form>
            ) : (
              hasDynamicParam && (
                <div className="at-card flex items-center gap-2 rounded-[12px] p-2.5">
                  <label htmlFor="preview-param-input" className="text-xs font-medium">
                    Paramètre dynamique
                  </label>
                  <input
                    id="preview-param-input"
                    type="text"
                    value={paramValue}
                    onChange={(e) => setParamValue(e.target.value)}
                    placeholder="demo-1"
                    className="at-input font-mono-code w-32 px-2 py-1 text-xs"
                  />
                  <Button
                    variant="ghost"
                    size="xs"
                    aria-label="Recharger l'aperçu"
                    onClick={() => setIframeKey((k) => k + 1)}
                  >
                    <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                  </Button>
                  <a
                    href={previewUrl}
                    target="_blank"
                    rel="noopener noreferrer"
                    className="at-btn at-btn-xs at-btn-ghost"
                    aria-label="Ouvrir dans un nouvel onglet"
                  >
                    <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                  </a>
                </div>
              )
            )}

            {originError && (
              <InfoNote
                tone="danger"
                role="alert"
                icon={<AlertTriangle className="h-4 w-4" />}
                title="Origine de prévisualisation refusée"
              >
                <p className="text-xs">{originError}</p>
              </InfoNote>
            )}

            {!originError && previewUrl ? (
              <div className="at-card flex min-h-80 flex-1 flex-col overflow-hidden rounded-[14px]">
                <div
                  className="flex items-center justify-between gap-2 border-b px-3 py-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--surface-s2)",
                    borderColor: "var(--outline-low)",
                    color: "var(--text-med)",
                  }}
                >
                  <code className="font-mono-code truncate">{previewUrl}</code>
                  <div className="flex items-center gap-1.5">
                    {activeProfile && (
                      <Chip
                        tone={activeProfile.simulation_mode === "normal" ? "brand" : "warning"}
                        mono
                        className="px-1.5 py-0 text-[10px]"
                      >
                        {activeProfile.id} · {activeProfile.simulation_mode}
                      </Chip>
                    )}
                    <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                      {activeProfile ? "Proxy auth *.localhost" : "Loopback uniquement"}
                    </Chip>
                    {activeProfile && !hasDynamicParam && (
                      <>
                        <Button
                          variant="ghost"
                          size="xs"
                          aria-label="Recharger l'aperçu"
                          onClick={() => setIframeKey((k) => k + 1)}
                          className="h-6 w-6 p-0"
                        >
                          <RefreshCw className="h-3 w-3" aria-hidden="true" />
                        </Button>
                        <a
                          href={previewUrl}
                          target="_blank"
                          rel="noopener noreferrer"
                          className="at-btn at-btn-xs at-btn-ghost h-6 w-6 p-0"
                          aria-label="Ouvrir dans un nouvel onglet"
                        >
                          <ExternalLink className="h-3 w-3" aria-hidden="true" />
                        </a>
                      </>
                    )}
                  </div>
                </div>
                <iframe
                  key={`${previewUrl}-${iframeKey}`}
                  title={`Aperçu live de ${activeSurface.title}`}
                  src={previewUrl}
                  sandbox="allow-scripts allow-same-origin allow-forms"
                  referrerPolicy="no-referrer"
                  className="min-h-72 w-full flex-1 bg-white"
                />
              </div>
            ) : !originError ? (
              <InfoNote
                tone="info"
                icon={<Info className="h-4 w-4" />}
                title={
                  routePattern
                    ? "Connectez votre serveur Next.js local"
                    : "Surface sans route liée"
                }
              >
                <p className="text-pretty text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
                  {routePattern ? (
                    <>
                      Démarrez votre application en local puis saisissez son origine (par
                      exemple <code className="font-mono-code">http://127.0.0.1:3000</code>)
                      ou créez un profil auth <code className="font-mono-code">*.localhost</code>{" "}
                      pour comparer le Wireframe et la maquette vivante côte à côte. Seul le
                      loopback local est autorisé par la CSP.
                    </>
                  ) : (
                    <>
                      Cette Surface fantôme n&apos;est pas encore liée à une route de code.
                      Formalisez d&apos;abord ses blocs sémantiques dans le panneau de gauche.
                    </>
                  )}
                </p>
              </InfoNote>
            ) : null}
          </section>
        )}
      </div>

      <dialog ref={profileDialogRef} aria-labelledby="new-preview-profile-title">
        <form onSubmit={(e) => void handleCreateProfile(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-preview-profile-title" className="font-display text-lg font-semibold">
                Nouveau profil de preview auth
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Isole les cookies de session sous un sous-domaine loopback{" "}
                <code className="font-mono-code">*.localhost</code>.
              </p>
            </div>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => profileDialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          {newProfileError && (
            <InfoNote tone="danger" role="alert" title={newProfileError} />
          )}

          <div className="space-y-4">
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label htmlFor="profile-id-input" className="block text-xs font-medium">
                  Slug (sous-domaine)
                </label>
                <input
                  id="profile-id-input"
                  autoFocus
                  required
                  value={newProfileId}
                  onChange={(e) => setNewProfileId(e.target.value)}
                  placeholder="ex. admin-pro"
                  className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
              <div>
                <label htmlFor="profile-name-input" className="block text-xs font-medium">
                  Nom affiché
                </label>
                <input
                  id="profile-name-input"
                  required
                  value={newProfileName}
                  onChange={(e) => setNewProfileName(e.target.value)}
                  placeholder="ex. Admin Pro"
                  className="at-input mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
            </div>

            <div>
              <label htmlFor="profile-origin-input" className="block text-xs font-medium">
                Origine locale (upstream)
              </label>
              <input
                id="profile-origin-input"
                required
                value={newProfileOrigin}
                onChange={(e) => setNewProfileOrigin(e.target.value)}
                placeholder="ex. http://127.0.0.1:3000"
                className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>

            <div>
              <label htmlFor="profile-persona-select" className="block text-xs font-medium">
                Persona associé (optionnel)
              </label>
              <select
                id="profile-persona-select"
                value={newProfilePersonaId}
                onChange={(e) => setNewProfilePersonaId(e.target.value)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              >
                <option value="">Aucun persona spécifique</option>
                {personas.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.role})
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button
              variant="secondary"
              size="sm"
              onClick={() => profileDialogRef.current?.close()}
            >
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Créer le profil
            </Button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
