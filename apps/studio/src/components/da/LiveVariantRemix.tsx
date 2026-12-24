import { useEffect, useState } from "react";
import { Check, PauseCircle, Save, Sparkles } from "lucide-react";
import { useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote } from "../ui";
import { DEFAULT_ART_DIRECTION, ensureDesignContract, type DaLayerVariant } from "./daDefaults";

const VARIANTS: readonly DaLayerVariant[] = ["A", "B", "C"];
const LAYOUT_META: Record<DaLayerVariant, { label: string; desc: string }> = {
  A: { label: "Éditorial", desc: "Split asymétrique aéré" },
  B: { label: "Console", desc: "KPI en tête + liste dense" },
  C: { label: "Terrain", desc: "Cartes tactiles franches" },
};
const PALETTE_META: Record<DaLayerVariant, { label: string; bg: string; card: string; border: string; ink: string; muted: string; accent: string; accentInk: string }> = {
  A: { label: "Papier & Encre", bg: "#faf7f2", card: "#ffffff", border: "#e3dcd0", ink: "#1c1917", muted: "#57534e", accent: "#b45309", accentInk: "#ffffff" },
  B: { label: "Obsidienne & Cobalt", bg: "#0f172a", card: "#1e293b", border: "#334155", ink: "#f8fafc", muted: "#94a3b8", accent: "#38bdf8", accentInk: "#082f49" },
  C: { label: "Lin & Émeraude", bg: "#f4f8f5", card: "#ffffff", border: "#cce0d3", ink: "#102a1d", muted: "#3f6250", accent: "#0f766e", accentInk: "#ffffff" },
};
const MOTION_META: Record<DaLayerVariant, { label: string; ms: number; easing: string; liftClass: string }> = {
  A: { label: "Calme (120ms)", ms: 120, easing: "ease-out", liftClass: "hover:opacity-95" },
  B: { label: "Tactile (220ms)", ms: 220, easing: "cubic-bezier(0.22, 1, 0.36, 1)", liftClass: "hover:-translate-y-0.5 active:scale-[0.98]" },
  C: { label: "Cinétique (380ms)", ms: 380, easing: "cubic-bezier(0.16, 1, 0.3, 1)", liftClass: "hover:-translate-y-1 hover:scale-[1.01] active:scale-[0.97]" },
};

const asVariant = (raw: string | undefined, fallback: DaLayerVariant): DaLayerVariant =>
  raw === "A" || raw === "B" || raw === "C" ? raw : fallback;

