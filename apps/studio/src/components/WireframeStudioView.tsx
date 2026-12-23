import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  ExternalLink,
  Info,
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
  blockTypeLabel,
  createBlockFromTemplate,
  resolvePreviewRoute,
  validateLoopbackPreviewOrigin,
} from "../data/wireframeCatalog";
import type {
  Fidelity,
  ReadingPriority,
  SurfaceArchetype,
  WireframeBlock,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote } from "./ui";

type ViewMode = "wireframe" | "split" | "preview";

const PREVIEW_ORIGIN_KEY = "routeloom-preview-origin";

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
  const previewProfiles = useStudioStore((s) => s.previewProfiles);
  const activePreviewProfileId = useStudioStore((s) => s.activePreviewProfileId);
  const setActivePreviewProfileId = useStudioStore((s) => s.setActivePreviewProfileId);
  const createPreviewProfile = useStudioStore((s) => s.createPreviewProfile);
  const simulatePreviewProfile = useStudioStore((s) => s.simulatePreviewProfile);
  const clearPreviewCookies = useStudioStore((s) => s.clearPreviewCookies);
  const selectedId = useStudioStore((s) => s.selectedId);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const updateSurface = useStudioStore((s) => s.updateSurface);

  const surface = useMemo(
    () => surfaces.find((s) => s.id === selectedId) ?? surfaces[0] ?? null,
    [surfaces, selectedId],
  );

  const activeProfile = useMemo(
    () => previewProfiles.find((p) => p.id === activePreviewProfileId) ?? null,
    [previewProfiles, activePreviewProfileId],
  );

  const [viewMode, setViewMode] = useState<ViewMode>("split");
  const [draftBlocks, setDraftBlocks] = useState<WireframeBlock[]>(
    () => surface?.wireframe?.blocks ?? [],
  );
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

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
    setDirty(false);
  }, [surface?.id]);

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
    const key: SurfaceArchetype = activeSurface.archetype ?? "bulk_list";
    const preset = ARCHETYPE_WIREFRAME_PRESETS[key].map((b) => ({ ...b }));
    setDraftBlocks(preset);
    setDirty(true);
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
      await updateSurface({
        ...activeSurface,
        fidelity: nextFidelity,
        wireframe: { blocks: draftBlocks },
      });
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
              <ol className="space-y-3">
                {draftBlocks.map((block, index) => (
                  <li key={`${block.block_type}-${index}`} className="at-card p-3.5">
                    <div className="flex items-start gap-3">
                      <BlockSilhouette blockType={block.block_type} />

                      <div className="min-w-0 flex-1 space-y-2">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex items-center gap-1.5">
                            <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                              {index + 1} · {blockTypeLabel(block.block_type)}
                            </Chip>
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
                          className="at-input w-full px-2.5 py-1.5 text-xs font-medium"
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
                      </div>
                    </div>
                  </li>
                ))}
              </ol>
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
