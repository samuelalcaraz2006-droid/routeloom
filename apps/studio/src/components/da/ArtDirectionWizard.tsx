import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ArrowRight, Ban, Check, Compass, Link2, Plus, Save, Sliders, X } from "lucide-react";
import type { ArtDirectionBrief } from "../../generated";
import { useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote } from "../ui";
import { DEFAULT_ART_DIRECTION, DIRECTION_PRESETS, ensureDesignContract, extractRefPatterns, type DaDoor } from "./daDefaults";

export interface ArtDirectionWizardProps {
  onJumpToTab?: (tab: "tokens" | "remix" | "radar") => void;
}

const DOORS: readonly { id: DaDoor; label: string; desc: string }[] = [
  { id: "guided", label: "Aiguille-moi", desc: "1 question, 4 directions & rejets" },
  { id: "refs", label: "J'ai des refs", desc: "URLs & notes → motifs structurels" },
  { id: "free", label: "Studio libre", desc: "Accès direct tokens, remix & radar" },
];

export function ArtDirectionWizard({ onJumpToTab }: ArtDirectionWizardProps) {
  const design = useStudioStore((s) => s.design);
  const saveDesignContract = useStudioStore((s) => s.saveDesignContract);

  const [brief, setBrief] = useState<ArtDirectionBrief>(design?.art_direction ?? DEFAULT_ART_DIRECTION);
  const [refInput, setRefInput] = useState("");
  const [saving, setSaving] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (design?.art_direction) setBrief(design.art_direction);
  }, [design?.art_direction]);

  const activeDoor: DaDoor = brief.door === "refs" || brief.door === "free" ? brief.door : "guided";
  const extractedPatterns = useMemo(() => extractRefPatterns(brief.reference_urls), [brief.reference_urls]);

  const patchBrief = (updater: (prev: ArtDirectionBrief) => ArtDirectionBrief) => {
    setSavedNotice(false);
    setBrief(updater);
  };

  function selectDirection(id: string) {
    const p = DIRECTION_PRESETS.find((x) => x.id === id);
    patchBrief((prev) => ({
      ...prev,
      selected_direction: id,
      rejected_directions: prev.rejected_directions.filter((r) => r !== id),
      ...(p
        ? {
            calm_to_spectacular: p.calm_to_spectacular,
            warm_to_surgical: p.warm_to_surgical,
            editorial_to_app: p.editorial_to_app,
            layer_layout: p.layer_layout,
            layer_palette: p.layer_palette,
            layer_motion: p.layer_motion,
          }
        : {}),
    }));
  }

  function toggleReject(id: string) {
    patchBrief((prev) => {
      const has = prev.rejected_directions.includes(id);
      return {
        ...prev,
        selected_direction: !has && prev.selected_direction === id ? "" : prev.selected_direction,
        rejected_directions: has
          ? prev.rejected_directions.filter((r) => r !== id)
          : [...prev.rejected_directions, id],
      };
    });
  }

  function handleAddRef(e: FormEvent) {
    e.preventDefault();
    const cleaned = refInput.trim();
    if (cleaned && !brief.reference_urls.includes(cleaned)) {
      patchBrief((prev) => ({ ...prev, reference_urls: [...prev.reference_urls, cleaned] }));
    }
    setRefInput("");
  }

  async function handleSave() {
    setSaving(true);
    setErrorMsg(null);
    setSavedNotice(false);
    try {
      const base = ensureDesignContract(design);
      await saveDesignContract({ ...base, art_direction: brief, updated_at: new Date().toISOString() });
      setSavedNotice(true);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Échec de l'enregistrement DA.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="space-y-5" data-testid="art-direction-wizard">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>
            Atelier DA Vivant — 3 portes d&apos;entrée
          </h2>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Basculez librement entre guidage, références et réglage direct. Rien n&apos;est figé.
          </p>
        </div>
        <Button variant="primary" size="xs" disabled={saving} onClick={() => void handleSave()}>
          {savedNotice ? <Check className="h-3.5 w-3.5" aria-hidden="true" /> : <Save className="h-3.5 w-3.5" aria-hidden="true" />}
          <span>{saving ? "Enregistrement..." : savedNotice ? "Direction enregistrée" : "Enregistrer la DA"}</span>
        </Button>
      </div>

      {errorMsg && <InfoNote tone="danger" role="alert" title="Enregistrement impossible">{errorMsg}</InfoNote>}

      <div role="group" aria-label="Portes de l'atelier direction artistique" className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        {DOORS.map((door) => {
          const active = activeDoor === door.id;
          const Icon = door.id === "guided" ? Compass : door.id === "refs" ? Link2 : Sliders;
          return (
            <button
              key={door.id}
              type="button"
              aria-pressed={active}
              onClick={() => patchBrief((prev) => ({ ...prev, door: door.id }))}
              className="flex cursor-pointer items-start gap-2.5 rounded-[12px] border p-3 text-left transition-colors"
              style={{
                backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)",
                borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
              }}
            >
              <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color: active ? "var(--brand-text)" : "var(--text-low)" }} aria-hidden="true" />
              <span className="min-w-0">
                <span className="block text-xs font-semibold" style={{ color: active ? "var(--brand-text)" : "var(--text-high)" }}>
                  {door.label}
                </span>
                <span className="block text-[11px]" style={{ color: "var(--text-med)" }}>{door.desc}</span>
              </span>
            </button>
          );
        })}
      </div>

      {activeDoor === "guided" && (
        <div className="space-y-5">
          <section className="at-card space-y-3 rounded-[14px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                Question unique : quelle émotion doit ressortir dans les 3 premières secondes ?
              </h3>
              <Chip tone="neutral" mono className="text-[10px]">
                {brief.rejected_directions.length} rejet(s) actif(s)
              </Chip>
            </div>
            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
              {DIRECTION_PRESETS.map((preset) => {
                const selected = brief.selected_direction === preset.id;
                const rejected = brief.rejected_directions.includes(preset.id);
                return (
                  <div
                    key={preset.id}
                    className="flex flex-col justify-between gap-3 rounded-[12px] border p-3 transition-colors"
                    style={{
                      backgroundColor: rejected ? "var(--danger-tint)" : selected ? "var(--brand-tint)" : "var(--surface-s1)",
                      borderColor: rejected ? "var(--danger-border)" : selected ? "var(--brand-border)" : "var(--outline-low)",
                      opacity: rejected ? 0.85 : 1,
                    }}
                  >
                    <div className="space-y-1">
                      <div className="flex items-center justify-between gap-2">
                        <span
                          className={`text-xs font-semibold ${rejected ? "line-through" : ""}`}
                          style={{ color: rejected ? "var(--danger-text)" : "var(--text-high)" }}
                        >
                          {preset.label}
                        </span>
                        {selected && <Chip tone="brand">Retenue</Chip>}
                        {rejected && <Chip tone="danger">Rejetée</Chip>}
                      </div>
                      <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{preset.tagline}</p>
                      <p className="text-[10px]" style={{ color: "var(--text-low)" }}>{preset.tension}</p>
                    </div>
                    <div className="flex items-center gap-2">
                      <Button variant={selected ? "primary" : "secondary"} size="xs" aria-pressed={selected} onClick={() => selectDirection(preset.id)}>
                        {selected ? "Direction active" : "Choisir"}
                      </Button>
                      <Button
                        variant={rejected ? "danger" : "ghost"}
                        size="xs"
                        aria-pressed={rejected}
                        aria-label={`Je déteste ${preset.label}`}
                        onClick={() => toggleReject(preset.id)}
                      >
                        <Ban className="h-3 w-3" aria-hidden="true" />
                        <span>{rejected ? "Rejeté" : "Je déteste"}</span>
                      </Button>
                    </div>
                  </div>
                );
              })}
            </div>
          </section>

          <section className="at-card space-y-3 rounded-[14px] p-4">
            <h3 className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>
              3 curseurs humains
            </h3>
            <SliderAxis id="axis-calm" left="Calme" right="Spectaculaire" value={brief.calm_to_spectacular} onChange={(v) => patchBrief((p) => ({ ...p, calm_to_spectacular: v }))} />
            <SliderAxis id="axis-warm" left="Chaleureux" right="Chirurgical" value={brief.warm_to_surgical} onChange={(v) => patchBrief((p) => ({ ...p, warm_to_surgical: v }))} />
            <SliderAxis id="axis-editorial" left="Éditorial" right="Applicatif" value={brief.editorial_to_app} onChange={(v) => patchBrief((p) => ({ ...p, editorial_to_app: v }))} />
          </section>
        </div>
      )}

      {activeDoor === "refs" && (
        <section className="at-card space-y-4 rounded-[14px] p-4">
          <form onSubmit={handleAddRef} className="flex flex-wrap gap-2">
            <input
              type="text"
              value={refInput}
              onChange={(e) => setRefInput(e.target.value)}
              placeholder="URL ou note de référence (ex: https://linear.app, grille éditoriale claire)"
              aria-label="Ajouter une référence"
              className="at-input min-w-56 flex-1 px-3 py-1.5 text-xs"
            />
            <Button type="submit" variant="primary" size="xs">
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Ajouter</span>
            </Button>
          </form>

          {brief.reference_urls.length === 0 ? (
            <p className="text-xs" style={{ color: "var(--text-low)" }}>
              Ajoutez 1 à 5 URLs ou notes courtes pour extraire les motifs structurels de votre DA.
            </p>
          ) : (
            <ul className="space-y-1.5">
              {brief.reference_urls.map((ref) => (
                <li
                  key={ref}
                  className="flex items-center justify-between gap-2 rounded-[9px] border px-3 py-1.5 text-xs"
                  style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
                >
                  <span className="truncate font-mono-code text-[11px]" style={{ color: "var(--text-high)" }}>{ref}</span>
                  <button
                    type="button"
                    aria-label={`Retirer ${ref}`}
                    onClick={() => patchBrief((prev) => ({ ...prev, reference_urls: prev.reference_urls.filter((x) => x !== ref) }))}
                    className="cursor-pointer rounded p-0.5 hover:opacity-80"
                    style={{ color: "var(--text-low)" }}
                  >
                    <X className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                </li>
              ))}
            </ul>
          )}

          {extractedPatterns.length > 0 && (
            <div className="space-y-2 border-t pt-3" style={{ borderColor: "var(--outline-low)" }}>
              <div className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>
                Motifs structurels extraits
              </div>
              <div className="flex flex-wrap gap-1.5">
                {extractedPatterns.map((pattern) => <Chip key={pattern} tone="info">{pattern}</Chip>)}
              </div>
            </div>
          )}
        </section>
      )}

      {activeDoor === "free" && (
        <section className="at-card space-y-3 rounded-[14px] p-4">
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Mode expert : accédez directement aux tokens, au remix visuel ou au radar de librairies sans passer par le questionnaire guidé.
          </p>
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" size="xs" onClick={() => onJumpToTab?.("tokens")}>
              <span>Ouvrir Tokens &amp; WCAG</span>
              <ArrowRight className="h-3 w-3" aria-hidden="true" />
            </Button>
            <Button variant="secondary" size="xs" onClick={() => onJumpToTab?.("remix")}>
              <span>Ouvrir Variantes Live</span>
              <ArrowRight className="h-3 w-3" aria-hidden="true" />
            </Button>
            <Button variant="primary" size="xs" onClick={() => onJumpToTab?.("radar")}>
              <span>Ouvrir Radar Librairies</span>
              <ArrowRight className="h-3 w-3" aria-hidden="true" />
            </Button>
          </div>
        </section>
      )}
    </div>
  );
}

function SliderAxis({ id, left, right, value, onChange }: { id: string; left: string; right: string; value: number; onChange: (v: number) => void }) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-xs">
        <label htmlFor={id} className="font-medium" style={{ color: "var(--text-high)" }}>{left} ↔ {right}</label>
        <span className="font-mono-code tabular-nums text-[11px]" style={{ color: "var(--text-med)" }}>{value}</span>
      </div>
      <div className="flex items-center gap-2.5">
        <span className="w-24 text-[10px]" style={{ color: "var(--text-low)" }}>{left}</span>
        <input id={id} type="range" min={0} max={100} value={value} onChange={(e) => onChange(Number(e.target.value))} className="h-1.5 flex-1 cursor-pointer accent-[var(--p-brand-500)]" />
        <span className="w-24 text-right text-[10px]" style={{ color: "var(--text-low)" }}>{right}</span>
      </div>
    </div>
  );
}
