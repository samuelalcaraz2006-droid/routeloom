import { useEffect, useMemo, useState } from "react";
import { Check, Copy, Radar, Save } from "lucide-react";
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

  const [registries, setRegistries] = useState<ApprovedRegistryEntry[]>([...DEFAULT_REGISTRIES]);
  const [offlineMode, setOfflineMode] = useState(false);
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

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
        setRegistries(entries);
        setOfflineMode(offline);
      }
    });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!design) {
      return;
    }
    setExpressiveness((design.expressiveness_by_zone as Record<string, ExpressivenessLevel>) ?? {});
    setGlossary(design.canonical_glossary ?? []);
    setAntiPatterns(design.anti_patterns ?? []);
    setMotionProfile(design.motion_profile ?? DEFAULT_MOTION_PROFILE);
  }, [design]);

  const approvedNames = useMemo(
    () => new Set((design?.approved_registries ?? []).map((r) => r.name)),
    [design?.approved_registries],
  );
  const categories = useMemo(
    () => ["all", ...Array.from(new Set(registries.map((r) => r.category)))],
    [registries],
  );
  const visibleRegistries = useMemo(
    () => (categoryFilter === "all" ? registries : registries.filter((r) => r.category === categoryFilter)),
    [registries, categoryFilter],
  );
  const detectedZones = useMemo(() => {
    const zones = new Set<string>();
    for (const s of surfaces) {
      const z = s.zone?.trim();
      if (z) {
        zones.add(z);
      }
    }
    for (const z of Object.keys(expressiveness)) {
      if (z.trim()) {
        zones.add(z.trim());
      }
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

  function toggleRegistry(entry: ApprovedRegistryEntry) {
    const base = ensureDesignContract(design);
    const exists = base.approved_registries.some((r) => r.name === entry.name);
    const nextApproved = exists
      ? base.approved_registries.filter((r) => r.name !== entry.name)
      : [...base.approved_registries, entry];
    void persistContract(nextApproved);
  }

  async function copyInstallCmd(entry: ApprovedRegistryEntry) {
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(entry.install_cmd);
    }
    setCopiedCmd(entry.name);
    setToast(`Commande copiée : ${entry.install_cmd}`);
    window.setTimeout(() => setCopiedCmd(null), 1500);
  }

  return (
    <div className="space-y-5" data-testid="registry-radar-panel">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-2">
          <Radar className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
          <h2 className="font-display text-base font-semibold" style={{ color: "var(--text-high)" }}>
            Radar Librairies, Expressivité &amp; Motion
          </h2>
          <Chip tone="brand" mono className="text-[10px]">
            {approvedNames.size} approuvée(s)
          </Chip>
          {offlineMode && <Chip tone="neutral" className="text-[10px]">catalogue local</Chip>}
        </div>
        <Button variant="primary" size="xs" disabled={saving} onClick={() => void persistContract()}>
          <Save className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{saving ? "Enregistrement..." : "Enregistrer règles & motion"}</span>
        </Button>
      </div>

      {errorMsg && (
        <InfoNote tone="danger" role="alert" title="Action impossible">
          {errorMsg}
        </InfoNote>
      )}

      <section className="space-y-3">
        <div className="flex flex-wrap gap-1.5" role="group" aria-label="Filtrer les registres">
          {categories.map((cat) => {
            const active = categoryFilter === cat;
            return (
              <button
                key={cat}
                type="button"
                aria-pressed={active}
                onClick={() => setCategoryFilter(cat)}
                className="cursor-pointer rounded-[8px] border px-2.5 py-1 text-[11px] font-medium"
                style={{
                  backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)",
                  borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                  color: active ? "var(--brand-text)" : "var(--text-med)",
                }}
              >
                {cat === "all" ? "Toutes" : cat}
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {visibleRegistries.map((entry) => {
            const approved = approvedNames.has(entry.name);
            return (
              <article
                key={entry.name}
                className="at-card flex flex-col justify-between gap-2.5 rounded-[14px] p-3.5"
                style={{ borderColor: approved ? "var(--brand-border)" : "var(--outline-low)" }}
              >
                <div className="space-y-1.5">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="flex items-center gap-2">
                        <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                          {entry.name}
                        </h3>
                        <Chip tone="neutral" className="px-1.5 py-0 text-[9px]">{entry.category}</Chip>
                      </div>
                      <p className="mt-0.5 text-[10px]" style={{ color: "var(--text-low)" }}>
                        {entry.js_weight_note}
                      </p>
                    </div>
                    <Button
                      variant={approved ? "danger" : "primary"}
                      size="xs"
                      disabled={saving}
                      aria-label={approved ? `Retirer ${entry.name}` : `Approuver ${entry.name}`}
                      onClick={() => toggleRegistry(entry)}
                    >
                      <span>{approved ? "Retirer" : "Approuver"}</span>
                    </Button>
                  </div>
                  <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                    <strong>Quand :</strong> {entry.when_to_use}
                  </p>
                  <p className="text-[11px]" style={{ color: "var(--warning-text)" }}>
                    <strong>À éviter :</strong> {entry.when_to_avoid}
                  </p>
                </div>
                <div
                  className="flex items-center justify-between gap-2 rounded-[8px] border px-2.5 py-1.5"
                  style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
                >
                  <code className="font-mono-code truncate text-[10px]" style={{ color: "var(--text-med)" }}>
                    {entry.install_cmd}
                  </code>
                  <button
                    type="button"
                    aria-label={`Copier commande ${entry.name}`}
                    onClick={() => void copyInstallCmd(entry)}
                    className="cursor-pointer p-0.5"
                    style={{ color: "var(--text-low)" }}
                  >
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
