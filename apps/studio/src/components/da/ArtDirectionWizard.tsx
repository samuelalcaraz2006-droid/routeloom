import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ArrowRight, Ban, Check, ChevronDown, Compass, Link2, Plus, RefreshCw, Save, Settings2, Sliders, Sparkles, X } from "lucide-react";
import { api, type AiConfigInput, type AiConfigView, type AiProviderKind, type AiTestResponse, type ArtDirectionDirection, type ArtDirectionResponse } from "../../api/client";
import type { ArtDirectionBrief } from "../../generated";
import { useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote } from "../ui";
import { DEFAULT_ART_DIRECTION, DIRECTION_PRESETS, ensureDesignContract, extractRefPatterns, type DaDoor } from "./daDefaults";
import { paletteToDesignTokens } from "./sandboxHtmlBuilder";

export interface ArtDirectionWizardProps { onJumpToTab?: (tab: "tokens" | "remix" | "radar") => void; }

const DOORS: readonly { id: DaDoor; label: string; desc: string }[] = [
  { id: "guided", label: "Aiguille-moi", desc: "1 question, 4 directions & rejets" },
  { id: "refs", label: "J'ai des refs", desc: "URLs & notes → motifs structurels" },
  { id: "free", label: "Studio libre", desc: "Accès direct tokens, remix & radar" },
];

const PROVIDER_PRESETS: readonly { id: string; label: string; kind: AiProviderKind; base_url: string; model: string; api_key_env: string; cli_binary: string }[] = [
  { id: "openrouter", label: "OpenRouter", kind: "openai_compatible", base_url: "https://openrouter.ai/api/v1", model: "anthropic/claude-3.5-sonnet", api_key_env: "OPENROUTER_API_KEY", cli_binary: "" },
  { id: "anthropic", label: "Anthropic", kind: "anthropic", base_url: "https://api.anthropic.com", model: "claude-3-5-sonnet-latest", api_key_env: "ANTHROPIC_API_KEY", cli_binary: "" },
  { id: "ollama", label: "Ollama", kind: "openai_compatible", base_url: "http://127.0.0.1:11434/v1", model: "qwen2.5-coder:7b", api_key_env: "", cli_binary: "" },
  { id: "cli", label: "CLI local", kind: "cli", base_url: "", model: "", api_key_env: "", cli_binary: "claude" },
];

const EMPTY_AI: AiConfigInput = { provider_kind: "none", base_url: "", model: "", api_key_env: "", cli_binary: "", cli_args: [] };

