import { useEffect, useMemo, useState } from "react";
import {
  ArrowRight,
  Check,
  CheckCheck,
  ClipboardCopy,
  GitCompareArrows,
  LayoutGrid,
  Map as MapIcon,
  Package,
  Rocket,
  ScanSearch,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { api, type LoomPackMeta } from "../api/client";
import { useStudioStore } from "../store/useStudioStore";
import { SURFACE_STATES } from "./SurfaceNode";
import { Button, Chip, InfoNote, PedagogyTip, type Tone } from "./ui";

const UNCLASSIFIED_ZONE = "non-classé";

const FALLBACK_LOOM_PACKS: LoomPackMeta[] = [
  {
    id: "saas-b2b",
    name: "SaaS B2B Starter",
    description:
      "Multi-tenant workspaces, RBAC roles, billing lifecycle, and tenant-isolation baselines.",
  },
  {
    id: "ecommerce",
    name: "E-Commerce Storefront",
    description:
      "Catalog, cart, checkout, order fulfillment, and refund guardrails.",
  },
  {
    id: "design-agency",
    name: "Design & Creative Agency",
    description:
      "Client portals, project briefs, versioned deliverables, and sign-off tracking.",
  },
  {
    id: "rgpd",
    name: "RGPD / GDPR Compliance",
    description:
      "Data minimization, consent records, DSAR export/erasure workflows, and retention controls.",
  },
];

function riskTierTone(tier: string): Tone {
  switch (tier.toLowerCase()) {
    case "critical":
    case "high":
      return "danger";
    case "medium":
    case "moderate":
      return "warning";
    case "sandbox":
      return "info";
    default:
      return "success";
  }
}

function gaugeColor(score: number): string {
  if (score >= 70) return "var(--p-danger-500)";
  if (score >= 40) return "var(--p-warning-500)";
  return "var(--p-success-500)";
}

export function CockpitView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const scenarios = useStudioStore((s) => s.scenarios);
  const objects = useStudioStore((s) => s.objects);
  const proposals = useStudioStore((s) => s.proposals);
  const parityReports = useStudioStore((s) => s.parityReports);
  const featureReadiness = useStudioStore((s) => s.featureReadiness);
  const waveDigests = useStudioStore((s) => s.waveDigests);
  const promoteZone = useStudioStore((s) => s.promoteZone);
  const copyFeatureContract = useStudioStore((s) => s.copyFeatureContract);
  const design = useStudioStore((s) => s.design);

  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const openCanvasZone = useStudioStore((s) => s.openCanvasZone);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const openWireframeForSurface = useStudioStore((s) => s.openWireframeForSurface);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const setScanModalOpen = useStudioStore((s) => s.setScanModalOpen);
  const acceptAllPersonaDrafts = useStudioStore((s) => s.acceptAllPersonaDrafts);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const refreshGraph = useStudioStore((s) => s.refreshGraph);
  const setToast = useStudioStore((s) => s.setToast);

  const [loomPacks, setLoomPacks] = useState<LoomPackMeta[]>(FALLBACK_LOOM_PACKS);
  const [applyingPackId, setApplyingPackId] = useState<string | null>(null);
  const [appliedPackIds, setAppliedPackIds] = useState<Record<string, boolean>>({});

  useEffect(() => {
    let active = true;
    void api
      .fetchLoomPacks()
      .then((items) => {
        if (active && Array.isArray(items) && items.length > 0) {
          setLoomPacks(items);
        }
      })
      .catch(() => {
        // Keep curated fallback list when daemon is unavailable in unit tests.
      });
    return () => {
      active = false;
    };
  }, []);

  async function handleApplyPack(pack: LoomPackMeta) {
    setApplyingPackId(pack.id);
    try {
      const result = await api.applyLoomPack(pack.id);
      await refreshGraph();
      setAppliedPackIds((prev) => ({ ...prev, [pack.id]: true }));
      const totalCreated =
        result.decisions_created +
        result.rules_created +
        result.personas_created +
        result.objects_created +
        result.surfaces_created;
      setToast(
        `Pack « ${pack.name} » appliqué (+${totalCreated} élément(s), ${result.skipped_existing} existant(s) conservé(s)).`,
      );
    } catch (err) {
      setToast(
        err instanceof Error ? err.message : `Impossible d'appliquer le pack « ${pack.id} ».`,
      );
    } finally {
      setApplyingPackId((curr) => (curr === pack.id ? null : curr));
    }
  }

  const pendingPersonaDrafts = useMemo(
    () => proposals.filter((p) => p.state === "pending" && p.kind === "persona_draft"),
    [proposals],
  );
  const pendingOtherProposals = useMemo(
    () => proposals.filter((p) => p.state === "pending" && p.kind !== "persona_draft"),
    [proposals],
  );

  const metrics = useMemo(() => {
    const withIntent = surfaces.filter(
      (s) => s.summary.trim().length > 0 && !s.summary.startsWith("Discovered route"),
    ).length;
    const totalStateCells = surfaces.length * SURFACE_STATES.length;
    let satisfied = 0;
    let missing = 0;
    for (const s of surfaces) {
      for (const k of SURFACE_STATES) {
        if (s.states[k] === "covered" || s.states[k] === "na") {
          satisfied += 1;
        } else if (s.states[k] === "missing") {
          missing += 1;
        }
      }
    }
    const stateRate = totalStateCells === 0 ? 100 : Math.round((satisfied / totalStateCells) * 100);
    const rlsEnabled = objects.filter((o) => o.rls_enabled === true).length;
    const avgParity =
      parityReports.length === 0
        ? null
        : Math.round(
            parityReports.reduce((acc, r) => acc + r.parity_score, 0) / parityReports.length,
          );
    return { withIntent, stateRate, missing, rlsEnabled, avgParity };
  }, [surfaces, objects, parityReports]);

  const readinessByZone = useMemo(
    () => new Map(featureReadiness.map((r) => [r.zone, r])),
    [featureReadiness],
  );

  const zones = useMemo(() => {
    const map = new Map<
      string,
      { count: number; missing: number; withIntent: number; sandboxCount: number }
    >();
    for (const s of surfaces) {
      const z = s.zone?.trim() || UNCLASSIFIED_ZONE;
      const entry = map.get(z) ?? { count: 0, missing: 0, withIntent: 0, sandboxCount: 0 };
      entry.count += 1;
      if (s.status === "sandbox") {
        entry.sandboxCount += 1;
      }
      for (const k of SURFACE_STATES) {
        if (s.states[k] === "missing") {
          entry.missing += 1;
        }
      }
      if (s.summary.trim().length > 0 && !s.summary.startsWith("Discovered route")) {
        entry.withIntent += 1;
      }
      map.set(z, entry);
    }
    return Array.from(map.entries()).sort(([a], [b]) => a.localeCompare(b, "fr"));
  }, [surfaces]);

  const surfacesWithoutIntent = useMemo(
    () =>
      surfaces
        .filter((s) => s.summary.trim().length === 0 || s.summary.startsWith("Discovered route"))
        .slice(0, 5),
    [surfaces],
  );

  const topParitySuggestions = useMemo(
    () => parityReports.filter((r) => r.is_suggested).slice(0, 3),
    [parityReports],
  );

  return (
    <div className="mx-auto max-w-6xl space-y-6 p-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
            Cockpit produit
          </h1>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Vue d&apos;ensemble de votre espace produit et prochaines actions à fort impact.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button variant="secondary" size="xs" onClick={() => setScanModalOpen(true)}>
            <ScanSearch className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Scanner le code</span>
          </Button>
          <Button variant="primary" size="xs" onClick={() => openCanvasZone("all")}>
            <MapIcon className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Ouvrir le Canvas</span>
          </Button>
        </div>
      </div>

      {/* KPI Cards */}
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div className="at-card rounded-[14px] p-4">
          <p className="text-[11px] font-medium" style={{ color: "var(--text-low)" }}>
            Surfaces &amp; intentions
          </p>
          <p className="tabular-nums font-display mt-1 text-2xl font-semibold">
            {surfaces.length}
          </p>
          <p className="mt-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            {metrics.withIntent}/{surfaces.length} avec intention rédigée
          </p>
        </div>

        <div className="at-card rounded-[14px] p-4">
          <p className="text-[11px] font-medium" style={{ color: "var(--text-low)" }}>
            Couverture des 5 états
          </p>
          <p className="tabular-nums font-display mt-1 text-2xl font-semibold">
            {metrics.stateRate}%
          </p>
          <p className="mt-1 text-[11px]" style={{ color: metrics.missing > 0 ? "var(--warning-text)" : "var(--text-med)" }}>
            {metrics.missing} état(s) manquant(s)
          </p>
        </div>

        <div className="at-card rounded-[14px] p-4">
          <p className="text-[11px] font-medium" style={{ color: "var(--text-low)" }}>
            Objets &amp; RLS
          </p>
          <p className="tabular-nums font-display mt-1 text-2xl font-semibold">
            {objects.length > 0 ? `${metrics.rlsEnabled}/${objects.length}` : "0"}
          </p>
          <p className="mt-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            {design ? `${design.tokens.length} tokens design extraits` : "Design non scanné"}
          </p>
        </div>

        <div className="at-card rounded-[14px] p-4">
          <p className="text-[11px] font-medium" style={{ color: "var(--text-low)" }}>
            Refonte V1 ↔ V2
          </p>
          <p className="tabular-nums font-display mt-1 text-2xl font-semibold">
            {metrics.avgParity !== null ? `${metrics.avgParity}%` : "—"}
          </p>
          <p className="mt-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            {parityReports.length} paire(s) détectée(s)
          </p>
        </div>
      </div>

      {/* Priority Actions */}
      <section className="space-y-3">
        <h2
          className="text-[11px] font-semibold uppercase tracking-[0.06em]"
          style={{ color: "var(--text-low)" }}
        >
          Prochaines actions prioritaires
        </h2>

        <div className="space-y-2.5">
          {pendingPersonaDrafts.length > 0 && (
            <InfoNote
              tone="brand"
              icon={<ShieldCheck className="h-4 w-4" />}
              title={`${pendingPersonaDrafts.length} rôle(s) détecté(s) en attente de validation`}
              action={
                <div className="flex items-center gap-1.5">
                  <Button variant="secondary" size="xs" onClick={() => setProposalsOpen(true)}>
                    Examiner
                  </Button>
                  <Button variant="primary" size="xs" onClick={() => void acceptAllPersonaDrafts()}>
                    <CheckCheck className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Accepter tous</span>
                  </Button>
                </div>
              }
            >
              <p className="text-xs" style={{ color: "var(--text-med)" }}>
                Validez ces rôles pour hydrater automatiquement la matrice RLS sur vos {objects.length} objets métier.
              </p>
            </InfoNote>
          )}

          {pendingOtherProposals.length > 0 && (
            <InfoNote
              tone="warning"
              icon={<Sparkles className="h-4 w-4" />}
              title={`${pendingOtherProposals.length} proposition(s) IA en quarantaine`}
              action={
                <Button variant="secondary" size="xs" onClick={() => setProposalsOpen(true)}>
                  Ouvrir la boîte
                </Button>
              }
            />
          )}

          {topParitySuggestions.length > 0 && (
            <div className="at-card space-y-2.5 rounded-[14px] p-4">
              <div className="flex items-center gap-2">
                <GitCompareArrows className="h-4 w-4" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
                <h3 className="text-xs font-semibold">Suggestions de refonte V1 ↔ V2</h3>
              </div>
              <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {topParitySuggestions.map((rep) => {
                  const source = surfaces.find((s) => s.id === rep.replacement_id);
                  return (
                    <li
                      key={`${rep.replacement_id}-${rep.target_id}`}
                      className="flex flex-wrap items-center justify-between gap-2 py-2 text-xs"
                      style={{ borderColor: "var(--outline-low)" }}
                    >
                      <div className="min-w-0">
                        <span className="font-medium">{rep.replacement_title}</span>
                        <span className="mx-1.5" style={{ color: "var(--text-low)" }}>→</span>
                        <code className="font-mono-code text-[11px]" style={{ color: "var(--text-med)" }}>
                          {rep.target_route ?? rep.target_title}
                        </code>
                      </div>
                      <div className="flex items-center gap-2">
                        <Chip
                          tone={rep.parity_score >= 80 ? "success" : rep.parity_score >= 50 ? "warning" : "danger"}
                          mono
                          className="tabular-nums px-1.5 py-0 text-[10px]"
                        >
                          {rep.parity_score}%
                        </Chip>
                        {source && (
                          <Button
                            variant="secondary"
                            size="xs"
                            onClick={() =>
                              void updateSurface({ ...source, replaces_surface_id: rep.target_id })
                            }
                          >
                            Lier
                          </Button>
                        )}
                      </div>
                    </li>
                  );
                })}
              </ul>
            </div>
          )}

          {surfacesWithoutIntent.length > 0 && (
            <div className="at-card space-y-2.5 rounded-[14px] p-4">
              <div className="flex items-center justify-between gap-2">
                <h3 className="text-xs font-semibold">
                  Surfaces à documenter (intention auto-détectée)
                </h3>
                <span className="text-[11px]" style={{ color: "var(--text-low)" }}>
                  {surfaces.length - metrics.withIntent} restante(s)
                </span>
              </div>
              <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {surfacesWithoutIntent.map((s) => (
                  <li
                    key={s.id}
                    className="flex flex-wrap items-center justify-between gap-2 py-2 text-xs"
                    style={{ borderColor: "var(--outline-low)" }}
                  >
                    <div className="min-w-0">
                      <span className="font-medium">{s.title}</span>
                      {s.code_binding?.route_pattern && (
                        <code className="font-mono-code ml-2 text-[10px]" style={{ color: "var(--text-low)" }}>
                          {s.code_binding.route_pattern}
                        </code>
                      )}
                    </div>
                    <div className="flex items-center gap-1.5">
                      <Button
                        variant="ghost"
                        size="xs"
                        onClick={() => {
                          setActiveTab("canvas");
                          selectEntity(s.id, true);
                        }}
                      >
                        Éditer l&apos;intention
                      </Button>
                      <Button
                        variant="secondary"
                        size="xs"
                        onClick={() => openWireframeForSurface(s.id)}
                      >
                        <LayoutGrid className="h-3 w-3" aria-hidden="true" />
                        <span>Atelier</span>
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            </div>
          )}

          {(decisions.length === 0 || scenarios.length === 0) && (
            <div className="flex flex-wrap gap-2">
              {decisions.length === 0 && (
                <Button variant="secondary" size="xs" onClick={() => setActiveTab("decisions")}>
                  Poser une première Décision
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </Button>
              )}
              {scenarios.length === 0 && (
                <Button variant="secondary" size="xs" onClick={() => setActiveTab("scenarios")}>
                  Créer un premier Parcours utilisateur
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </Button>
              )}
            </div>
          )}
        </div>
      </section>

      {/* Zones Grid */}
      {zones.length > 0 && (
        <section className="space-y-3">
          <h2
            className="text-[11px] font-semibold uppercase tracking-[0.06em]"
            style={{ color: "var(--text-low)" }}
          >
            Explorer par zone ({zones.length})
          </h2>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
            {zones.map(([zone, stat]) => {
              const readiness = readinessByZone.get(zone);
              const readinessTone =
                readiness && readiness.readiness_score >= 80
                  ? "success"
                  : readiness && readiness.readiness_score >= 45
                    ? "warning"
                    : "danger";
              const isSandboxZone = Boolean(
                readiness?.is_sandbox ||
                  (readiness?.sandbox_count ?? 0) > 0 ||
                  stat.sandboxCount > 0,
              );
              const uncertainty = readiness?.product_uncertainty ?? 0;
              const blastRadius = readiness?.blast_radius_score ?? 0;
              return (
                <div
                  key={zone}
                  role="button"
                  tabIndex={0}
                  aria-label={`Ouvrir la zone ${zone}`}
                  onClick={() => openCanvasZone(zone)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      openCanvasZone(zone);
                    }
                  }}
                  className="at-card flex cursor-pointer flex-col gap-2.5 rounded-[12px] p-3.5 text-left transition-colors hover:border-[var(--brand-border)]"
                >
                  <div className="flex items-center justify-between gap-2">
                    <code
                      className="font-mono-code truncate text-xs font-semibold"
                      style={{ color: "var(--text-high)" }}
                    >
                      {zone}
                    </code>
                    <div className="flex shrink-0 items-center gap-1">
                      {readiness?.risk_tier && (
                        <Chip
                          tone={riskTierTone(readiness.risk_tier)}
                          className="px-1.5 py-0 text-[10px]"
                        >
                          {readiness.risk_tier}
                        </Chip>
                      )}
                      <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                        {stat.count}
                      </Chip>
                    </div>
                  </div>

                  {isSandboxZone && (
                    <Chip tone="info" dot className="self-start px-1.5 py-0 text-[10px]">
                      Sandbox · 0 blocage CI
                    </Chip>
                  )}

                  <div
                    className="flex items-center justify-between text-[11px]"
                    style={{ color: "var(--text-med)" }}
                  >
                    <span>
                      {stat.withIntent}/{stat.count} documentées
                    </span>
                    {stat.missing > 0 && (
                      <span style={{ color: "var(--warning-text)" }}>{stat.missing} trous</span>
                    )}
                  </div>

                  {readiness && (
                    <div
                      className="space-y-1.5 rounded-[8px] border p-2 text-[10px]"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                      }}
                      aria-label={`Double jauge ${zone}`}
                    >
                      <div className="space-y-0.5">
                        <div className="flex items-center justify-between">
                          <span style={{ color: "var(--text-med)" }}>Incertitude Produit</span>
                          <span className="font-mono-code tabular-nums font-semibold">
                            {uncertainty}%
                          </span>
                        </div>
                        <div
                          className="h-1 w-full overflow-hidden rounded-full"
                          style={{ backgroundColor: "var(--surface-s2)" }}
                        >
                          <div
                            className="h-full rounded-full"
                            style={{
                              width: `${Math.min(100, Math.max(0, uncertainty))}%`,
                              backgroundColor: gaugeColor(uncertainty),
                            }}
                          />
                        </div>
                      </div>
                      <div className="space-y-0.5">
                        <div className="flex items-center justify-between">
                          <span style={{ color: "var(--text-med)" }}>Blast Radius</span>
                          <span className="font-mono-code tabular-nums font-semibold">
                            {blastRadius}%
                          </span>
                        </div>
                        <div
                          className="h-1 w-full overflow-hidden rounded-full"
                          style={{ backgroundColor: "var(--surface-s2)" }}
                        >
                          <div
                            className="h-full rounded-full"
                            style={{
                              width: `${Math.min(100, Math.max(0, blastRadius))}%`,
                              backgroundColor: gaugeColor(blastRadius),
                            }}
                          />
                        </div>
                      </div>
                    </div>
                  )}

                  <div
                    className="mt-auto flex flex-wrap items-center justify-between gap-1.5 border-t pt-2"
                    style={{ borderColor: "var(--outline-low)" }}
                  >
                    {readiness ? (
                      <Chip
                        tone={readinessTone}
                        mono
                        className="tabular-nums px-1.5 py-0 text-[10px]"
                      >
                        Prêt à coder · {readiness.readiness_score}%
                      </Chip>
                    ) : (
                      <span />
                    )}
                    <div className="flex flex-wrap items-center gap-1.5">
                      {isSandboxZone && (
                        <Button
                          variant="primary"
                          size="xs"
                          onClick={(e) => {
                            e.stopPropagation();
                            void promoteZone(zone);
                          }}
                        >
                          <Rocket className="h-3 w-3" aria-hidden="true" />
                          <span>Promouvoir en active</span>
                        </Button>
                      )}
                      <Button
                        variant="secondary"
                        size="xs"
                        onClick={(e) => {
                          e.stopPropagation();
                          void copyFeatureContract(zone);
                        }}
                      >
                        <ClipboardCopy className="h-3 w-3" aria-hidden="true" />
                        <span>Contrat Feature</span>
                      </Button>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}

      {/* Loom Packs */}
      <section className="space-y-3" aria-label="Loom Packs (accélérateurs métier)">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Package className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2
              className="text-[11px] font-semibold uppercase tracking-[0.06em]"
              style={{ color: "var(--text-low)" }}
            >
              Loom Packs (accélérateurs métier)
            </h2>
          </div>
          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
            {loomPacks.length} packs
          </Chip>
        </div>

        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
          {loomPacks.map((pack) => {
            const isApplying = applyingPackId === pack.id;
            const isApplied = Boolean(appliedPackIds[pack.id]);
            return (
              <div
                key={pack.id}
                className="at-card flex flex-col justify-between gap-2.5 rounded-[12px] p-3.5 text-xs"
              >
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                      {pack.name}
                    </span>
                    <Chip tone="neutral" mono className="shrink-0 px-1.5 py-0 text-[10px]">
                      {pack.id}
                    </Chip>
                  </div>
                  <p className="text-[11px] leading-snug" style={{ color: "var(--text-med)" }}>
                    {pack.description}
                  </p>
                </div>
                <div
                  className="flex items-center justify-between gap-2 border-t pt-2"
                  style={{ borderColor: "var(--outline-low)" }}
                >
                  <span className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
                    {typeof pack.surface_count === "number" && typeof pack.rule_count === "number"
                      ? `${pack.surface_count} surf · ${pack.rule_count} règles`
                      : "Idempotent"}
                  </span>
                  <Button
                    variant={isApplied ? "secondary" : "primary"}
                    size="xs"
                    disabled={isApplying}
                    aria-label={`Appliquer ${pack.id}`}
                    onClick={() => void handleApplyPack(pack)}
                  >
                    {isApplied && <Check className="h-3 w-3" aria-hidden="true" />}
                    <span>{isApplying ? "Application..." : "Appliquer"}</span>
                  </Button>
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* Wave Digests */}
      <section className="space-y-3" aria-label="Digests de Vague">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2
            className="text-[11px] font-semibold uppercase tracking-[0.06em]"
            style={{ color: "var(--text-low)" }}
          >
            Digests de Vague (triés par risque)
          </h2>
          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
            {waveDigests.length}
          </Chip>
        </div>

        <PedagogyTip topic="sandbox" />

        {waveDigests.length === 0 ? (
          <div className="at-card rounded-[12px] p-4 text-xs" style={{ color: "var(--text-med)" }}>
            Aucun digest de vague disponible pour le moment.
          </div>
        ) : (
          <div className="space-y-2.5">
            {waveDigests.map((digest) => (
              <div
                key={digest.zone}
                className="at-card flex flex-wrap items-center justify-between gap-3 rounded-[12px] p-3.5 text-xs"
              >
                <div className="min-w-0 flex-1 space-y-1.5">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <code
                      className="font-mono-code font-semibold"
                      style={{ color: "var(--text-high)" }}
                    >
                      {digest.zone}
                    </code>
                    <Chip tone={riskTierTone(digest.risk_tier)} className="px-1.5 py-0 text-[10px]">
                      {digest.risk_tier}
                    </Chip>
                    {digest.sandbox_count > 0 && (
                      <Chip tone="info" dot className="px-1.5 py-0 text-[10px]">
                        Sandbox ({digest.sandbox_count}) · 0 blocage CI
                      </Chip>
                    )}
                    <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                      Prêt {digest.readiness_score}%
                    </Chip>
                  </div>
                  <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                    {digest.summary}
                  </p>
                  <div
                    className="flex flex-wrap items-center gap-3 text-[10px] font-mono-code tabular-nums"
                    style={{ color: "var(--text-low)" }}
                  >
                    <span>Surfaces: {digest.surface_count}</span>
                    <span>Incertitude: {digest.product_uncertainty}%</span>
                    <span>Blast: {digest.blast_radius_score}%</span>
                    <span>Propositions: {digest.pending_proposals}</span>
                    <span>Critiques: {digest.critical_findings}</span>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-1.5">
                  {digest.sandbox_count > 0 && (
                    <Button
                      variant="primary"
                      size="xs"
                      onClick={() => void promoteZone(digest.zone)}
                    >
                      <Rocket className="h-3 w-3" aria-hidden="true" />
                      <span>Promouvoir en active</span>
                    </Button>
                  )}
                  <Button
                    variant="secondary"
                    size="xs"
                    onClick={() => openCanvasZone(digest.zone)}
                  >
                    Ouvrir
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
