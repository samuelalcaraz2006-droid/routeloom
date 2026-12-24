import { useEffect, useMemo, useState } from "react";
import { Check, Monitor, PauseCircle, Save, Smartphone } from "lucide-react";
import { useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote } from "../ui";
import { DEFAULT_ART_DIRECTION, ensureDesignContract } from "./daDefaults";
import {
  buildSandboxHtml,
  contrastRatio,
  CURATED_PALETTES,
  extractProjectPalette,
  FONT_OPTIONS,
  LAYOUT_OPTIONS,
  MOTION_OPTIONS,
  motionIdToProfile,
  paletteToDesignTokens,
  wcagGrade,
  type SandboxFontPairingId,
  type SandboxLayoutId,
  type SandboxMotionId,
  type SandboxSurfaceState,
  type SandboxViewport,
} from "./sandboxHtmlBuilder";

const STATES: readonly { id: SandboxSurfaceState; label: string }[] = [
  { id: "normal", label: "Normal" },
  { id: "empty", label: "Vide" },
  { id: "loading", label: "Chargement" },
  { id: "error", label: "Erreur" },
];

const isLayout = (v: string | undefined): v is SandboxLayoutId =>
  LAYOUT_OPTIONS.some((x) => x.id === v);
const isMotion = (v: string | undefined): v is SandboxMotionId =>
  MOTION_OPTIONS.some((x) => x.id === v);

