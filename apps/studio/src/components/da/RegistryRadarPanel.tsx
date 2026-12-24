import { useEffect, useMemo, useState, type FormEvent } from "react";
import { Check, Copy, ExternalLink, Radar, Save, Search } from "lucide-react";
import { api, type EnrichedRegistryEntry, type LiveRegistriesResponse } from "../../api/client";
import type { ApprovedRegistryEntry, ExpressivenessLevel, MotionProfile } from "../../generated";
import { useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote } from "../ui";
import {
  DEFAULT_MOTION_PROFILE,
  DEFAULT_REGISTRIES,
  ensureDesignContract,
  fetchRegistriesWithFallback,
} from "./daDefaults";
import { ExpressivenessAndMotion } from "./ExpressivenessAndMotion";

export function RegistryRadarPanel() {
  const design = useStudioStore((s) => s.design);
  const surfaces = useStudioStore((s) => s.surfaces);
  const saveDesignContract = useStudioStore((s) => s.saveDesignContract);
  const setToast = useStudioStore((s) => s.setToast);

  const [registries, setRegistries] = useState<EnrichedRegistryEntry[]>([...DEFAULT_REGISTRIES]);
  const [offlineMode, setOfflineMode] = useState(false);
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [onlyInstalled, setOnlyInstalled] = useState(false);
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const [liveQuery, setLiveQuery] = useState("");
  const [liveLoading, setLiveLoading] = useState(false);
  const [liveResult, setLiveResult] = useState<LiveRegistriesResponse | null>(null);

  const [expressiveness, setExpressiveness] = useState<Record<string, ExpressivenessLevel>>(
    () => (design?.expressiveness_by_zone as Record<string, ExpressivenessLevel>) ?? {},
  );
  const [glossary, setGlossary] = useState<string[]>(() => design?.canonical_glossary ?? []);
  const [antiPatterns, setAntiPatterns] = useState<string[]>(() => design?.anti_patterns ?? []);
  const [motionProfile, setMotionProfile] = useState<MotionProfile>(
    () => design?.motion_profile ?? DEFAULT_MOTION_PROFILE,
  );

  useEffect(() => {
    let active = true;
    void fetchRegistriesWithFallback().then(({ entries, offline }) => {
      if (active) {
        setRegistries(entries as EnrichedRegistryEntry[]);
        setOfflineMode(offline);
      }
    });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    if (!design) return;
    setExpressiveness((design.expressiveness_by_zone as Record<string, ExpressivenessLevel>) ?? {});
    setGlossary(design.canonical_glossary ?? []);
    setAntiPatterns(design.anti_patterns ?? []);
    setMotionProfile(design.motion_profile ?? DEFAULT_MOTION_PROFILE);
  }, [design]);

  const approvedNames = useMemo(
    () => new Set((design?.approved_registries ?? []).map((r) => r.name)),
    [design?.approved_registries],
  );
  const installedCount = useMemo(
    () => registries.filter((r) => r.installed).length,
    [registries],
  );
  const categories = useMemo(
    () => ["all", ...Array.from(new Set(registries.map((r) => r.category)))],
    [registries],
  );
  const visibleRegistries = useMemo(
    () =>
      registries.filter((r) => {
        if (onlyInstalled && !r.installed) return false;
        if (categoryFilter !== "all" && r.category !== categoryFilter) return false;
        return true;
      }),
    [registries, categoryFilter, onlyInstalled],
  );
  const detectedZones = useMemo(() => {
    const zones = new Set<string>();
    for (const s of surfaces) {
      if (s.zone?.trim()) zones.add(s.zone.trim());
    }
    for (const z of Object.keys(expressiveness)) {
      if (z.trim()) zones.add(z.trim());
    }
    return Array.from(zones).sort();
  }, [surfaces, expressiveness]);

  async function persistContract(nextApproved?: ApprovedRegistryEntry[]) {
    setSaving(true);
    setErrorMsg(null);
    try {
      const base = ensureDesignContract(design);
      await saveDesignContract({
        ...base,
        approved_registries: nextApproved ?? base.approved_registries,
        expressiveness_by_zone: expressiveness,
        canonical_glossary: glossary,
        anti_patterns: antiPatterns,
        motion_profile: motionProfile,
        updated_at: new Date().toISOString(),
      });
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Échec de l'enregistrement.");
    } finally {
      setSaving(false);
    }
  }

  function toggleRegistry(entry: EnrichedRegistryEntry) {
    const base = ensureDesignContract(design);
    const exists = base.approved_registries.some((r) => r.name === entry.name);
    const clean: ApprovedRegistryEntry = {
      name: entry.name,
      url: entry.url,
      category: entry.category,
      install_cmd: entry.install_cmd,
      js_weight_note: entry.js_weight_note,
      when_to_use: entry.when_to_use,
      when_to_avoid: entry.when_to_avoid,
    };
    const nextApproved = exists
      ? base.approved_registries.filter((r) => r.name !== entry.name)
      : [...base.approved_registries, clean];
    void persistContract(nextApproved);
  }

  async function copyCmd(key: string, cmd: string) {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(cmd);
    }
    setCopiedCmd(key);
    setToast(`Commande copiée : ${cmd}`);
    window.setTimeout(() => setCopiedCmd(null), 1500);
  }

  async function handleLiveSearch(e: FormEvent) {
    e.preventDefault();
    const q = liveQuery.trim();
    if (!q) return;
    setLiveLoading(true);
    setErrorMsg(null);
    try {
      const res = await api.fetchLiveRegistries(q);
      setLiveResult(res);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Recherche live indisponible.");
    } finally {
      setLiveLoading(false);
    }
  }

  return (
    <div className="space-y-5" data-testid="registry-radar-panel">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <Radar className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>
            Radar Librairies, Expressivité &amp; Motion
          </h2>
          <Chip tone="brand" mono className="text-[10px]">{approvedNames.size} approuvée(s)</Chip>
          {installedCount > 0 && <Chip tone="success" mono className="text-[10px]">{installedCount} installée(s)</Chip>}
          {offlineMode && <Chip tone="neutral" className="text-[10px]">catalogue local</Chip>}
        </div>
        <Button variant="primary" size="xs" disabled={saving} onClick={() => void persistContract()}>
          <Save className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{saving ? "Enregistrement..." : "Enregistrer règles & motion"}</span>
        </Button>
      </div>

      {errorMsg && <InfoNote tone="danger" role="alert" title="Action impossible">{errorMsg}</InfoNote>}

      <section className="at-card space-y-3 rounded-[14px] p-3.5" data-testid="live-registry-search">
        <form onSubmit={(e) => void handleLiveSearch(e)} className="flex flex-wrap items-center gap-2">
          <div className="relative min-w-56 flex-1">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2" style={{ color: "var(--text-low)" }} aria-hidden="true" />
            <input
              type="search"
              value={liveQuery}
              onChange={(e) => setLiveQuery(e.target.value)}
              placeholder="Rechercher un composant dans le registre live (ex: dialog, chart, table)…"
              aria-label="Rechercher dans le registre live"
              className="at-input w-full py-1.5 pl-8 pr-2.5 text-xs"
            />
          </div>
          <Button type="submit" variant="primary" size="xs" disabled={liveLoading}>
            <span>{liveLoading ? "Recherche..." : "Chercher en live"}</span>
          </Button>
        </form>
        {liveResult && (
          <div className="space-y-2">
            <div className="flex items-center gap-2">
              <span className="text-[11px]" style={{ color: "var(--text-med)" }}>
                {liveResult.items.length} résultat(s)
              </span>
              <Chip tone={liveResult.source === "live" ? "success" : liveResult.source === "cache" ? "info" : "neutral"} mono className="text-[10px]">
                source: {liveResult.source}
              </Chip>
            </div>
            {liveResult.items.length > 0 && (
              <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
                {liveResult.items.slice(0, 12).map((item) => {
                  const cmd = item.install_cmd?.trim() || `npx shadcn@latest add ${item.name}`;
                  return (
                    <div key={`${item.name}-${cmd}`} className="flex flex-col justify-between gap-2 rounded-[10px] border p-2.5" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                      <div>
                        <div className="flex items-center justify-between gap-2">
                          <span className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>{item.name}</span>
                          {item.type && <Chip tone="neutral" className="text-[9px]">{item.type}</Chip>}
                        </div>
                        {item.description && <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-med)" }}>{item.description}</p>}
                      </div>
                      <div className="flex items-center justify-between gap-2 rounded-[7px] border px-2 py-1" style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-low)" }}>
                        <code className="font-mono-code truncate text-[10px]" style={{ color: "var(--text-med)" }}>{cmd}</code>
                        <div className="flex items-center gap-1">
                          {item.url && (
                            <a href={item.url} target="_blank" rel="noreferrer" aria-label={`Ouvrir ${item.name}`} className="p-0.5" style={{ color: "var(--text-low)" }}>
                              <ExternalLink className="h-3 w-3" />
                            </a>
                          )}
                          <button type="button" aria-label={`Copier live ${item.name}`} onClick={() => void copyCmd(`live:${item.name}`, cmd)} className="cursor-pointer p-0.5" style={{ color: "var(--text-low)" }}>
                            {copiedCmd === `live:${item.name}` ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                          </button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </section>

      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap gap-1.5" role="group" aria-label="Filtrer les registres">
            {categories.map((cat) => {
              const active = categoryFilter === cat;
              return (
                <button key={cat} type="button" aria-pressed={active} onClick={() => setCategoryFilter(cat)} className="cursor-pointer rounded-[8px] border px-2.5 py-1 text-[11px] font-medium" style={{ backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)", borderColor: active ? "var(--brand-border)" : "var(--outline-low)", color: active ? "var(--brand-text)" : "var(--text-med)" }}>
                  {cat === "all" ? "Toutes" : cat}
                </button>
              );
            })}
          </div>
          <Button variant={onlyInstalled ? "primary" : "secondary"} size="xs" aria-pressed={onlyInstalled} onClick={() => setOnlyInstalled((v) => !v)}>
            <span>Installés dans le projet ({installedCount})</span>
          </Button>
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {visibleRegistries.map((entry) => {
            const approved = approvedNames.has(entry.name);
            return (
              <article key={entry.name} className="at-card flex flex-col justify-between gap-2.5 rounded-[14px] p-3.5" style={{ borderColor: approved ? "var(--brand-border)" : "var(--outline-low)" }}>
                <div className="space-y-1.5">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex flex-wrap items-center gap-1.5">
                        <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>{entry.name}</h3>
                        <Chip tone="neutral" className="px-1.5 py-0 text-[9px]">{entry.category}</Chip>
                        {entry.installed && (
                          <Chip tone="success" mono className="px-1.5 py-0 text-[9px]">
                            {entry.installed_version ? `Déjà installé (v${entry.installed_version.replace(/^v/, "")})` : "Déjà installé"}
                          </Chip>
                        )}
                      </div>
                      <p className="mt-0.5 text-[10px]" style={{ color: "var(--text-low)" }}>{entry.js_weight_note}</p>
                    </div>
                    <Button variant={approved ? "danger" : "primary"} size="xs" disabled={saving} aria-label={approved ? `Retirer ${entry.name}` : `Approuver ${entry.name}`} onClick={() => toggleRegistry(entry)}>
                      <span>{approved ? "Retirer" : "Approuver"}</span>
                    </Button>
                  </div>
                  <p className="text-[11px]" style={{ color: "var(--text-med)" }}><strong>Quand :</strong> {entry.when_to_use}</p>
                  <p className="text-[11px]" style={{ color: "var(--warning-text)" }}><strong>À éviter :</strong> {entry.when_to_avoid}</p>
                </div>
                <div className="flex items-center justify-between gap-2 rounded-[8px] border px-2.5 py-1.5" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                  <code className="font-mono-code truncate text-[10px]" style={{ color: "var(--text-med)" }}>{entry.install_cmd}</code>
                  <button type="button" aria-label={`Copier commande ${entry.name}`} onClick={() => void copyCmd(entry.name, entry.install_cmd)} className="cursor-pointer p-0.5" style={{ color: "var(--text-low)" }}>
                    {copiedCmd === entry.name ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      </section>

      <ExpressivenessAndMotion
        detectedZones={detectedZones}
        expressiveness={expressiveness}
        onChangeExpressiveness={(zone, level) => setExpressiveness((prev) => ({ ...prev, [zone]: level }))}
        glossary={glossary}
        onChangeGlossary={setGlossary}
        antiPatterns={antiPatterns}
        onChangeAntiPatterns={setAntiPatterns}
        motionProfile={motionProfile}
        onChangeMotionProfile={setMotionProfile}
      />
    </div>
  );
}
