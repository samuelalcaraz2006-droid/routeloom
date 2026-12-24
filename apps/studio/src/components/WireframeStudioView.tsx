import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  ChevronDown,
  ChevronRight,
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
  Trash2,
  X,
} from "lucide-react";
import type { PreviewSimulationMode } from "../api/client";
import {
  ARCHETYPE_OPTIONS,
  ARCHETYPE_WIREFRAME_PRESETS,
  FIDELITY_OPTIONS,
  WIREFRAME_BLOCK_CATALOG,
  archetypeLabel,
  blockTypeLabel,
  createBlockFromTemplate,
  resolvePreviewRoute,
  validateLoopbackPreviewOrigin,
} from "../data/wireframeCatalog";
import type {
  BusinessRule,
  Decision,
  DomainObject,
  Fidelity,
  PageIaBlueprint,
  PageObjectRole,
  Persona,
  ReadingPriority,
  Surface,
  SurfaceArchetype,
  WireframeBlock,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, type Tone } from "./ui";

type ViewMode = "wireframe" | "split" | "preview";

const PREVIEW_ORIGIN_KEY = "routeloom-preview-origin";
const RANKED_OBJECTS_LIMIT = 15;

const PRIORITY_GROUPS: readonly { key: ReadingPriority; title: string; tone: Tone }[] = [
  { key: "P1", title: "P1 — Décision immédiate", tone: "brand" },
  { key: "P2", title: "P2 — Corps & Onglets", tone: "neutral" },
  { key: "P3", title: "P3 — Drawer & Secondaire", tone: "warning" },
];

const COGNITIVE_LEVEL_META: Record<string, { label: string; tone: Tone }> = {
  calm: { label: "Calme", tone: "success" },
  dense: { label: "Dense", tone: "warning" },
  overloaded: { label: "Surchargé", tone: "danger" },
};

const OBJECT_ROLE_META: Record<PageObjectRole, { label: string; tone: Tone }> = {
  pivot: { label: "Pivot", tone: "brand" },
  satellite: { label: "Satellite", tone: "neutral" },
  technical: { label: "Technique", tone: "warning" },
};

function getBlockPersonaVisibility(
  block: WireframeBlock,
  persona: Persona | null,
  objectsById: Map<string, DomainObject>,
): { hidden: boolean; readOnly: boolean } {
  if (!persona) {
    return { hidden: false, readOnly: false };
  }
  let hidden = block.hidden_for_personas.includes(persona.id);
  let readOnly = false;
  for (const ref of block.graph_refs) {
    if (!ref.startsWith("obj_")) {
      continue;
    }
    const obj = objectsById.get(ref);
    if (!obj) {
      continue;
    }
    const matrixEntries = Object.keys(obj.rls_matrix);
    if (matrixEntries.length === 0) {
      continue;
    }
    const perms = obj.rls_matrix[persona.id];
    if (!perms || (!perms.read && !perms.create && !perms.update && !perms.delete)) {
      hidden = true;
    } else if (perms.read && !perms.create && !perms.update && !perms.delete) {
      readOnly = true;
    }
  }
  return { hidden, readOnly: !hidden && readOnly };
}

function resolveGraphRefLabel(
  ref: string,
  rulesById: Map<string, BusinessRule>,
  objectsById: Map<string, DomainObject>,
  decisionsById: Map<string, Decision>,
  surfacesById: Map<string, Surface>,
): { label: string; tone: Tone } {
  if (ref.startsWith("rm_")) {
    const rule = rulesById.get(ref);
    return { label: rule ? rule.code : ref, tone: rule?.severity === "must" ? "danger" : "warning" };
  }
  if (ref.startsWith("obj_")) {
    const obj = objectsById.get(ref);
    return { label: obj ? obj.name : ref, tone: "brand" };
  }
  if (ref.startsWith("dec_")) {
    const dec = decisionsById.get(ref);
    return { label: dec ? dec.code : ref, tone: "info" };
  }
  if (ref.startsWith("surf_")) {
    const surf = surfacesById.get(ref);
    return { label: surf ? surf.code_binding?.route_pattern || surf.title : ref, tone: "neutral" };
  }
  return { label: ref, tone: "neutral" };
}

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