export function LiveVariantRemix() {
  const design = useStudioStore((s) => s.design);
  const surfaces = useStudioStore((s) => s.surfaces);
  const objects = useStudioStore((s) => s.objects);
  const saveDesignContract = useStudioStore((s) => s.saveDesignContract);
  const setToast = useStudioStore((s) => s.setToast);

  const projectPalette = useMemo(() => extractProjectPalette(design), [design]);
  const allPalettes = useMemo(() => [projectPalette, ...CURATED_PALETTES], [projectPalette]);

  const initialDir = design?.art_direction ?? DEFAULT_ART_DIRECTION;
  const [surfaceId, setSurfaceId] = useState<string>(() => surfaces[0]?.id ?? "");
  const [simState, setSimState] = useState<SandboxSurfaceState>("normal");
  const [viewport, setViewport] = useState<SandboxViewport>("desktop");
  const [layout, setLayout] = useState<SandboxLayoutId>(
    isLayout(initialDir.layer_layout) ? initialDir.layer_layout : "split_editorial",
  );
  const [paletteId, setPaletteId] = useState<string>(
    allPalettes.some((p) => p.id === initialDir.layer_palette)
      ? initialDir.layer_palette
      : "project",
  );
  const [fontPairing, setFontPairing] = useState<SandboxFontPairingId>("editorial");
  const [motion, setMotion] = useState<SandboxMotionId>(
    isMotion(initialDir.layer_motion) ? initialDir.layer_motion : "spring_220",
  );
  const [reducedMotion, setReducedMotion] = useState<boolean>(
    design?.motion_profile?.prefers_reduced_motion_fallback ?? false,
  );
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!surfaces.some((s) => s.id === surfaceId)) {
      setSurfaceId(surfaces[0]?.id ?? "");
    }
  }, [surfaces, surfaceId]);

  const activeSurface = useMemo(
    () => surfaces.find((s) => s.id === surfaceId) ?? surfaces[0] ?? null,
    [surfaces, surfaceId],
  );
  const linkedObjects = useMemo(() => {
    if (!activeSurface) return [];
    const ids = new Set([...activeSurface.object_refs, ...activeSurface.direct_object_refs]);
    return objects.filter((o) => ids.has(o.id));
  }, [activeSurface, objects]);

  const targetLabels = useMemo(() => {
    const map: Record<string, string> = {};
    for (const s of surfaces) map[s.id] = s.title;
    return map;
  }, [surfaces]);

  const activePalette =
    allPalettes.find((p) => p.id === paletteId) ?? allPalettes[0];
  const inkRatio = contrastRatio(activePalette.ink, activePalette.bg);
  const accentRatio = contrastRatio(activePalette.accentInk, activePalette.accent);
  const inkGrade = wcagGrade(inkRatio);
  const accentGrade = wcagGrade(accentRatio);

  const srcDoc = useMemo(
    () =>
      buildSandboxHtml({
        surface: activeSurface,
        objects: linkedObjects,
        layout,
        palette: activePalette,
        fontPairing,
        motion,
        state: simState,
        viewport,
        reducedMotion,
        targetLabels,
      }),
    [activeSurface, linkedObjects, layout, activePalette, fontPairing, motion, simState, viewport, reducedMotion, targetLabels],
  );

  async function handleApply() {
    setSaving(true);
    setSaved(false);
    setErrorMsg(null);
    try {
      const base = ensureDesignContract(design);
      const prevDir = base.art_direction ?? DEFAULT_ART_DIRECTION;
      const nextTokens = paletteToDesignTokens(activePalette, base.tokens);
      const nextMotion = motionIdToProfile(motion, reducedMotion);
      await saveDesignContract({
        ...base,
        tokens: nextTokens,
        motion_profile: nextMotion,
        art_direction: {
          ...prevDir,
          layer_layout: layout,
          layer_palette: activePalette.id,
          layer_motion: motion,
        },
        updated_at: new Date().toISOString(),
      });
      setSaved(true);
      setToast(`Contrat Design mis à jour (${activePalette.name}).`);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Échec de l'enregistrement du contrat.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="space-y-4" data-testid="live-variant-remix">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>
            Variantes Live — Aperçu sandboxé sur vos vraies Surfaces
          </h2>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Mixez 4 couches indépendantes dans un <code>&lt;iframe sandbox=&quot;allow-scripts&quot;&gt;</code> avant d&apos;appliquer les tokens.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant={reducedMotion ? "warning" : "secondary"}
            size="xs"
            aria-pressed={reducedMotion}
            onClick={() => {
              setSaved(false);
              setReducedMotion((v) => !v);
            }}
          >
            <PauseCircle className="h-3.5 w-3.5" aria-hidden="true" />
            <span>prefers-reduced-motion : {reducedMotion ? "ON" : "OFF"}</span>
          </Button>
          <Button variant="primary" size="xs" disabled={saving} onClick={() => void handleApply()}>
            {saved ? <Check className="h-3.5 w-3.5" aria-hidden="true" /> : <Save className="h-3.5 w-3.5" aria-hidden="true" />}
            <span>{saving ? "Application..." : saved ? "Appliqué !" : "Appliquer au Contrat Design"}</span>
          </Button>
        </div>
      </div>

      {errorMsg && <InfoNote tone="danger" role="alert" title="Enregistrement impossible">{errorMsg}</InfoNote>}

      <div className="at-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] p-3">
        <label className="flex min-w-[220px] flex-1 items-center gap-2 text-xs" style={{ color: "var(--text-med)" }}>
          <span className="shrink-0 font-semibold" style={{ color: "var(--text-high)" }}>Surface</span>
          <select
            aria-label="Choisir une surface"
            value={surfaceId}
            onChange={(e) => setSurfaceId(e.target.value)}
            className="at-input min-w-0 flex-1 px-2.5 py-1 text-xs"
          >
            {surfaces.length === 0 ? (
              <option value="">Aucune surface dans le projet</option>
            ) : (
              surfaces.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.title} {s.code_binding?.route_pattern ? `(${s.code_binding.route_pattern})` : ""}
                </option>
              ))
            )}
          </select>
        </label>

        <div role="group" aria-label="État simulé" className="flex flex-wrap gap-1">
          {STATES.map((st) => (
            <button
              key={st.id}
              type="button"
              aria-pressed={simState === st.id}
              onClick={() => setSimState(st.id)}
              className="cursor-pointer rounded-[8px] border px-2 py-1 text-[11px] font-medium"
              style={{
                backgroundColor: simState === st.id ? "var(--brand-tint)" : "var(--surface-s1)",
                borderColor: simState === st.id ? "var(--brand-border)" : "var(--outline-low)",
                color: simState === st.id ? "var(--brand-text)" : "var(--text-med)",
              }}
            >
              {st.label}
            </button>
          ))}
        </div>

        <div role="group" aria-label="Viewport" className="flex gap-1">
          <Button variant={viewport === "desktop" ? "primary" : "secondary"} size="xs" aria-pressed={viewport === "desktop"} onClick={() => setViewport("desktop")}>
            <Monitor className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Desktop 1280</span>
          </Button>
          <Button variant={viewport === "mobile" ? "primary" : "secondary"} size="xs" aria-pressed={viewport === "mobile"} onClick={() => setViewport("mobile")}>
            <Smartphone className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Mobile 375</span>
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-4">
        <LayerSelect
          title="Layout"
          ariaLabel="Couche Layout"
          value={layout}
          options={LAYOUT_OPTIONS.map((o) => ({ id: o.id, label: o.label }))}
          onChange={(v) => { setSaved(false); setLayout(v as SandboxLayoutId); }}
        />

        <div className="at-card space-y-2 rounded-[12px] p-3">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>Palette</span>
            <Chip
              tone={inkGrade === "AAA" || inkGrade === "AA" ? "success" : inkGrade === "AA+" ? "warning" : "danger"}
              mono
              className="text-[10px]"
            >
              {inkRatio ? `${inkRatio.toFixed(1)}:1 ${inkGrade}` : "WCAG n/a"}
            </Chip>
          </div>
          <select
            aria-label="Couche Palette"
            value={activePalette.id}
            onChange={(e) => { setSaved(false); setPaletteId(e.target.value); }}
            className="at-input w-full px-2 py-1 text-xs"
          >
            {allPalettes.map((p) => (
              <option key={p.id} value={p.id}>{p.name}</option>
            ))}
          </select>
          <div className="flex items-center justify-between gap-1 pt-0.5">
            <div className="flex items-center gap-1" aria-hidden="true">
              {[activePalette.bg, activePalette.card, activePalette.ink, activePalette.accent].map((hex, i) => (
                <span key={i} className="h-3.5 w-3.5 rounded-[4px] border" style={{ backgroundColor: hex, borderColor: "var(--outline-med)" }} />
              ))}
            </div>
            <span className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
              CTA {accentRatio ? `${accentRatio.toFixed(1)}:1 ${accentGrade}` : "n/a"}
            </span>
          </div>
        </div>

        <LayerSelect
          title="Typo"
          ariaLabel="Couche Typo"
          value={fontPairing}
          options={FONT_OPTIONS.map((o) => ({ id: o.id, label: o.label }))}
          onChange={(v) => { setSaved(false); setFontPairing(v as SandboxFontPairingId); }}
        />

        <LayerSelect
          title="Motion"
          ariaLabel="Couche Motion"
          value={motion}
          options={MOTION_OPTIONS.map((o) => ({ id: o.id, label: o.label }))}
          onChange={(v) => { setSaved(false); setMotion(v as SandboxMotionId); }}
        />
      </div>

      <section
        data-testid="remix-preview-card"
        data-layout={layout}
        data-palette={activePalette.id}
        data-motion={motion}
        data-typo={fontPairing}
        data-viewport={viewport}
        data-reduced-motion={String(reducedMotion)}
        aria-label="Aperçu sandboxé de la surface sélectionnée"
        className="at-card flex justify-center overflow-hidden rounded-[16px] p-3"
        style={{ backgroundColor: "var(--surface-s1)" }}
      >
        <iframe
          sandbox="allow-scripts"
          title={`Aperçu sandboxé : ${activeSurface?.title ?? "Surface"}`}
          srcDoc={srcDoc}
          className="rounded-[12px] border bg-white transition-[width] duration-200"
          style={{
            width: viewport === "mobile" ? "375px" : "100%",
            height: "540px",
            borderColor: "var(--outline-med)",
          }}
        />
      </section>
    </div>
  );
}

function LayerSelect({
  title,
  ariaLabel,
  value,
  options,
  onChange,
}: {
  title: string;
  ariaLabel: string;
  value: string;
  options: readonly { id: string; label: string }[];
  onChange: (next: string) => void;
}) {
  return (
    <div className="at-card space-y-2 rounded-[12px] p-3">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>{title}</span>
      </div>
      <div role="group" aria-label={ariaLabel} className="grid grid-cols-2 gap-1">
        {options.map((opt) => {
          const active = value === opt.id;
          return (
            <button
              key={opt.id}
              type="button"
              aria-pressed={active}
              onClick={() => onChange(opt.id)}
              className="cursor-pointer truncate rounded-[7px] border px-2 py-1 text-[11px] font-medium"
              style={{
                backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s1)",
                borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                color: active ? "var(--brand-text)" : "var(--text-med)",
              }}
            >
              {opt.label}
            </button>
          );
        })}
      </div>
    </div>
  );
}
