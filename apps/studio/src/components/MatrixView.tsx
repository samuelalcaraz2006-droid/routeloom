import { useMemo, useState } from "react";
import { AlertTriangle, CheckCircle2, Filter, LayoutGrid, Search } from "lucide-react";
import {
  ARCHETYPE_OPTIONS,
  FIDELITY_OPTIONS,
  archetypeLabel,
} from "../data/wireframeCatalog";
import type {
  Fidelity,
  StateCoverage,
  Surface,
  SurfaceArchetype,
  SurfaceStateKey,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { SURFACE_STATES } from "./SurfaceNode";
import { Button, Chip, InfoNote, type Tone } from "./ui";

const STATE_LABELS: Record<SurfaceStateKey, string> = {
  normal: "Normal",
  empty: "Vide",
  loading: "Chargement",
  error: "Erreur",
  unauthorized: "Non autorisé",
};

const COVERAGE_CYCLE: StateCoverage[] = ["missing", "draft", "covered", "na"];

const COVERAGE_LABELS: Record<StateCoverage, string> = {
  missing: "missing",
  draft: "draft",
  covered: "covered",
  na: "n/a",
};

function coverageTone(coverage: StateCoverage): Tone {
  switch (coverage) {
    case "covered":
      return "success";
    case "draft":
      return "brand";
    case "missing":
      return "warning";
    case "na":
      return "neutral";
  }
}

function nextCoverage(current: StateCoverage): StateCoverage {
  const idx = COVERAGE_CYCLE.indexOf(current);
  return COVERAGE_CYCLE[(idx + 1) % COVERAGE_CYCLE.length];
}

function hasMissingState(surface: Surface): boolean {
  return SURFACE_STATES.some((key) => surface.states[key] === "missing");
}

function isInteractiveE2eTarget(surface: Surface): boolean {
  if (surface.status === "deprecated" || surface.status === "ghost" || surface.kind !== "page") {
    return false;
  }
  const zone = (surface.zone ?? "").toLowerCase();
  return !(
    zone === "site" ||
    zone === "public" ||
    zone.startsWith("public/") ||
    zone === "auth" ||
    zone === "accueil" ||
    zone.startsWith("off-app/")
  );
}

export function MatrixView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const scenarios = useStudioStore((s) => s.scenarios);
  const statuses = useStudioStore((s) => s.statuses);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const updateSurface = useStudioStore((s) => s.updateSurface);
  const openWireframeForSurface = useStudioStore((s) => s.openWireframeForSurface);

  const [query, setQuery] = useState("");
  const [gapsOnly, setGapsOnly] = useState(false);
  const [untestedOnly, setUntestedOnly] = useState(false);
  const [fidelityFilter, setFidelityFilter] = useState<string>("all");
  const [archetypeFilter, setArchetypeFilter] = useState<string>("all");

  const e2eCountBySurface = useMemo(() => {
    const map = new Map<string, number>();
    for (const sc of scenarios) {
      const visited = new Set(sc.steps.map((st) => st.surface_id));
      for (const sid of visited) {
        map.set(sid, (map.get(sid) ?? 0) + 1);
      }
    }
    return map;
  }, [scenarios]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return surfaces.filter((surface) => {
      if (gapsOnly && !hasMissingState(surface)) {
        return false;
      }
      if (untestedOnly && ((e2eCountBySurface.get(surface.id) ?? 0) > 0 || !isInteractiveE2eTarget(surface))) {
        return false;
      }
      if (fidelityFilter !== "all" && surface.fidelity !== fidelityFilter) {
        return false;
      }
      if (archetypeFilter === "none" && surface.archetype) {
        return false;
      }
      if (
        archetypeFilter !== "all" &&
        archetypeFilter !== "none" &&
        surface.archetype !== archetypeFilter
      ) {
        return false;
      }
      if (!q) {
        return true;
      }
      const route = surface.code_binding?.route_pattern ?? "";
      return (
        surface.title.toLowerCase().includes(q) ||
        route.toLowerCase().includes(q) ||
        (surface.archetype ? archetypeLabel(surface.archetype).toLowerCase().includes(q) : false)
      );
    });
  }, [surfaces, query, gapsOnly, untestedOnly, e2eCountBySurface, fidelityFilter, archetypeFilter]);

  const stats = useMemo(() => {
    const totalCells = filtered.length * SURFACE_STATES.length;
    let coveredOrNa = 0;
    let missing = 0;
    let stale = 0;
    for (const surface of filtered) {
      if (statuses[surface.id]?.state === "stale") {
        stale += 1;
      }
      for (const key of SURFACE_STATES) {
        const val = surface.states[key];
        if (val === "covered" || val === "na") {
          coveredOrNa += 1;
        } else if (val === "missing") {
          missing += 1;
        }
      }
    }
    const rate = totalCells === 0 ? 100 : Math.round((coveredOrNa / totalCells) * 100);
    return { count: filtered.length, rate, missing, stale };
  }, [filtered, statuses]);

  async function handleCycleState(surface: Surface, key: SurfaceStateKey) {
    const next = nextCoverage(surface.states[key]);
    await updateSurface({
      ...surface,
      states: { ...surface.states, [key]: next },
    });
  }

  async function handleFidelityChange(surface: Surface, fidelity: Fidelity) {
    await updateSurface({ ...surface, fidelity });
  }

  async function handleArchetypeChange(surface: Surface, raw: string) {
    await updateSurface({
      ...surface,
      archetype: raw === "" ? undefined : (raw as SurfaceArchetype),
    });
  }

  return (
    <div
      className="flex h-full flex-col gap-5 overflow-y-auto p-6"
      style={{ backgroundColor: "var(--surface-s1)" }}
    >
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h1 className="font-display text-2xl font-semibold tracking-[-0.02em]">
            Matrice des trous
          </h1>
          <p className="text-pretty mt-1 text-xs" style={{ color: "var(--text-med)" }}>
            Croisez chaque Surface avec ses 5 états critiques. Cliquez sur une cellule pour
            faire progresser sa couverture (<span className="font-mono-code">missing → draft → covered → n/a</span>).
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <div className="at-card flex items-center gap-2 rounded-[12px] px-3 py-2">
            <span className="text-[11px]" style={{ color: "var(--text-med)" }}>
              Surfaces
            </span>
            <span className="tabular-nums font-mono-code text-sm font-semibold">
              {stats.count}
            </span>
          </div>
          <div className="at-card flex items-center gap-2 rounded-[12px] px-3 py-2">
            <CheckCircle2
              className="h-3.5 w-3.5"
              style={{ color: "var(--success-text)" }}
              aria-hidden="true"
            />
            <span className="text-[11px]" style={{ color: "var(--text-med)" }}>
              Couverture
            </span>
            <span className="tabular-nums font-mono-code text-sm font-semibold">
              {stats.rate}%
            </span>
          </div>
          <div className="at-card flex items-center gap-2 rounded-[12px] px-3 py-2">
            <Chip tone={stats.missing > 0 ? "warning" : "success"} mono dot className="tabular-nums">
              {stats.missing} trou{stats.missing > 1 ? "s" : ""}
            </Chip>
          </div>
          {stats.stale > 0 && (
            <div className="at-card flex items-center gap-2 rounded-[12px] px-3 py-2">
              <AlertTriangle
                className="h-3.5 w-3.5"
                style={{ color: "var(--warning-text)" }}
                aria-hidden="true"
              />
              <span className="tabular-nums text-xs font-medium" style={{ color: "var(--warning-text)" }}>
                {stats.stale} à réconcilier
              </span>
            </div>
          )}
        </div>
      </div>

      <div className="at-card flex flex-wrap items-center gap-2.5 rounded-[14px] p-3">
        <div className="relative min-w-52 flex-1">
          <Search
            className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2"
            style={{ color: "var(--text-low)" }}
            aria-hidden="true"
          />
          <label htmlFor="matrix-search" className="visually-hidden">
            Filtrer les Surfaces
          </label>
          <input
            id="matrix-search"
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filtrer par titre, route ou archétype..."
            className="at-input w-full py-1.5 pl-8 pr-3 text-xs"
          />
        </div>

        <Button
          variant={gapsOnly ? "warning" : "secondary"}
          size="sm"
          aria-pressed={gapsOnly}
          onClick={() => setGapsOnly((v) => !v)}
        >
          <Filter className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Trous uniquement</span>
        </Button>

        <Button
          variant={untestedOnly ? "warning" : "secondary"}
          size="sm"
          aria-pressed={untestedOnly}
          onClick={() => setUntestedOnly((v) => !v)}
        >
          <span>Sans E2E</span>
        </Button>

        <label htmlFor="matrix-fidelity" className="visually-hidden">
          Filtrer par fidélité
        </label>
        <select
          id="matrix-fidelity"
          value={fidelityFilter}
          onChange={(e) => setFidelityFilter(e.target.value)}
          className="at-input px-2.5 py-1.5 text-xs"
        >
          <option value="all">Toutes fidélités</option>
          {FIDELITY_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>

        <label htmlFor="matrix-archetype" className="visually-hidden">
          Filtrer par archétype
        </label>
        <select
          id="matrix-archetype"
          value={archetypeFilter}
          onChange={(e) => setArchetypeFilter(e.target.value)}
          className="at-input px-2.5 py-1.5 text-xs"
        >
          <option value="all">Tous archétypes</option>
          <option value="none">Sans archétype</option>
          {ARCHETYPE_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>
      </div>

      {filtered.length === 0 ? (
        <InfoNote
          tone="info"
          title="Aucune Surface ne correspond aux filtres"
          action={
            <Button
              variant="secondary"
              size="xs"
              onClick={() => {
                setQuery("");
                setGapsOnly(false);
                setUntestedOnly(false);
                setFidelityFilter("all");
                setArchetypeFilter("all");
              }}
            >
              Réinitialiser
            </Button>
          }
        >
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Ajustez la recherche ou désactivez le filtre « Trous uniquement ».
          </p>
        </InfoNote>
      ) : (
        <div className="at-card overflow-x-auto rounded-[16px]">
          <table className="w-full min-w-[920px] border-collapse text-left text-xs">
            <thead>
              <tr
                className="sticky top-0 z-10 border-b text-[11px] font-semibold uppercase tracking-[0.05em]"
                style={{
                  backgroundColor: "var(--surface-s0)",
                  borderColor: "var(--outline-med)",
                  color: "var(--text-low)",
                }}
              >
                <th className="px-4 py-3">Surface</th>
                <th className="px-3 py-3">Fidélité</th>
                <th className="px-3 py-3">Archétype</th>
                <th className="px-3 py-3 text-center">E2E</th>
                <th className="px-3 py-3">Wireframe</th>
                {SURFACE_STATES.map((key) => (
                  <th key={key} className="px-2.5 py-3 text-center">
                    {STATE_LABELS[key]}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
              {filtered.map((surface) => {
                const isStale = statuses[surface.id]?.state === "stale";
                const blockCount = surface.wireframe?.blocks.length ?? 0;
                const e2eCount = e2eCountBySurface.get(surface.id) ?? 0;
                const needsE2e = isInteractiveE2eTarget(surface);
                return (
                  <tr
                    key={surface.id}
                    className="transition-colors hover:bg-[var(--surface-s2)]"
                    style={{ borderColor: "var(--outline-low)" }}
                  >
                    <td className="px-4 py-2.5">
                      <div className="flex flex-col gap-1">
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => selectEntity(surface.id, true)}
                            className="text-left font-semibold hover:underline"
                            style={{ color: "var(--text-high)" }}
                          >
                            {surface.title}
                          </button>
                          {isStale && (
                            <Chip tone="warning" dot className="px-1.5 py-0 text-[10px]">
                              À réconcilier
                            </Chip>
                          )}
                        </div>
                        {surface.code_binding?.route_pattern ? (
                          <code
                            className="font-mono-code text-[11px]"
                            style={{ color: "var(--text-med)" }}
                          >
                            {surface.code_binding.route_pattern}
                          </code>
                        ) : (
                          <span className="text-[11px]" style={{ color: "var(--text-low)" }}>
                            {surface.status === "ghost" ? "Surface fantôme" : "Non liée"}
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="px-3 py-2.5">
                      <select
                        aria-label={`Fidélité de ${surface.title}`}
                        value={surface.fidelity}
                        onChange={(e) =>
                          void handleFidelityChange(surface, e.target.value as Fidelity)
                        }
                        className="at-input px-2 py-1 text-[11px]"
                      >
                        {FIDELITY_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="px-3 py-2.5">
                      <select
                        aria-label={`Archétype de ${surface.title}`}
                        value={surface.archetype ?? ""}
                        onChange={(e) => void handleArchetypeChange(surface, e.target.value)}
                        className="at-input px-2 py-1 text-[11px]"
                      >
                        <option value="">Aucun</option>
                        {ARCHETYPE_OPTIONS.map((opt) => (
                          <option key={opt.value} value={opt.value}>
                            {opt.label}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="px-3 py-2.5 text-center">
                      {e2eCount > 0 ? (
                        <Chip tone="success" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                          {e2eCount}
                        </Chip>
                      ) : needsE2e ? (
                        <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
                          0 E2E
                        </Chip>
                      ) : (
                        <span className="text-[10px]" style={{ color: "var(--text-low)" }}>
                          —
                        </span>
                      )}
                    </td>
                    <td className="px-3 py-2.5">
                      <Button
                        variant={blockCount > 0 ? "secondary" : "ghost"}
                        size="xs"
                        onClick={() => openWireframeForSurface(surface.id)}
                      >
                        <LayoutGrid className="h-3 w-3" aria-hidden="true" />
                        <span className="tabular-nums">
                          {blockCount > 0 ? `${blockCount} bloc${blockCount > 1 ? "s" : ""}` : "Esquisser"}
                        </span>
                      </Button>
                    </td>
                    {SURFACE_STATES.map((key) => {
                      const val = surface.states[key];
                      const tone = coverageTone(val);
                      return (
                        <td key={key} className="px-2 py-2.5 text-center">
                          <button
                            type="button"
                            onClick={() => void handleCycleState(surface, key)}
                            aria-label={`${surface.title} — ${STATE_LABELS[key]} : ${val}`}
                            className="inline-flex min-w-18 cursor-pointer items-center justify-center rounded-[7px] transition-transform active:scale-95"
                          >
                            <Chip tone={tone} dot className="w-full justify-center px-2 py-0.5 text-[10px]">
                              {COVERAGE_LABELS[val]}
                            </Chip>
                          </button>
                        </td>
                      );
                    })}
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