export function ArtDirectionWizard({ onJumpToTab }: ArtDirectionWizardProps) {
  const design = useStudioStore((s) => s.design);
  const surfaces = useStudioStore((s) => s.surfaces);
  const saveDesignContract = useStudioStore((s) => s.saveDesignContract);
  const setToast = useStudioStore((s) => s.setToast);

  const [brief, setBrief] = useState<ArtDirectionBrief>(design?.art_direction ?? DEFAULT_ART_DIRECTION);
  const [refInput, setRefInput] = useState("");
  const [saving, setSaving] = useState(false);
  const [savedNotice, setSavedNotice] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [rebound, setRebound] = useState<ArtDirectionResponse | null>(null);
  const [rebounding, setRebounding] = useState(false);
  const [aiOpen, setAiOpen] = useState(false);
  const [aiCfg, setAiCfg] = useState<AiConfigView>({ ...EMPTY_AI, api_key_present: false, offline: false, no_ai: false });
  const [aiSaving, setAiSaving] = useState(false);
  const [aiTesting, setAiTesting] = useState(false);
  const [aiTestResult, setAiTestResult] = useState<AiTestResponse | null>(null);
  const [aiError, setAiError] = useState<string | null>(null);

  useEffect(() => { if (design?.art_direction) setBrief(design.art_direction); }, [design?.art_direction]);
  useEffect(() => {
    if (!aiOpen) return;
    let active = true;
    void api.fetchAiConfig().then((cfg) => { if (active) setAiCfg(cfg); }).catch((e) => { if (active) setAiError(e instanceof Error ? e.message : "BYO-AI indisponible."); });
    return () => { active = false; };
  }, [aiOpen]);

  const activeDoor: DaDoor = brief.door === "refs" || brief.door === "free" ? brief.door : "guided";
  const extractedPatterns = useMemo(() => extractRefPatterns(brief.reference_urls), [brief.reference_urls]);
  const patchBrief = (updater: (prev: ArtDirectionBrief) => ArtDirectionBrief) => { setSavedNotice(false); setBrief(updater); };

  async function triggerRebound(nextBrief: ArtDirectionBrief) {
    setRebounding(true); setErrorMsg(null);
    try {
      setRebound(await api.generateArtDirection({
        surface_id: surfaces[0]?.id, door: nextBrief.door, prompt: "",
        rejected_directions: nextBrief.rejected_directions,
        sliders: { calm_to_spectacular: nextBrief.calm_to_spectacular, warm_to_surgical: nextBrief.warm_to_surgical, editorial_to_app: nextBrief.editorial_to_app },
        reference_urls: nextBrief.reference_urls,
      }));
    } catch {
      setRebound({ source: "maieutic-local", summary: "Hors-ligne", rebound_note: `${nextBrief.rejected_directions.length} rejet(s) mémorisés localement.`, directions: [] });
    } finally { setRebounding(false); }
  }

  function selectDirection(id: string) {
    const p = DIRECTION_PRESETS.find((x) => x.id === id);
    patchBrief((prev) => ({
      ...prev, selected_direction: id, rejected_directions: prev.rejected_directions.filter((r) => r !== id),
      ...(p ? { calm_to_spectacular: p.calm_to_spectacular, warm_to_surgical: p.warm_to_surgical, editorial_to_app: p.editorial_to_app, layer_layout: p.layer_layout, layer_palette: p.layer_palette, layer_motion: p.layer_motion } : {}),
    }));
  }

  function toggleReject(id: string) {
    const has = brief.rejected_directions.includes(id);
    const next: ArtDirectionBrief = {
      ...brief, selected_direction: !has && brief.selected_direction === id ? "" : brief.selected_direction,
      rejected_directions: has ? brief.rejected_directions.filter((r) => r !== id) : [...brief.rejected_directions, id],
    };
    patchBrief(() => next);
    if (!has) void triggerRebound(next);
  }

  async function applyReboundDirection(dir: ArtDirectionDirection) {
    setSaving(true); setErrorMsg(null);
    try {
      const base = ensureDesignContract(design);
      const nextTokens = paletteToDesignTokens({ id: dir.id, name: dir.name, bg: dir.palette.bg, card: dir.palette.card, border: dir.palette.border, ink: dir.palette.ink, muted: dir.palette.muted, accent: dir.palette.accent, accentInk: dir.palette.accent_ink }, base.tokens);
      await saveDesignContract({
        ...base, tokens: nextTokens,
        motion_profile: { style: dir.motion_ms === 0 ? "reduced" : dir.motion_ms <= 140 ? "calm" : dir.motion_ms <= 260 ? "tactile" : "kinetic", duration_ms_min: Math.max(0, Math.round(dir.motion_ms * 0.6)), duration_ms_max: dir.motion_ms, prefers_reduced_motion_fallback: true, allow_3d_depth: dir.motion_ms >= 320 },
        art_direction: { ...brief, selected_direction: dir.id, layer_layout: dir.layout, layer_palette: dir.id },
        updated_at: new Date().toISOString(),
      });
      setToast(`Direction « ${dir.name} » appliquée au Contrat Design.`);
    } catch (err) { setErrorMsg(err instanceof Error ? err.message : "Échec de l'application."); } finally { setSaving(false); }
  }

  async function handleSaveAi() {
    setAiSaving(true); setAiError(null);
    try {
      const { provider_kind, base_url, model, api_key_env, cli_binary, cli_args } = aiCfg;
      setAiCfg(await api.saveAiConfig({ provider_kind, base_url, model, api_key_env, cli_binary, cli_args }));
      setToast("Configuration BYO-AI enregistrée hors dépôt.");
    } catch (err) { setAiError(err instanceof Error ? err.message : "Échec BYO-AI."); } finally { setAiSaving(false); }
  }

  async function handleTestAi() {
    setAiTesting(true); setAiError(null); setAiTestResult(null);
    try { setAiTestResult(await api.testAiProvider()); }
    catch (err) { setAiError(err instanceof Error ? err.message : "Test BYO-AI impossible."); }
    finally { setAiTesting(false); }
  }

  function handleAddRef(e: FormEvent) {
    e.preventDefault();
    const cleaned = refInput.trim();
    if (cleaned && !brief.reference_urls.includes(cleaned)) patchBrief((prev) => ({ ...prev, reference_urls: [...prev.reference_urls, cleaned] }));
    setRefInput("");
  }

  async function handleSave() {
    setSaving(true); setErrorMsg(null); setSavedNotice(false);
    try {
      const base = ensureDesignContract(design);
      await saveDesignContract({ ...base, art_direction: brief, updated_at: new Date().toISOString() });
      setSavedNotice(true);
    } catch (err) { setErrorMsg(err instanceof Error ? err.message : "Échec de l'enregistrement DA."); } finally { setSaving(false); }
  }

  return (
    <div className="space-y-5" data-testid="art-direction-wizard">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>Atelier DA Vivant — 3 portes d&apos;entrée</h2>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>Basculez librement entre guidage, références et réglage direct. Rejeter une piste déclenche le Rebond du DA.</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="secondary" size="xs" aria-expanded={aiOpen} onClick={() => setAiOpen((v) => !v)}>
            <Settings2 className="h-3.5 w-3.5" aria-hidden="true" /><span>Configuration BYO-AI</span>
            <ChevronDown className={`h-3 w-3 transition-transform ${aiOpen ? "rotate-180" : ""}`} aria-hidden="true" />
          </Button>
          <Button variant="primary" size="xs" disabled={saving} onClick={() => void handleSave()}>
            {savedNotice ? <Check className="h-3.5 w-3.5" aria-hidden="true" /> : <Save className="h-3.5 w-3.5" aria-hidden="true" />}
            <span>{saving ? "Enregistrement..." : savedNotice ? "Direction enregistrée" : "Enregistrer la DA"}</span>
          </Button>
        </div>
      </div>

      {aiOpen && (
        <section className="at-card space-y-3 rounded-[14px] p-4" data-testid="byo-ai-drawer">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>Configuration BYO-AI (optionnelle)</h3>
              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>Vos clés restent uniquement dans vos variables d&apos;environnement — aucun secret n&apos;est écrit sur disque ni dans Git.</p>
            </div>
            <div className="flex gap-1.5">
              {aiCfg.offline && <Chip tone="warning">offline</Chip>}
              <Chip tone={aiCfg.api_key_present ? "success" : "neutral"}>{aiCfg.api_key_present ? "Clé détectée" : "Sans clé env"}</Chip>
            </div>
          </div>
          <div className="flex flex-wrap gap-1.5">
            {PROVIDER_PRESETS.map((p) => (
              <Button key={p.id} variant={aiCfg.provider_kind === p.kind && aiCfg.base_url === p.base_url ? "primary" : "secondary"} size="xs" onClick={() => setAiCfg((prev) => ({ ...prev, provider_kind: p.kind, base_url: p.base_url, model: p.model, api_key_env: p.api_key_env, cli_binary: p.cli_binary }))}>{p.label}</Button>
            ))}
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
            {aiCfg.provider_kind === "cli" ? (
              <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}><span>Binaire CLI</span><input value={aiCfg.cli_binary} onChange={(e) => setAiCfg((p) => ({ ...p, cli_binary: e.target.value }))} placeholder="claude" className="at-input w-full px-2 py-1 text-xs font-mono-code" /></label>
            ) : (
              <>
                <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}><span>URL de base</span><input value={aiCfg.base_url} onChange={(e) => setAiCfg((p) => ({ ...p, base_url: e.target.value }))} placeholder="https://openrouter.ai/api/v1" className="at-input w-full px-2 py-1 text-xs font-mono-code" /></label>
                <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}><span>Modèle</span><input value={aiCfg.model} onChange={(e) => setAiCfg((p) => ({ ...p, model: e.target.value }))} placeholder="claude-3-5-sonnet-latest" className="at-input w-full px-2 py-1 text-xs font-mono-code" /></label>
                <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}><span>Variable env clé API</span><input value={aiCfg.api_key_env} onChange={(e) => setAiCfg((p) => ({ ...p, api_key_env: e.target.value }))} placeholder="OPENROUTER_API_KEY" className="at-input w-full px-2 py-1 text-xs font-mono-code" /></label>
              </>
            )}
          </div>
          {aiError && <InfoNote tone="danger" role="alert" title="Erreur BYO-AI">{aiError}</InfoNote>}
          {aiTestResult && <InfoNote tone={aiTestResult.ok ? "success" : "warning"} title={`Test ${aiTestResult.provider} (${aiTestResult.latency_ms}ms)`}>{aiTestResult.message}</InfoNote>}
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" size="xs" disabled={aiSaving} onClick={() => void handleSaveAi()}>{aiSaving ? "Enregistrement..." : "Enregistrer config IA"}</Button>
            <Button variant="secondary" size="xs" disabled={aiTesting} onClick={() => void handleTestAi()}>{aiTesting ? "Test en cours..." : "Tester le fournisseur"}</Button>
          </div>
        </section>
      )}

      {errorMsg && <InfoNote tone="danger" role="alert" title="Enregistrement impossible">{errorMsg}</InfoNote>}

      <div role="group" aria-label="Portes de l'atelier direction artistique" className="grid grid-cols-1 gap-2 sm:grid-cols-3">
        {DOORS.map((door) => {
          const active = activeDoor === door.id;
          const Icon = door.id === "guided" ? Compass : door.id === "refs" ? Link2 : Sliders;
          return (
            <button key={door.id} type="button" aria-pressed={active} onClick={() => patchBrief((prev) => ({ ...prev, door: door.id }))} className="flex cursor-pointer items-start gap-2.5 rounded-[12px] border p-3 text-left transition-colors" style={{ backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)", borderColor: active ? "var(--brand-border)" : "var(--outline-low)" }}>
              <Icon className="mt-0.5 h-4 w-4 shrink-0" style={{ color: active ? "var(--brand-text)" : "var(--text-low)" }} aria-hidden="true" />
              <span className="min-w-0"><span className="block text-xs font-semibold" style={{ color: active ? "var(--brand-text)" : "var(--text-high)" }}>{door.label}</span><span className="block text-[11px]" style={{ color: "var(--text-med)" }}>{door.desc}</span></span>
            </button>
          );
        })}
      </div>

      {activeDoor === "guided" && (
        <div className="space-y-4">
          <section className="at-card space-y-3 rounded-[14px] p-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>Question unique : quelle émotion doit ressortir dans les 3 premières secondes ?</h3>
              <div className="flex items-center gap-2">
                <Chip tone="neutral" mono className="text-[10px]">{brief.rejected_directions.length} rejet(s) actif(s)</Chip>
                <Button variant="secondary" size="xs" disabled={rebounding} onClick={() => void triggerRebound(brief)}><RefreshCw className={`h-3 w-3 ${rebounding ? "animate-spin" : ""}`} aria-hidden="true" /><span>{rebounding ? "Calcul..." : "Rebond du DA"}</span></Button>
              </div>
            </div>
            <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
              {DIRECTION_PRESETS.map((preset) => {
                const selected = brief.selected_direction === preset.id;
                const rejected = brief.rejected_directions.includes(preset.id);
                return (
                  <div key={preset.id} className="flex flex-col justify-between gap-3 rounded-[12px] border p-3 transition-colors" style={{ backgroundColor: rejected ? "var(--danger-tint)" : selected ? "var(--brand-tint)" : "var(--surface-s1)", borderColor: rejected ? "var(--danger-border)" : selected ? "var(--brand-border)" : "var(--outline-low)", opacity: rejected ? 0.85 : 1 }}>
                    <div className="space-y-1">
                      <div className="flex items-center justify-between gap-2">
                        <span className={`text-xs font-semibold ${rejected ? "line-through" : ""}`} style={{ color: rejected ? "var(--danger-text)" : "var(--text-high)" }}>{preset.label}</span>
                        {selected && <Chip tone="brand">Retenue</Chip>}{rejected && <Chip tone="danger">Rejetée</Chip>}
                      </div>
                      <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{preset.tagline}</p>
                    </div>
                    <div className="flex items-center gap-2">
                      <Button variant={selected ? "primary" : "secondary"} size="xs" aria-pressed={selected} onClick={() => selectDirection(preset.id)}>{selected ? "Direction active" : "Choisir"}</Button>
                      <Button variant={rejected ? "danger" : "ghost"} size="xs" aria-pressed={rejected} aria-label={`Je déteste ${preset.label}`} onClick={() => toggleReject(preset.id)}><Ban className="h-3 w-3" aria-hidden="true" /><span>{rejected ? "Rejeté" : "Je déteste"}</span></Button>
                    </div>
                  </div>
                );
              })}
            </div>
          </section>

          {rebound && (
            <section className="at-card space-y-3 rounded-[14px] p-4" data-testid="da-rebound-panel">
              <div className="flex flex-wrap items-center gap-2">
                <Sparkles className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>Rebond du DA</h3>
                <Chip tone={rebound.source === "ai" ? "brand" : "info"}>{rebound.source === "ai" ? "IA" : "Maïeutique locale"}</Chip>
              </div>
              <p className="text-xs" style={{ color: "var(--text-med)" }}>{rebound.rebound_note}</p>
              {rebound.directions.length > 0 && (
                <div className="grid grid-cols-1 gap-2.5 md:grid-cols-2">
                  {rebound.directions.map((dir) => (
                    <div key={dir.id} className="flex flex-col justify-between gap-2.5 rounded-[12px] border p-3" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                      <div className="space-y-1.5">
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>{dir.name}</span>
                          <div className="flex items-center gap-1" aria-hidden="true">{[dir.palette.bg, dir.palette.card, dir.palette.ink, dir.palette.accent].map((hex, i) => <span key={i} className="h-3.5 w-3.5 rounded-[4px] border" style={{ backgroundColor: hex, borderColor: "var(--outline-med)" }} />)}</div>
                        </div>
                        <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{dir.tagline}</p>
                        <p className="text-[10px]" style={{ color: "var(--text-low)" }}><strong>Corrige :</strong> {dir.fixes_rejected}</p>
                        <div className="flex flex-wrap gap-1"><Chip tone="neutral" mono className="text-[9px]">{dir.layout}</Chip><Chip tone="neutral" mono className="text-[9px]">{dir.font_pairing}</Chip><Chip tone="neutral" mono className="text-[9px]">{dir.motion_ms}ms</Chip></div>
                      </div>
                      <Button variant="primary" size="xs" disabled={saving} aria-label={`Appliquer ${dir.name}`} onClick={() => void applyReboundDirection(dir)}>Appliquer</Button>
                    </div>
                  ))}
                </div>
              )}
            </section>
          )}

          <section className="at-card space-y-3 rounded-[14px] p-4">
            <h3 className="text-[11px] font-semibold uppercase tracking-[0.06em]" style={{ color: "var(--text-low)" }}>3 curseurs humains</h3>
            <SliderAxis id="axis-calm" left="Calme" right="Spectaculaire" value={brief.calm_to_spectacular} onChange={(v) => patchBrief((p) => ({ ...p, calm_to_spectacular: v }))} />
            <SliderAxis id="axis-warm" left="Chaleureux" right="Chirurgical" value={brief.warm_to_surgical} onChange={(v) => patchBrief((p) => ({ ...p, warm_to_surgical: v }))} />
            <SliderAxis id="axis-editorial" left="Éditorial" right="Applicatif" value={brief.editorial_to_app} onChange={(v) => patchBrief((p) => ({ ...p, editorial_to_app: v }))} />
          </section>
        </div>
      )}

      {activeDoor === "refs" && (
        <section className="at-card space-y-4 rounded-[14px] p-4">
          <form onSubmit={handleAddRef} className="flex flex-wrap gap-2">
            <input type="text" value={refInput} onChange={(e) => setRefInput(e.target.value)} placeholder="URL ou note de référence (ex: https://linear.app)" aria-label="Ajouter une référence" className="at-input min-w-56 flex-1 px-3 py-1.5 text-xs" />
            <Button type="submit" variant="primary" size="xs"><Plus className="h-3.5 w-3.5" aria-hidden="true" /><span>Ajouter</span></Button>
          </form>
          <ul className="space-y-1.5">
            {brief.reference_urls.map((ref) => (
              <li key={ref} className="flex items-center justify-between gap-2 rounded-[9px] border px-3 py-1.5 text-xs" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                <span className="truncate font-mono-code text-[11px]" style={{ color: "var(--text-high)" }}>{ref}</span>
                <button type="button" aria-label={`Retirer ${ref}`} onClick={() => patchBrief((prev) => ({ ...prev, reference_urls: prev.reference_urls.filter((x) => x !== ref) }))} className="cursor-pointer rounded p-0.5"><X className="h-3.5 w-3.5" aria-hidden="true" /></button>
              </li>
            ))}
          </ul>
          {extractedPatterns.length > 0 && <div className="flex flex-wrap gap-1.5 border-t pt-3" style={{ borderColor: "var(--outline-low)" }}>{extractedPatterns.map((pattern) => <Chip key={pattern} tone="info">{pattern}</Chip>)}</div>}
        </section>
      )}

      {activeDoor === "free" && (
        <section className="at-card space-y-3 rounded-[14px] p-4">
          <p className="text-xs" style={{ color: "var(--text-med)" }}>Mode expert : accédez directement aux tokens, au remix sandboxé ou au radar de librairies.</p>
          <div className="flex flex-wrap gap-2">
            <Button variant="secondary" size="xs" onClick={() => onJumpToTab?.("tokens")}><span>Ouvrir Tokens &amp; WCAG</span><ArrowRight className="h-3 w-3" aria-hidden="true" /></Button>
            <Button variant="secondary" size="xs" onClick={() => onJumpToTab?.("remix")}><span>Ouvrir Variantes Live</span><ArrowRight className="h-3 w-3" aria-hidden="true" /></Button>
            <Button variant="primary" size="xs" onClick={() => onJumpToTab?.("radar")}><span>Ouvrir Radar Librairies</span><ArrowRight className="h-3 w-3" aria-hidden="true" /></Button>
          </div>
        </section>
      )}
    </div>
  );
}

function SliderAxis({ id, left, right, value, onChange }: { id: string; left: string; right: string; value: number; onChange: (v: number) => void }) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-xs"><label htmlFor={id} className="font-medium" style={{ color: "var(--text-high)" }}>{left} ↔ {right}</label><span className="font-mono-code tabular-nums text-[11px]" style={{ color: "var(--text-med)" }}>{value}</span></div>
      <div className="flex items-center gap-2.5"><span className="w-24 text-[10px]" style={{ color: "var(--text-low)" }}>{left}</span><input id={id} type="range" min={0} max={100} value={value} onChange={(e) => onChange(Number(e.target.value))} className="h-1.5 flex-1 cursor-pointer accent-[var(--p-brand-500)]" /><span className="w-24 text-right text-[10px]" style={{ color: "var(--text-low)" }}>{right}</span></div>
    </div>
  );
}