function BlockSilhouette({ blockType }: { blockType: string }) {
  const barStyle = { backgroundColor: "var(--surface-s3)" };
  const accentStyle = { backgroundColor: "var(--brand-border)" };
  const warnStyle = { backgroundColor: "var(--warning-border)" };

  return (
    <div
      aria-hidden="true"
      className="flex h-12 w-24 shrink-0 flex-col justify-center gap-1 rounded-[8px] border p-2"
      style={{
        backgroundColor: "var(--surface-s1)",
        borderColor: "var(--outline-low)",
      }}
    >
      {blockType === "header" && (
        <>
          <div className="h-2 w-14 rounded-full" style={accentStyle} />
          <div className="h-1.5 w-10 rounded-full" style={barStyle} />
        </>
      )}
      {blockType === "toolbar" && (
        <div className="flex items-center gap-1">
          <div className="h-3 flex-1 rounded-[4px]" style={barStyle} />
          <div className="h-3 w-4 rounded-[4px]" style={accentStyle} />
        </div>
      )}
      {blockType === "primary_action" && (
        <div className="flex justify-end">
          <div className="h-4 w-12 rounded-[5px]" style={accentStyle} />
        </div>
      )}
      {blockType === "kpi_strip" && (
        <div className="grid grid-cols-3 gap-1">
          <div className="h-6 rounded-[4px]" style={barStyle} />
          <div className="h-6 rounded-[4px]" style={accentStyle} />
          <div className="h-6 rounded-[4px]" style={barStyle} />
        </div>
      )}
      {blockType === "data_table" && (
        <>
          <div className="h-1.5 w-full rounded-full" style={accentStyle} />
          <div className="h-1.5 w-full rounded-full" style={barStyle} />
          <div className="h-1.5 w-4/5 rounded-full" style={barStyle} />
        </>
      )}
      {blockType === "form_section" && (
        <>
          <div className="h-2.5 w-full rounded-[4px]" style={barStyle} />
          <div className="h-2.5 w-3/4 rounded-[4px]" style={barStyle} />
        </>
      )}
      {blockType === "detail_panel" && (
        <div className="grid h-full grid-cols-[1fr_2fr] gap-1">
          <div className="rounded-[4px]" style={barStyle} />
          <div className="rounded-[4px]" style={accentStyle} />
        </div>
      )}
      {blockType === "drawer" && (
        <div className="flex h-full justify-end gap-1">
          <div className="flex-1 rounded-[4px] opacity-40" style={barStyle} />
          <div className="w-7 rounded-[4px]" style={accentStyle} />
        </div>
      )}
      {blockType === "empty_state" && (
        <div className="flex flex-col items-center gap-1">
          <div className="h-3 w-3 rounded-full" style={barStyle} />
          <div className="h-1.5 w-10 rounded-full" style={accentStyle} />
        </div>
      )}
      {blockType === "alert_banner" && (
        <div className="flex h-5 items-center gap-1 rounded-[4px] px-1.5" style={warnStyle}>
          <div className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: "var(--warning-dot)" }} />
          <div className="h-1.5 flex-1 rounded-full" style={{ backgroundColor: "var(--surface-s0)" }} />
        </div>
      )}
      {!WIREFRAME_BLOCK_CATALOG.some((t) => t.type === blockType) && (
        <div className="h-3 w-full rounded-[4px]" style={barStyle} />
      )}
    </div>
  );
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
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  const [blueprint, setBlueprint] = useState<PageIaBlueprint | null>(null);
  const [lensPersonaId, setLensPersonaId] = useState<string>("");
  const [packCopied, setPackCopied] = useState(false);
  const [copyingPack, setCopyingPack] = useState(false);
  const [contractCopied, setContractCopied] = useState(false);
  const [copyingContract, setCopyingContract] = useState(false);
  const [directOnlyObjects, setDirectOnlyObjects] = useState(true);
  const [iaPanelOpen, setIaPanelOpen] = useState(false);
  const [showAllRankedObjects, setShowAllRankedObjects] = useState(false);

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
    setDirty(false);
    setPackCopied(false);
    setShowAllRankedObjects(false);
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
    mutateBlocks((prev) => [...prev, createBlockFromTemplate(blockType)]);
  }

  function handlePrefillArchetype() {
    const key: SurfaceArchetype = activeSurface.archetype ?? draftArchetype ?? "bulk_list";
    const preset = ARCHETYPE_WIREFRAME_PRESETS[key].map(cloneWireframeBlock);
    setDraftBlocks(preset);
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
    mutateBlocks((prev) => {
      const nextIdx = index + delta;
      if (nextIdx < 0 || nextIdx >= prev.length) {
        return prev;
      }
      const copy = [...prev];
      const [moved] = copy.splice(index, 1);
      copy.splice(nextIdx, 0, moved);
      return copy;
    });
  }

  function handleUpdateBlock(index: number, patch: Partial<WireframeBlock>) {
    mutateBlocks((prev) =>
      prev.map((block, idx) => (idx === index ? { ...block, ...patch } : block)),
    );
  }

  function handleRemoveBlock(index: number) {
    mutateBlocks((prev) => prev.filter((_, idx) => idx !== index));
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
            className={`flex min-h-0 flex-col gap-4 overflow-y-auto p-5 ${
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

            {draftBlocks.length === 0 ? (
              <InfoNote
                tone="brand"
                icon={<Sparkles className="h-4 w-4" />}
                title="Aucun bloc structurel défini"
                action={
                  <Button
                    variant="primary"
                    size="xs"
                    onClick={handlePrefillArchetype}
                  >
                    Pré-remplir
                  </Button>
                }
              >
                <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
                  Ajoutez un bloc depuis la palette ci-dessus ou pré-remplissez un squelette
                  cohérent selon l&apos;archétype sélectionné avant de coder l&apos;interface.
                </p>
              </InfoNote>
            ) : (
              <div className="space-y-4">
                {PRIORITY_GROUPS.map((group) => {
                  const entries = draftBlocks
                    .map((block, index) => ({ block, index }))
                    .filter((entry) => entry.block.priority === group.key);
                  if (entries.length === 0) {
                    return null;
                  }
                  return (
                    <div key={group.key} className="space-y-2.5">
                      <div className="flex items-center gap-2">
                        <Chip tone={group.tone} mono className="px-2 py-0.5 text-[10px] font-semibold">
                          {group.title}
                        </Chip>
                        <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
                          {entries.length} bloc{entries.length > 1 ? "s" : ""}
                        </span>
                      </div>
                      <ol className="space-y-3">
                        {entries.map(({ block, index }) => {
                          const vis = getBlockPersonaVisibility(
                            block,
                            activeLensPersona,
                            objectsById,
                          );
                          const targetSurface = block.target_surface_id
                            ? surfacesById.get(block.target_surface_id)
                            : undefined;
                          const hasProvenance =
                            Boolean(block.placement) ||
                            block.graph_refs.length > 0 ||
                            Boolean(block.target_surface_id);
                          return (
                            <li
                              key={`${block.block_type}-${index}`}
                              data-persona-hidden={vis.hidden ? "true" : undefined}
                              className={`at-card p-3.5 transition-opacity ${
                                vis.hidden ? "border-dashed opacity-55" : ""
                              }`}
                            >
                              <div className="flex items-start gap-3">
                                <BlockSilhouette blockType={block.block_type} />

                                <div className="min-w-0 flex-1 space-y-2">
                                  <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="flex flex-wrap items-center gap-1.5">
                                      <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                                        {index + 1} · {blockTypeLabel(block.block_type)}
                                      </Chip>
                                      {block.placement && (
                                        <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                                          {block.placement}
                                        </Chip>
                                      )}
                                      {vis.hidden && activeLensPersona && (
                                        <Chip tone="danger" className="px-1.5 py-0 text-[10px]">
                                          Masqué pour {activeLensPersona.name}
                                        </Chip>
                                      )}
                                      {vis.readOnly && (
                                        <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                                          Lecture seule
                                        </Chip>
                                      )}
                                    </div>

                                    <div className="flex items-center gap-1">
                                      <select
                                        aria-label={`Priorité du bloc ${index + 1}`}
                                        value={block.priority}
                                        onChange={(e) =>
                                          handleUpdateBlock(index, {
                                            priority: e.target.value as ReadingPriority,
                                          })
                                        }
                                        className="at-input font-mono-code px-1.5 py-0.5 text-[10px]"
                                      >
                                        <option value="P1">P1</option>
                                        <option value="P2">P2</option>
                                        <option value="P3">P3</option>
                                      </select>
                                      <Button
                                        variant="ghost"
                                        size="xs"
                                        disabled={index === 0}
                                        aria-label={`Monter le bloc ${index + 1}`}
                                        onClick={() => handleMove(index, -1)}
                                        className="h-6 w-6 p-0"
                                      >
                                        <ArrowUp className="h-3 w-3" aria-hidden="true" />
                                      </Button>
                                      <Button
                                        variant="ghost"
                                        size="xs"
                                        disabled={index === draftBlocks.length - 1}
                                        aria-label={`Descendre le bloc ${index + 1}`}
                                        onClick={() => handleMove(index, 1)}
                                        className="h-6 w-6 p-0"
                                      >
                                        <ArrowDown className="h-3 w-3" aria-hidden="true" />
                                      </Button>
                                      <Button
                                        variant="ghost"
                                        size="xs"
                                        aria-label={`Supprimer le bloc ${index + 1}`}
                                        onClick={() => handleRemoveBlock(index)}
                                        className="h-6 w-6 p-0"
                                      >
                                        <Trash2 className="h-3 w-3" aria-hidden="true" />
                                      </Button>
                                    </div>
                                  </div>

                                  <input
                                    type="text"
                                    aria-label={`Libellé du bloc ${index + 1}`}
                                    value={block.label}
                                    onChange={(e) => handleUpdateBlock(index, { label: e.target.value })}
                                    placeholder="Nom du bloc"
                                    className={`at-input w-full px-2.5 py-1.5 text-xs font-medium ${
                                      vis.hidden ? "line-through" : ""
                                    }`}
                                  />

                                  <textarea
                                    rows={2}
                                    aria-label={`Intention du bloc ${index + 1}`}
                                    value={block.intent}
                                    onChange={(e) => handleUpdateBlock(index, { intent: e.target.value })}
                                    placeholder="Quelle intention utilisateur sert ce bloc ?"
                                    className="at-input w-full px-2.5 py-1.5 text-xs"
                                  />

                                  <input
                                    type="text"
                                    aria-label={`Contrainte du bloc ${index + 1}`}
                                    value={block.constraint ?? ""}
                                    onChange={(e) =>
                                      handleUpdateBlock(index, {
                                        constraint: e.target.value.trim() ? e.target.value : undefined,
                                      })
                                    }
                                    placeholder="Contrainte optionnelle (ex. max 4 colonnes, sticky header)"
                                    className="at-input w-full px-2.5 py-1 text-[11px]"
                                  />

                                  {hasProvenance && (
                                    <div className="flex flex-wrap items-center gap-1 pt-0.5">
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
                                      {block.target_surface_id && (
                                        <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                                          → {targetSurface?.code_binding?.route_pattern || targetSurface?.title || block.target_surface_id}
                                        </Chip>
                                      )}
                                    </div>
                                  )}
                                </div>
                              </div>
                            </li>
                          );
                        })}
                      </ol>
                    </div>
                  );
                })}
              </div>
            )}

            {/* Panneau pliable « Objets classés & Grill-me de cette page » */}
            {blueprint && (
              <div className="at-card overflow-hidden rounded-[12px]">
                <button
                  type="button"
                  aria-expanded={iaPanelOpen}
                  onClick={() => setIaPanelOpen((prev) => !prev)}
                  className="flex w-full cursor-pointer items-center justify-between gap-2 px-3.5 py-2.5 text-left text-xs font-semibold hover:bg-[var(--surface-s1)]"
                  style={{ color: "var(--text-high)" }}
                >
                  <span className="flex items-center gap-2">
                    {iaPanelOpen ? (
                      <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />
                    ) : (
                      <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />
                    )}
                    <span>Objets classés &amp; Grill-me de cette page</span>
                  </span>
                  <span className="flex items-center gap-1.5 tabular-nums">
                    <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                      {blueprint.ranked_objects.length} obj.
                    </Chip>
                    {(blueprint.unrepresented_rules.length > 0 ||
                      blueprint.unrepresented_outgoing.length > 0) && (
                      <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
                        {blueprint.unrepresented_rules.length +
                          blueprint.unrepresented_outgoing.length}{" "}
                        oubli{blueprint.unrepresented_rules.length + blueprint.unrepresented_outgoing.length > 1 ? "s" : ""}
                      </Chip>
                    )}
                    <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                      {blueprint.grill_questions.length} Q
                    </Chip>
                  </span>
                </button>

                {iaPanelOpen && (
                  <div
                    className="space-y-4 border-t p-3.5 text-xs"
                    style={{ borderColor: "var(--outline-low)" }}
                  >
                    {/* Unrepresented warnings */}
                    {(blueprint.unrepresented_rules.length > 0 ||
                      blueprint.unrepresented_outgoing.length > 0) && (
                      <InfoNote
                        tone="warning"
                        icon={<AlertTriangle className="h-4 w-4" />}
                        title="Éléments du graphe non représentés"
                      >
                        <div className="space-y-2 text-[11px]">
                          {blueprint.unrepresented_rules.length > 0 && (
                            <div>
                              <span className="font-semibold">Règles non couvertes : </span>
                              <span>{blueprint.unrepresented_rules.join(", ")}</span>
                            </div>
                          )}
                          {blueprint.unrepresented_outgoing.length > 0 && (
                            <div>
                              <span className="font-semibold">Transitions sortantes absentes : </span>
                              <span>{blueprint.unrepresented_outgoing.join(", ")}</span>
                            </div>
                          )}
                        </div>
                      </InfoNote>
                    )}

                    {/* Ranked Objects */}
                    <div className="space-y-2">
                      {(() => {
                        const directCount = blueprint.ranked_objects.filter((o) => o.is_direct).length;
                        const hasInherited = directCount < blueprint.ranked_objects.length;
                        const visibleList =
                          directOnlyObjects && hasInherited && directCount > 0
                            ? blueprint.ranked_objects.filter((o) => o.is_direct)
                            : blueprint.ranked_objects;
                        return (
                          <>
                            <div className="flex flex-wrap items-center justify-between gap-2">
                              <h2 className="font-display text-xs font-semibold">
                                Objets classés ({visibleList.length}
                                {hasInherited ? ` / ${blueprint.ranked_objects.length}` : ""})
                              </h2>
                              {hasInherited && (
                                <Button
                                  variant={directOnlyObjects ? "secondary" : "ghost"}
                                  size="xs"
                                  aria-pressed={directOnlyObjects}
                                  onClick={() => setDirectOnlyObjects((v) => !v)}
                                >
                                  {directOnlyObjects ? "Directs uniquement" : "Afficher hop 2"}
                                </Button>
                              )}
                            </div>
                            {visibleList.length === 0 ? (
                              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                                Aucun objet métier lié à cette Surface.
                              </p>
                            ) : (
                              <>
                                <ul className="space-y-1.5">
                                  {(showAllRankedObjects
                                    ? visibleList
                                    : visibleList.slice(0, RANKED_OBJECTS_LIMIT)
                                  ).map((item) => {
                                    const roleMeta = OBJECT_ROLE_META[item.role];
                                    return (
                                      <li
                                        key={item.object_id}
                                        className="flex flex-wrap items-start justify-between gap-2 rounded-[8px] border px-2.5 py-2"
                                        style={{
                                          backgroundColor: "var(--surface-s1)",
                                          borderColor: "var(--outline-low)",
                                        }}
                                      >
                                        <div className="min-w-0 space-y-0.5">
                                          <div className="flex flex-wrap items-center gap-1.5">
                                            <Chip tone={roleMeta.tone} className="px-1.5 py-0 text-[10px]">
                                              {roleMeta.label}
                                            </Chip>
                                            <Chip
                                              tone={item.is_direct ? "success" : "neutral"}
                                              className="px-1.5 py-0 text-[10px]"
                                            >
                                              {item.is_direct ? "Direct" : "Hérité"}
                                            </Chip>
                                            <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                                              {item.name}
                                            </span>
                                            {item.table_name && (
                                              <code
                                                className="font-mono-code text-[10px]"
                                                style={{ color: "var(--text-low)" }}
                                              >
                                                {item.table_name}
                                              </code>
                                            )}
                                          </div>
                                          <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                                            {item.reason}
                                          </p>
                                        </div>
                                        <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                                          score {item.score}
                                        </Chip>
                                      </li>
                                    );
                                  })}
                                </ul>
                                {visibleList.length > RANKED_OBJECTS_LIMIT && (
                                  <Button
                                    variant="secondary"
                                    size="xs"
                                    onClick={() => setShowAllRankedObjects((prev) => !prev)}
                                  >
                                    {showAllRankedObjects
                                      ? `Réduire (${RANKED_OBJECTS_LIMIT})`
                                      : `Afficher tout (${visibleList.length})`}
                                  </Button>
                                )}
                              </>
                            )}
                          </>
                        );
                      })()}
                    </div>

                    {/* Grill-me questions */}
                    <div className="space-y-2">
                      <h2 className="font-display text-xs font-semibold">
                        Grill-me de cette page ({blueprint.grill_questions.length})
                      </h2>
                      {blueprint.grill_questions.length === 0 ? (
                        <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                          Aucune question ouverte sur cette Surface.
                        </p>
                      ) : (
                        <ul className="space-y-1.5">
                          {blueprint.grill_questions.map((q) => (
                            <li
                              key={q.id}
                              className="space-y-1 rounded-[8px] border px-2.5 py-2"
                              style={{
                                backgroundColor: "var(--surface-s1)",
                                borderColor: "var(--outline-low)",
                              }}
                            >
                              <div className="flex flex-wrap items-center gap-1.5">
                                <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                                  {q.category}
                                </Chip>
                                <span className="font-medium" style={{ color: "var(--text-high)" }}>
                                  {q.question}
                                </span>
                              </div>
                              {q.context && (
                                <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                                  {q.context}
                                </p>
                              )}
                            </li>
                          ))}
                        </ul>
                      )}
                    </div>
                  </div>
                )}
              </div>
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