export function LiveVariantRemix() {
  const design = useStudioStore((s) => s.design);
  const saveDesignContract = useStudioStore((s) => s.saveDesignContract);

  const initialDir = design?.art_direction ?? DEFAULT_ART_DIRECTION;
  const [layout, setLayout] = useState<DaLayerVariant>(asVariant(initialDir.layer_layout, "C"));
  const [palette, setPalette] = useState<DaLayerVariant>(asVariant(initialDir.layer_palette, "C"));
  const [motion, setMotion] = useState<DaLayerVariant>(asVariant(initialDir.layer_motion, "B"));
  const [reducedMotion, setReducedMotion] = useState(design?.motion_profile?.prefers_reduced_motion_fallback ?? false);
  const [pulseCount, setPulseCount] = useState(0);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (design?.art_direction) {
      setLayout(asVariant(design.art_direction.layer_layout, "C"));
      setPalette(asVariant(design.art_direction.layer_palette, "C"));
      setMotion(asVariant(design.art_direction.layer_motion, "B"));
    }
  }, [design?.art_direction]);

  const pal = PALETTE_META[palette];
  const mot = MOTION_META[motion];
  const transitionStyle = reducedMotion
    ? "none"
    : `transform ${mot.ms}ms ${mot.easing}, opacity ${mot.ms}ms ease, border-color ${mot.ms}ms ease`;
  const motionClass = reducedMotion ? "" : mot.liftClass;

  async function handleSave() {
    setSaving(true);
    setSaved(false);
    setErrorMsg(null);
    try {
      const base = ensureDesignContract(design);
      const prevDir = base.art_direction ?? DEFAULT_ART_DIRECTION;
      await saveDesignContract({
        ...base,
        art_direction: { ...prevDir, layer_layout: layout, layer_palette: palette, layer_motion: motion },
        updated_at: new Date().toISOString(),
      });
      setSaved(true);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Échec de l'enregistrement du remix.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="space-y-5" data-testid="live-variant-remix">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>
            Variantes Live — 3 couches indépendantes
          </h2>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Testez la sensation réelle (HTML/CSS pur sandboxé) avant de figer le contrat.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button variant={reducedMotion ? "warning" : "secondary"} size="xs" aria-pressed={reducedMotion} onClick={() => setReducedMotion((v) => !v)}>
            <PauseCircle className="h-3.5 w-3.5" aria-hidden="true" />
            <span>prefers-reduced-motion : {reducedMotion ? "ON" : "OFF"}</span>
          </Button>
          <Button variant="primary" size="xs" disabled={saving} onClick={() => void handleSave()}>
            {saved ? <Check className="h-3.5 w-3.5" aria-hidden="true" /> : <Save className="h-3.5 w-3.5" aria-hidden="true" />}
            <span>{saving ? "Enregistrement..." : saved ? "Remix enregistré" : "Enregistrer ce remix"}</span>
          </Button>
        </div>
      </div>

      {errorMsg && <InfoNote tone="danger" role="alert" title="Enregistrement impossible">{errorMsg}</InfoNote>}

      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <LayerPicker title="Layout" value={layout} activeLabel={LAYOUT_META[layout].label} onChange={(v) => { setSaved(false); setLayout(v); }} />
        <LayerPicker title="Palette" value={palette} activeLabel={PALETTE_META[palette].label} onChange={(v) => { setSaved(false); setPalette(v); }} />
        <LayerPicker title="Motion" value={motion} activeLabel={MOTION_META[motion].label} onChange={(v) => { setSaved(false); setMotion(v); }} />
      </div>

      <section
        data-testid="remix-preview-card"
        data-layout={layout}
        data-palette={palette}
        data-motion={motion}
        data-reduced-motion={String(reducedMotion)}
        aria-label="Aperçu interactif de la combinaison DA"
        className="rounded-[18px] border p-5"
        style={{ backgroundColor: pal.bg, borderColor: pal.border, color: pal.ink, transition: transitionStyle }}
      >
        <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sparkles className="h-4 w-4" style={{ color: pal.accent }} aria-hidden="true" />
            <span className="text-xs font-semibold">Combo {layout} · {palette} · {motion}</span>
          </div>
          <Chip tone={reducedMotion ? "warning" : "info"} mono className="text-[10px]">
            {reducedMotion ? "transitions désactivées" : `${mot.ms}ms`}
          </Chip>
        </div>

        <div className={layout === "A" ? "grid grid-cols-1 gap-4 md:grid-cols-[1.4fr_1fr]" : layout === "B" ? "space-y-3" : "grid grid-cols-1 gap-3 sm:grid-cols-3"}>
          <div className={`rounded-[14px] border p-4 ${motionClass}`} style={{ backgroundColor: pal.card, borderColor: pal.border, transition: transitionStyle }}>
            <div className="text-[10px] font-semibold uppercase tracking-[0.06em]" style={{ color: pal.muted }}>Aperçu carte principale</div>
            <h3 className="mt-1 font-display text-lg font-semibold leading-tight">Décision produit validée en 15 secondes</h3>
            <p className="mt-1.5 text-xs leading-relaxed" style={{ color: pal.muted }}>
              Survolez ou cliquez les éléments pour ressentir le rythme ({LAYOUT_META[layout].desc}).
            </p>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={() => setPulseCount((c) => c + 1)}
                className={`cursor-pointer rounded-[10px] px-3 py-1.5 text-xs font-semibold ${motionClass}`}
                style={{ backgroundColor: pal.accent, color: pal.accentInk, transition: transitionStyle }}
              >
                Tester l&apos;action ({pulseCount})
              </button>
              <span className="rounded-full border px-2 py-0.5 text-[10px]" style={{ borderColor: pal.border, color: pal.muted }}>WCAG vérifié</span>
            </div>
          </div>

          <div className={`rounded-[14px] border p-4 ${motionClass}`} style={{ backgroundColor: pal.card, borderColor: pal.border, transition: transitionStyle }}>
            <div className="text-[10px] uppercase tracking-[0.06em]" style={{ color: pal.muted }}>Score lisibilité</div>
            <div className="mt-1 font-mono-code tabular-nums text-2xl font-bold" style={{ color: pal.accent }}>94%</div>
            <div className="mt-1 text-[11px]" style={{ color: pal.muted }}>Palette : {pal.label}</div>
          </div>

          {layout !== "A" && (
            <div className={`rounded-[14px] border p-4 ${motionClass}`} style={{ backgroundColor: pal.card, borderColor: pal.border, transition: transitionStyle }}>
              <div className="text-[10px] uppercase tracking-[0.06em]" style={{ color: pal.muted }}>Poids JS cible</div>
              <div className="mt-1 font-mono-code tabular-nums text-lg font-semibold">
                {motion === "A" ? "Ultra-léger" : motion === "B" ? "Équilibré" : "Sur mesure"}
              </div>
              <div className="mt-1 text-[11px]" style={{ color: pal.muted }}>Motion : {mot.label}</div>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}

function LayerPicker({ title, value, activeLabel, onChange }: { title: string; value: DaLayerVariant; activeLabel: string; onChange: (n: DaLayerVariant) => void }) {
  return (
    <div className="at-card space-y-2 rounded-[12px] p-3">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>{title}</span>
        <span className="text-[11px] font-medium" style={{ color: "var(--text-med)" }}>{activeLabel}</span>
      </div>
      <div role="group" aria-label={`Couche ${title}`} className="grid grid-cols-3 gap-1.5">
        {VARIANTS.map((variant) => {
          const active = value === variant;
          return (
            <button
              key={variant}
              type="button"
              aria-pressed={active}
              onClick={() => onChange(variant)}
              className="cursor-pointer rounded-[8px] border px-2 py-1 text-xs font-semibold transition-colors"
              style={{
                backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s1)",
                borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                color: active ? "var(--brand-text)" : "var(--text-med)",
              }}
            >
              {variant}
            </button>
          );
        })}
      </div>
    </div>
  );
}
