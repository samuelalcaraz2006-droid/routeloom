import { useMemo, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  Check,
  Clock,
  Minus,
  Search,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import type {
  BusinessRule,
  CompiledBundle,
  Decision,
  DomainObject,
  Persona,
  Scenario,
  StateCoverage,
  Surface,
  SurfaceStateKey,
} from "../generated";
import { Button, Chip, InfoNote, type Tone } from "./ui";

const INITIAL_ROW_LIMIT = 25;

const STATE_COLUMNS: Array<{ key: SurfaceStateKey; label: string }> = [
  { key: "normal", label: "Normal" },
  { key: "empty", label: "Vide" },
  { key: "loading", label: "Charg." },
  { key: "error", label: "Erreur" },
  { key: "unauthorized", label: "Auth" },
];

export interface ParsedMarkdownSection {
  title: string;
  level: number;
  lines: string[];
}

export function parseMarkdownSections(markdown: string): {
  docTitle: string | null;
  sections: ParsedMarkdownSection[];
} {
  const lines = markdown.split(/\r?\n/);
  let docTitle: string | null = null;
  const sections: ParsedMarkdownSection[] = [];
  let current: ParsedMarkdownSection | null = null;

  for (const rawLine of lines) {
    const h1 = rawLine.match(/^#\s+(.+)$/);
    if (h1 && !docTitle && !current) {
      docTitle = h1[1].trim();
      continue;
    }
    const heading = rawLine.match(/^(#{2,3})\s+(.+)$/);
    if (heading) {
      current = {
        level: heading[1].length,
        title: heading[2].trim(),
        lines: [],
      };
      sections.push(current);
      continue;
    }
    if (current) {
      current.lines.push(rawLine);
    } else if (rawLine.trim()) {
      current = { level: 2, title: "Aperçu", lines: [rawLine] };
      sections.push(current);
    }
  }

  return { docTitle, sections };
}

function renderInlineMarkdown(text: string): ReactNode[] {
  const tokens = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return tokens.map((token, idx) => {
    if (token.startsWith("`") && token.endsWith("`") && token.length >= 2) {
      return (
        <code
          key={idx}
          className="font-mono-code rounded-[4px] border px-1 py-0 text-[11px]"
          style={{
            backgroundColor: "var(--surface-s2)",
            borderColor: "var(--outline-low)",
            color: "var(--text-high)",
          }}
        >
          {token.slice(1, -1)}
        </code>
      );
    }
    if (token.startsWith("**") && token.endsWith("**") && token.length >= 4) {
      return (
        <strong key={idx} className="font-semibold" style={{ color: "var(--text-high)" }}>
          {token.slice(2, -2)}
        </strong>
      );
    }
    return <span key={idx}>{token}</span>;
  });
}

function MarkdownSectionBlocks({ lines }: { lines: string[] }) {
  const blocks: ReactNode[] = [];
  let listItems: string[] = [];
  let keyCounter = 0;

  const flushList = () => {
    if (listItems.length === 0) {
      return;
    }
    blocks.push(
      <ul key={`ul-${keyCounter++}`} className="list-disc space-y-1 pl-5 text-xs">
        {listItems.map((item, idx) => (
          <li key={idx} style={{ color: "var(--text-med)" }}>
            {renderInlineMarkdown(item)}
          </li>
        ))}
      </ul>,
    );
    listItems = [];
  };

  for (const line of lines) {
    const trimmed = line.trim();
    if (!trimmed) {
      flushList();
      continue;
    }
    const bullet = trimmed.match(/^[-*]\s+(.+)$/);
    if (bullet) {
      listItems.push(bullet[1]);
      continue;
    }
    flushList();
    blocks.push(
      <p key={`p-${keyCounter++}`} className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
        {renderInlineMarkdown(trimmed)}
      </p>,
    );
  }
  flushList();

  return <div className="space-y-2">{blocks}</div>;
}

function CoverageCell({ coverage }: { coverage: StateCoverage }) {
  if (coverage === "covered") {
    return (
      <span
        className="inline-flex h-5 w-5 items-center justify-center rounded-full"
        style={{ backgroundColor: "var(--success-tint)", color: "var(--success-text)" }}
        title="covered"
        aria-label="Couvert"
      >
        <Check className="h-3 w-3" aria-hidden="true" />
      </span>
    );
  }
  if (coverage === "draft") {
    return (
      <span
        className="inline-flex h-5 w-5 items-center justify-center rounded-full"
        style={{ backgroundColor: "var(--brand-tint)", color: "var(--brand-text)" }}
        title="draft"
        aria-label="Brouillon"
      >
        <Clock className="h-3 w-3" aria-hidden="true" />
      </span>
    );
  }
  if (coverage === "missing") {
    return (
      <span
        className="inline-flex h-5 w-5 items-center justify-center rounded-full"
        style={{ backgroundColor: "var(--warning-tint)", color: "var(--warning-text)" }}
        title="missing"
        aria-label="Manquant"
      >
        <AlertTriangle className="h-3 w-3" aria-hidden="true" />
      </span>
    );
  }
  return (
    <span
      className="inline-flex h-5 w-5 items-center justify-center rounded-full"
      style={{ backgroundColor: "var(--surface-s2)", color: "var(--text-low)" }}
      title="na"
      aria-label="Non applicable"
    >
      <Minus className="h-3 w-3" aria-hidden="true" />
    </span>
  );
}

function severityTone(severity: string): Tone {
  switch (severity) {
    case "must":
    case "error":
      return "danger";
    case "should":
    case "warning":
      return "warning";
    default:
      return "info";
  }
}

export interface SpecReadableViewProps {
  bundle: CompiledBundle;
  personas: Persona[];
  objects: DomainObject[];
  rules: BusinessRule[];
  decisions: Decision[];
  surfaces: Surface[];
  scenarios: Scenario[];
  onlyGaps: boolean;
}

export function SpecReadableView({
  bundle,
  personas,
  objects,
  rules,
  decisions,
  surfaces,
  scenarios,
  onlyGaps,
}: SpecReadableViewProps) {
  const hasStructuredGraph =
    personas.length > 0 ||
    objects.length > 0 ||
    rules.length > 0 ||
    decisions.length > 0 ||
    surfaces.length > 0 ||
    scenarios.length > 0;

  const rlsEnabledCount = objects.filter((o) => o.rls_enabled === true).length;
  const missingStatesTotal = surfaces.reduce(
    (sum, s) =>
      sum +
      STATE_COLUMNS.reduce((acc, col) => acc + (s.states[col.key] === "missing" ? 1 : 0), 0),
    0,
  );
  const parsed = parseMarkdownSections(bundle.spec_markdown);

  const [objectQuery, setObjectQuery] = useState("");
  const [objectOnlyRlsOff, setObjectOnlyRlsOff] = useState(false);
  const [showAllObjects, setShowAllObjects] = useState(false);

  const [surfaceQuery, setSurfaceQuery] = useState("");
  const [surfaceOnlyGaps, setSurfaceOnlyGaps] = useState(false);
  const [showAllSurfaces, setShowAllSurfaces] = useState(false);

  const [showAllDiagnostics, setShowAllDiagnostics] = useState(false);
  const visibleDiagnostics = showAllDiagnostics
    ? bundle.diagnostic_summary.items
    : bundle.diagnostic_summary.items.slice(0, INITIAL_ROW_LIMIT);

  const rlsDisabledCount = useMemo(
    () => objects.filter((o) => o.rls_enabled === false).length,
    [objects],
  );
  const filteredObjects = useMemo(() => {
    const q = objectQuery.trim().toLowerCase();
    return objects.filter((o) => {
      if (objectOnlyRlsOff && o.rls_enabled !== false) {
        return false;
      }
      if (!q) {
        return true;
      }
      return (
        o.name.toLowerCase().includes(q) ||
        (o.table_name ?? "").toLowerCase().includes(q) ||
        o.description.toLowerCase().includes(q)
      );
    });
  }, [objects, objectQuery, objectOnlyRlsOff]);
  const visibleObjects = showAllObjects
    ? filteredObjects
    : filteredObjects.slice(0, INITIAL_ROW_LIMIT);

  const surfacesWithGapsCount = useMemo(
    () =>
      surfaces.filter((s) =>
        STATE_COLUMNS.some((col) => s.states[col.key] === "missing"),
      ).length,
    [surfaces],
  );
  const filteredSurfaces = useMemo(() => {
    const q = surfaceQuery.trim().toLowerCase();
    return surfaces.filter((s) => {
      if (
        surfaceOnlyGaps &&
        !STATE_COLUMNS.some((col) => s.states[col.key] === "missing")
      ) {
        return false;
      }
      if (!q) {
        return true;
      }
      return (
        s.title.toLowerCase().includes(q) ||
        (s.zone ?? "").toLowerCase().includes(q) ||
        (s.code_binding?.route_pattern ?? "").toLowerCase().includes(q)
      );
    });
  }, [surfaces, surfaceQuery, surfaceOnlyGaps]);
  const visibleSurfaces = showAllSurfaces
    ? filteredSurfaces
    : filteredSurfaces.slice(0, INITIAL_ROW_LIMIT);

  return (
    <div className="space-y-6" data-testid="spec-readable-view">
      {/* Synthèse KPI cards */}
      <section aria-label="Synthèse">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
            Synthèse{onlyGaps ? " · Delta (travail restant)" : ""}
          </h2>
          {parsed.docTitle && (
            <span className="text-[11px]" style={{ color: "var(--text-med)" }}>
              {parsed.docTitle}
            </span>
          )}
        </div>
        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div className="at-card rounded-[12px] p-3.5">
            <div className="text-[11px] font-medium" style={{ color: "var(--text-med)" }}>
              Personas
            </div>
            <div className="font-display tabular-nums mt-1 text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {personas.length}
            </div>
          </div>
          <div className="at-card rounded-[12px] p-3.5">
            <div className="text-[11px] font-medium" style={{ color: "var(--text-med)" }}>
              Objets &amp; RLS
            </div>
            <div className="font-display tabular-nums mt-1 text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {objects.length}
              {objects.length > 0 && (
                <span className="ml-1.5 text-xs font-normal" style={{ color: "var(--text-med)" }}>
                  ({rlsEnabledCount} RLS+)
                </span>
              )}
            </div>
          </div>
          <div className="at-card rounded-[12px] p-3.5">
            <div className="text-[11px] font-medium" style={{ color: "var(--text-med)" }}>
              Surfaces
            </div>
            <div className="font-display tabular-nums mt-1 text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {surfaces.length}
              {missingStatesTotal > 0 && (
                <span className="ml-1.5 text-xs font-normal" style={{ color: "var(--warning-text)" }}>
                  ({missingStatesTotal} trous)
                </span>
              )}
            </div>
          </div>
          <div className="at-card rounded-[12px] p-3.5">
            <div className="text-[11px] font-medium" style={{ color: "var(--text-med)" }}>
              Tickets / Diag.
            </div>
            <div className="font-display tabular-nums mt-1 text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {bundle.tickets.length}
              <span className="ml-1.5 text-xs font-normal" style={{ color: "var(--text-med)" }}>
                ({bundle.diagnostic_summary.error_count}e · {bundle.diagnostic_summary.warning_count}w)
              </span>
            </div>
          </div>
        </div>
      </section>

      {!hasStructuredGraph ? (
        <div className="space-y-4">
          {parsed.sections.map((sec, idx) => (
            <section key={`${sec.title}-${idx}`} className="at-card rounded-[14px] p-5">
              <h2 className="font-display mb-2.5 text-sm font-semibold" style={{ color: "var(--text-high)" }}>
                {sec.title}
              </h2>
              <MarkdownSectionBlocks lines={sec.lines} />
            </section>
          ))}
        </div>
      ) : (
        <>
          {/* Personas */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div className="border-b px-5 py-3" style={{ borderColor: "var(--outline-low)" }}>
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Personas ({personas.length})
              </h2>
            </div>
            {personas.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucun persona défini.
              </p>
            ) : (
              <div className="grid grid-cols-1 gap-3 p-4 sm:grid-cols-2">
                {personas.map((p) => (
                  <div
                    key={p.id}
                    className="rounded-[10px] border p-3 text-xs"
                    style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                        {p.name}
                      </span>
                      <div className="flex items-center gap-1">
                        <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                          {p.role}
                        </Chip>
                        {p.plan && (
                          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                            {p.plan}
                          </Chip>
                        )}
                      </div>
                    </div>
                    {p.context && (
                      <p className="mt-1.5 leading-relaxed" style={{ color: "var(--text-med)" }}>
                        {p.context}
                      </p>
                    )}
                  </div>
                ))}
              </div>
            )}
          </section>

          {/* Objets & RLS */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div
              className="flex flex-wrap items-center justify-between gap-2 border-b px-5 py-3"
              style={{ borderColor: "var(--outline-low)" }}
            >
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Objets &amp; RLS ({filteredObjects.length}/{objects.length})
              </h2>
              {objects.length > 0 && (
                <div className="flex flex-wrap items-center gap-2">
                  <label className="relative flex items-center">
                    <Search
                      className="pointer-events-none absolute left-2.5 h-3.5 w-3.5"
                      style={{ color: "var(--text-low)" }}
                      aria-hidden="true"
                    />
                    <input
                      type="search"
                      value={objectQuery}
                      onChange={(e) => setObjectQuery(e.target.value)}
                      placeholder="Filtrer objets…"
                      aria-label="Filtrer les objets dans SPEC"
                      className="w-44 rounded-[8px] border py-1 pl-8 pr-2.5 text-xs outline-none"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                        color: "var(--text-high)",
                      }}
                    />
                  </label>
                  <button
                    type="button"
                    onClick={() => setObjectOnlyRlsOff((prev) => !prev)}
                    aria-pressed={objectOnlyRlsOff}
                    className="rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors"
                    style={{
                      backgroundColor: objectOnlyRlsOff ? "var(--danger-tint)" : "transparent",
                      borderColor: objectOnlyRlsOff ? "var(--danger-border)" : "var(--outline-low)",
                      color: objectOnlyRlsOff ? "var(--danger-text)" : "var(--text-med)",
                    }}
                  >
                    RLS− ({rlsDisabledCount})
                  </button>
                </div>
              )}
            </div>
            {objects.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucun objet métier déclaré.
              </p>
            ) : filteredObjects.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucun objet ne correspond au filtre.
              </p>
            ) : (
              <>
                <div className="overflow-x-auto">
                  <table className="w-full border-collapse text-xs">
                    <thead>
                      <tr
                        className="border-b text-left text-[11px] uppercase tracking-[0.04em]"
                        style={{
                          borderColor: "var(--outline-low)",
                          backgroundColor: "var(--surface-s1)",
                          color: "var(--text-low)",
                        }}
                      >
                        <th className="px-5 py-2.5 font-semibold">Objet</th>
                        <th className="px-3 py-2.5 font-semibold">Table SQL</th>
                        <th className="px-3 py-2.5 font-semibold">RLS Postgres</th>
                        <th className="px-3 py-2.5 text-right font-semibold">Champs</th>
                        <th className="px-3 py-2.5 text-right font-semibold">Policies</th>
                        <th className="px-5 py-2.5 text-right font-semibold">Endpoints</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                      {visibleObjects.map((obj) => (
                      <tr key={obj.id}>
                        <td className="px-5 py-2.5">
                          <div className="font-semibold" style={{ color: "var(--text-high)" }}>
                            {obj.name}
                          </div>
                          {obj.description && (
                            <div className="text-[11px]" style={{ color: "var(--text-med)" }}>
                              {obj.description}
                            </div>
                          )}
                        </td>
                        <td className="px-3 py-2.5">
                          {obj.table_name ? (
                            <code className="font-mono-code text-[11px]" style={{ color: "var(--text-high)" }}>
                              {obj.table_name}
                            </code>
                          ) : (
                            <span style={{ color: "var(--text-low)" }}>—</span>
                          )}
                        </td>
                        <td className="px-3 py-2.5">
                          {obj.rls_enabled === true ? (
                            <Chip tone="success" className="px-1.5 py-0 text-[10px]">
                              <ShieldCheck className="h-3 w-3" aria-hidden="true" />
                              <span>Activée</span>
                            </Chip>
                          ) : obj.rls_enabled === false ? (
                            <Chip tone="danger" className="px-1.5 py-0 text-[10px]">
                              <ShieldAlert className="h-3 w-3" aria-hidden="true" />
                              <span>Désactivée</span>
                            </Chip>
                          ) : (
                            <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
                              Non détectée
                            </Chip>
                          )}
                        </td>
                        <td className="tabular-nums px-3 py-2.5 text-right" style={{ color: "var(--text-med)" }}>
                          {obj.fields.length}
                        </td>
                        <td className="tabular-nums px-3 py-2.5 text-right" style={{ color: "var(--text-med)" }}>
                          {obj.raw_policies?.length ?? 0}
                        </td>
                        <td className="tabular-nums px-5 py-2.5 text-right" style={{ color: "var(--text-med)" }}>
                          {obj.endpoints.length}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              {filteredObjects.length > INITIAL_ROW_LIMIT && (
                <div
                  className="flex items-center justify-between border-t px-5 py-2.5"
                  style={{ borderColor: "var(--outline-low)" }}
                >
                  <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
                    Affichage de {visibleObjects.length} sur {filteredObjects.length}
                  </span>
                  <Button
                    variant="secondary"
                    size="xs"
                    onClick={() => setShowAllObjects((prev) => !prev)}
                  >
                    {showAllObjects ? "Réduire (25)" : `Afficher tout (${filteredObjects.length})`}
                  </Button>
                </div>
              )}
              </>
            )}
          </section>

          {/* Règles métier */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div className="border-b px-5 py-3" style={{ borderColor: "var(--outline-low)" }}>
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Règles métier ({rules.length})
              </h2>
            </div>
            {rules.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucune règle métier formalisée.
              </p>
            ) : (
              <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {rules.map((rule) => (
                  <li key={rule.id} className="space-y-1 px-5 py-3 text-xs">
                    <div className="flex flex-wrap items-center gap-2">
                      <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                        {rule.code}
                      </Chip>
                      <Chip tone={severityTone(rule.severity)} className="px-1.5 py-0 text-[10px]">
                        {rule.severity.toUpperCase()}
                      </Chip>
                      <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                        {rule.title}
                      </span>
                    </div>
                    {rule.statement && (
                      <p className="leading-relaxed" style={{ color: "var(--text-med)" }}>
                        {rule.statement}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </section>

          {/* Décisions */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div className="border-b px-5 py-3" style={{ borderColor: "var(--outline-low)" }}>
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Décisions ({decisions.length})
              </h2>
            </div>
            {decisions.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucune décision enregistrée.
              </p>
            ) : (
              <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {decisions.map((dec) => (
                  <li key={dec.id} className="space-y-1 px-5 py-3 text-xs">
                    <div className="flex flex-wrap items-center gap-2">
                      <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                        {dec.code}
                      </Chip>
                      <Chip
                        tone={dec.status === "active" ? "success" : "neutral"}
                        className="px-1.5 py-0 text-[10px]"
                      >
                        {dec.status}
                      </Chip>
                      <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                        {dec.title}
                      </span>
                    </div>
                    {dec.statement && (
                      <p className="leading-relaxed" style={{ color: "var(--text-med)" }}>
                        {dec.statement}
                      </p>
                    )}
                  </li>
                ))}
              </ul>
            )}
          </section>

          {/* Surfaces & Couverture d'états */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div
              className="flex flex-wrap items-center justify-between gap-2 border-b px-5 py-3"
              style={{ borderColor: "var(--outline-low)" }}
            >
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Surfaces &amp; Couverture d&apos;états ({filteredSurfaces.length}/{surfaces.length})
              </h2>
              {surfaces.length > 0 && (
                <div className="flex flex-wrap items-center gap-2">
                  <label className="relative flex items-center">
                    <Search
                      className="pointer-events-none absolute left-2.5 h-3.5 w-3.5"
                      style={{ color: "var(--text-low)" }}
                      aria-hidden="true"
                    />
                    <input
                      type="search"
                      value={surfaceQuery}
                      onChange={(e) => setSurfaceQuery(e.target.value)}
                      placeholder="Filtrer surfaces…"
                      aria-label="Filtrer les surfaces dans SPEC"
                      className="w-44 rounded-[8px] border py-1 pl-8 pr-2.5 text-xs outline-none"
                      style={{
                        backgroundColor: "var(--surface-s1)",
                        borderColor: "var(--outline-low)",
                        color: "var(--text-high)",
                      }}
                    />
                  </label>
                  <button
                    type="button"
                    onClick={() => setSurfaceOnlyGaps((prev) => !prev)}
                    aria-pressed={surfaceOnlyGaps}
                    className="rounded-full border px-2.5 py-0.5 text-[11px] font-medium transition-colors"
                    style={{
                      backgroundColor: surfaceOnlyGaps ? "var(--warning-tint)" : "transparent",
                      borderColor: surfaceOnlyGaps ? "var(--warning-border)" : "var(--outline-low)",
                      color: surfaceOnlyGaps ? "var(--warning-text)" : "var(--text-med)",
                    }}
                  >
                    Trous uniquement ({surfacesWithGapsCount})
                  </button>
                </div>
              )}
            </div>
            {surfaces.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucune surface cartographiée.
              </p>
            ) : filteredSurfaces.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucune surface ne correspond au filtre.
              </p>
            ) : (
              <>
                <div className="overflow-x-auto">
                  <table className="w-full border-collapse text-xs">
                    <thead>
                      <tr
                        className="border-b text-left text-[11px] uppercase tracking-[0.04em]"
                        style={{
                          borderColor: "var(--outline-low)",
                          backgroundColor: "var(--surface-s1)",
                          color: "var(--text-low)",
                        }}
                      >
                        <th className="px-5 py-2.5 font-semibold">Surface</th>
                        <th className="px-3 py-2.5 font-semibold">Zone</th>
                        <th className="px-3 py-2.5 font-semibold">Route</th>
                        {STATE_COLUMNS.map((col) => (
                          <th key={col.key} className="px-2.5 py-2.5 text-center font-semibold">
                            {col.label}
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                      {visibleSurfaces.map((s) => (
                      <tr key={s.id}>
                        <td className="px-5 py-2.5 font-medium" style={{ color: "var(--text-high)" }}>
                          <div className="flex flex-wrap items-center gap-1.5">
                            <span>{s.title}</span>
                            {s.external_entry && (
                              <Chip tone="info" className="px-1.5 py-0 text-[10px]">
                                Externe
                              </Chip>
                            )}
                            {s.kind === "off_app" && s.channel === "email" && (
                              <Chip tone="brand" className="px-1.5 py-0 text-[10px]">
                                Email
                              </Chip>
                            )}
                          </div>
                        </td>
                        <td className="px-3 py-2.5">
                          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                            {s.zone?.trim() || "non-classé"}
                          </Chip>
                        </td>
                        <td className="px-3 py-2.5">
                          {s.code_binding?.route_pattern ? (
                            <code className="font-mono-code text-[11px]" style={{ color: "var(--text-med)" }}>
                              {s.code_binding.route_pattern}
                            </code>
                          ) : (
                            <span style={{ color: "var(--text-low)" }}>—</span>
                          )}
                        </td>
                        {STATE_COLUMNS.map((col) => (
                          <td key={col.key} className="px-2.5 py-2.5 text-center">
                            <CoverageCell coverage={s.states[col.key]} />
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
              {filteredSurfaces.length > INITIAL_ROW_LIMIT && (
                <div
                  className="flex items-center justify-between border-t px-5 py-2.5"
                  style={{ borderColor: "var(--outline-low)" }}
                >
                  <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
                    Affichage de {visibleSurfaces.length} sur {filteredSurfaces.length}
                  </span>
                  <Button
                    variant="secondary"
                    size="xs"
                    onClick={() => setShowAllSurfaces((prev) => !prev)}
                  >
                    {showAllSurfaces ? "Réduire (25)" : `Afficher tout (${filteredSurfaces.length})`}
                  </Button>
                </div>
              )}
              </>
            )}
          </section>

          {/* Scénarios */}
          <section className="at-card overflow-hidden rounded-[14px]">
            <div className="border-b px-5 py-3" style={{ borderColor: "var(--outline-low)" }}>
              <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
                Scénarios ({scenarios.length})
              </h2>
            </div>
            {scenarios.length === 0 ? (
              <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
                Aucun scénario défini.
              </p>
            ) : (
              <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {scenarios.map((sc) => (
                  <li key={sc.id} className="flex flex-wrap items-start justify-between gap-2 px-5 py-3 text-xs">
                    <div className="space-y-0.5">
                      <div className="flex items-center gap-2">
                        <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                          {sc.code}
                        </Chip>
                        <span className="font-semibold" style={{ color: "var(--text-high)" }}>
                          {sc.title}
                        </span>
                      </div>
                      {sc.goal && (
                        <p style={{ color: "var(--text-med)" }}>{sc.goal}</p>
                      )}
                    </div>
                    <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                      {sc.steps.length} étape{sc.steps.length > 1 ? "s" : ""}
                    </Chip>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}

      {/* Diagnostics */}
      <section className="at-card overflow-hidden rounded-[14px]">
        <div className="border-b px-5 py-3" style={{ borderColor: "var(--outline-low)" }}>
          <h2 className="font-display text-sm font-semibold tabular-nums" style={{ color: "var(--text-high)" }}>
            Diagnostics ({bundle.diagnostic_summary.items.length})
          </h2>
        </div>
        {bundle.diagnostic_summary.items.length === 0 ? (
          <div className="p-4">
            <InfoNote
              tone={
                bundle.diagnostic_summary.error_count > 0
                  ? "danger"
                  : bundle.diagnostic_summary.warning_count > 0
                    ? "warning"
                    : "success"
              }
              title={
                bundle.diagnostic_summary.error_count === 0 &&
                bundle.diagnostic_summary.warning_count === 0
                  ? "Aucune anomalie détectée dans le graphe."
                  : `${bundle.diagnostic_summary.error_count} erreur(s) · ${bundle.diagnostic_summary.warning_count} avertissement(s)`
              }
            />
          </div>
        ) : (
          <>
            <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
              {visibleDiagnostics.map((item, idx) => (
                <li key={`${item.code}-${item.entity_id ?? idx}`} className="flex flex-wrap items-center gap-2 px-5 py-2.5 text-xs">
                  <Chip tone={severityTone(item.severity)} mono className="px-1.5 py-0 text-[10px]">
                    {item.code}
                  </Chip>
                  <span style={{ color: "var(--text-high)" }}>{item.message}</span>
                </li>
              ))}
            </ul>
            {bundle.diagnostic_summary.items.length > INITIAL_ROW_LIMIT && (
              <div
                className="flex items-center justify-between border-t px-5 py-2.5"
                style={{ borderColor: "var(--outline-low)" }}
              >
                <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
                  Affichage de {visibleDiagnostics.length} sur {bundle.diagnostic_summary.items.length}
                </span>
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => setShowAllDiagnostics((prev) => !prev)}
                >
                  {showAllDiagnostics
                    ? "Réduire (25)"
                    : `Afficher tout (${bundle.diagnostic_summary.items.length})`}
                </Button>
              </div>
            )}
          </>
        )}
      </section>
    </div>
  );
}
