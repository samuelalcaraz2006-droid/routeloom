import { useMemo, useState } from "react";
import { Check, Copy, Palette, RefreshCw, Search } from "lucide-react";
import type { DesignToken, DesignTokenCategory } from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote } from "./ui";
import { ArtDirectionWizard } from "./da/ArtDirectionWizard";
import { LiveVariantRemix } from "./da/LiveVariantRemix";
import { RegistryRadarPanel } from "./da/RegistryRadarPanel";

type DesignSubTab = "tokens" | "wizard" | "remix" | "radar";

const DESIGN_SUB_TABS: readonly { id: DesignSubTab; label: string }[] = [
  { id: "tokens", label: "Tokens & WCAG" },
  { id: "wizard", label: "Atelier DA (3 portes)" },
  { id: "remix", label: "Variantes Live" },
  { id: "radar", label: "Radar Librairies & Expressivité" },
];

const CATEGORY_OPTIONS: readonly { key: "all" | DesignTokenCategory; label: string }[] = [
  { key: "all", label: "Tous" },
  { key: "color", label: "Couleurs" },
  { key: "font", label: "Typo" },
  { key: "radius", label: "Rayons" },
  { key: "spacing", label: "Espacements" },
  { key: "shadow", label: "Ombres" },
  { key: "other", label: "Autres" },
];

const SAFE_COLOR_VALUE_RE =
  /^(#[0-9a-fA-F]{3,8}|(?:rgb|rgba|hsl|hsla|oklch|oklab)\([0-9.,%\s/\-+a-zA-Z]+\)|[a-zA-Z]+)$/;

function isSafeColorSwatch(value: string): boolean {
  const trimmed = value.trim();
  if (trimmed.includes("url(") || trimmed.includes(";") || trimmed.includes("var(")) {
    return false;
  }
  return SAFE_COLOR_VALUE_RE.test(trimmed);
}

export function DesignSystemView() {
  const design = useStudioStore((s) => s.design);
  const auditReport = useStudioStore((s) => s.auditReport);
  const runScan = useStudioStore((s) => s.runScan);
  const setToast = useStudioStore((s) => s.setToast);
  const contrastChecks = useMemo(
    () => auditReport?.contrast_checks ?? [],
    [auditReport],
  );

  const [activeSubTab, setActiveSubTab] = useState<DesignSubTab>("tokens");
  const [category, setCategory] = useState<"all" | DesignTokenCategory>("all");
  const [query, setQuery] = useState("");
  const [scanning, setScanning] = useState(false);
  const [copiedToken, setCopiedToken] = useState<string | null>(null);
  const [copiedAll, setCopiedAll] = useState(false);

  const tokens = useMemo(() => design?.tokens ?? [], [design]);
  const components = useMemo(() => design?.components ?? [], [design]);

  const countsByCategory = useMemo(() => {
    const map = new Map<string, number>();
    for (const token of tokens) {
      map.set(token.category, (map.get(token.category) ?? 0) + 1);
    }
    return map;
  }, [tokens]);

  const filteredTokens = useMemo(() => {
    const q = query.trim().toLowerCase();
    return tokens.filter((t) => {
      if (category !== "all" && t.category !== category) {
        return false;
      }
      if (!q) {
        return true;
      }
      return (
        t.name.toLowerCase().includes(q) ||
        t.value.toLowerCase().includes(q) ||
        t.source_file.toLowerCase().includes(q)
      );
    });
  }, [tokens, category, query]);

  const colorSwatches = useMemo(
    () =>
      filteredTokens
        .filter((t) => t.category === "color" && isSafeColorSwatch(t.value))
        .slice(0, 36),
    [filteredTokens],
  );

  async function handleRescan() {
    setScanning(true);
    try {
      await runScan(true);
    } finally {
      setScanning(false);
    }
  }

  async function handleCopyToken(token: DesignToken) {
    const cssRef = `var(${token.name})`;
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(cssRef);
    }
    setCopiedToken(token.name);
    setToast(`Token copié : ${cssRef}`);
    window.setTimeout(() => setCopiedToken(null), 1600);
  }

  async function handleCopyMarkdown() {
    if (!design) {
      return;
    }
    const lines = [
      "# Contrat Design System",
      "",
      ...(design.theme_summary ? [design.theme_summary, ""] : []),
      "## Tokens",
      ...filteredTokens.map((t) => `- \`${t.name}\`: \`${t.value}\` (${t.category})`),
      ...(components.length > 0
        ? ["", "## Primitives UI", components.map((c) => `\`${c.name}\``).join(", ")]
        : []),
    ];
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(lines.join("\n"));
    }
    setCopiedAll(true);
    setToast(`${filteredTokens.length} token(s) copiés en Markdown.`);
    window.setTimeout(() => setCopiedAll(false), 1800);
  }

  const tabBar = (
    <div
      role="tablist"
      aria-label="Sections Design System et Atelier DA"
      className="flex flex-wrap gap-1.5 border-b pb-3"
      style={{ borderColor: "var(--outline-low)" }}
    >
      {DESIGN_SUB_TABS.map((tab) => {
        const active = activeSubTab === tab.id;
        return (
          <button
            key={tab.id}
            type="button"
            role="tab"
            aria-selected={active}
            onClick={() => setActiveSubTab(tab.id)}
            className="cursor-pointer rounded-[9px] border px-3 py-1.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)",
              borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
              color: active ? "var(--brand-text)" : "var(--text-med)",
            }}
          >
            {tab.label}
          </button>
        );
      })}
    </div>
  );

  if (activeSubTab !== "tokens") {
    return (
      <div className="mx-auto max-w-6xl space-y-6 p-6">
        {tabBar}
        {activeSubTab === "wizard" && (
          <ArtDirectionWizard onJumpToTab={(t) => setActiveSubTab(t)} />
        )}
        {activeSubTab === "remix" && <LiveVariantRemix />}
        {activeSubTab === "radar" && <RegistryRadarPanel />}
      </div>
    );
  }

  if (!design) {
    return (
      <div className="mx-auto max-w-6xl space-y-6 p-6">
        {tabBar}
        <div className="mx-auto max-w-3xl py-4">
          <InfoNote
            tone="brand"
            icon={<Palette className="h-4 w-4" />}
            title="Aucun Contrat Design System détecté"
            action={
              <Button
                variant="primary"
                size="xs"
                disabled={scanning}
                onClick={() => void handleRescan()}
              >
                <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} aria-hidden="true" />
                <span>{scanning ? "Scan..." : "Scanner le code"}</span>
              </Button>
            }
          >
            <p className="text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
              Lancez un scan pour extraire automatiquement vos variables CSS (<code>:root</code>,{" "}
              <code>@theme</code>, <code>globals.css</code>), votre résumé <code>DESIGN.md</code>{" "}
              et vos primitives UI dans <code>.routeloom/design/tokens.toml</code>.
            </p>
          </InfoNote>
        </div>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-6xl space-y-6 p-6">
      {tabBar}
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
              Design System &amp; Tokens
            </h1>
            <Chip tone="brand" mono className="tabular-nums px-2 py-0.5 text-[10px]">
              {tokens.length} tokens
            </Chip>
            <Chip tone="neutral" mono className="tabular-nums px-2 py-0.5 text-[10px]">
              {components.length} primitives
            </Chip>
          </div>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Source canonique : <code>.routeloom/design/tokens.toml</code> · {design.source_files.length}{" "}
            fichier(s) source analysé(s)
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="xs"
            onClick={() => void handleCopyMarkdown()}
          >
            {copiedAll ? (
              <Check className="h-3.5 w-3.5" aria-hidden="true" />
            ) : (
              <Copy className="h-3.5 w-3.5" aria-hidden="true" />
            )}
            <span>{copiedAll ? "Copié !" : "Copier tokens (Markdown)"}</span>
          </Button>
          <Button
            variant="primary"
            size="xs"
            disabled={scanning}
            onClick={() => void handleRescan()}
          >
            <RefreshCw className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`} aria-hidden="true" />
            <span>{scanning ? "Scan..." : "Rescanner"}</span>
          </Button>
        </div>
      </div>

      {design.theme_summary && (
        <section className="at-card space-y-2 rounded-[14px] p-4">
          <h2
            className="text-[11px] font-semibold uppercase tracking-[0.06em]"
            style={{ color: "var(--text-low)" }}
          >
            Direction artistique (DESIGN.md)
          </h2>
          <pre
            className="whitespace-pre-wrap font-sans text-xs leading-relaxed"
            style={{ color: "var(--text-high)" }}
          >
            {design.theme_summary}
          </pre>
        </section>
      )}

      <div className="flex flex-wrap items-center justify-between gap-2">
        <div role="group" aria-label="Filtrer par catégorie de token" className="flex flex-wrap gap-1.5">
          {CATEGORY_OPTIONS.map((opt) => {
            const count = opt.key === "all" ? tokens.length : (countsByCategory.get(opt.key) ?? 0);
            if (opt.key !== "all" && count === 0) {
              return null;
            }
            const active = category === opt.key;
            return (
              <button
                key={opt.key}
                type="button"
                aria-pressed={active}
                onClick={() => setCategory(opt.key)}
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-[8px] border px-2.5 py-1 text-[11px] font-medium transition-colors"
                style={{
                  backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)",
                  borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                  color: active ? "var(--brand-text)" : "var(--text-med)",
                }}
              >
                <span>{opt.label}</span>
                <span className="tabular-nums font-mono-code text-[10px] opacity-80">{count}</span>
              </button>
            );
          })}
        </div>

        <div className="relative w-64">
          <Search
            className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2"
            style={{ color: "var(--text-low)" }}
            aria-hidden="true"
          />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Rechercher un token…"
            aria-label="Rechercher un token"
            className="at-input w-full py-1.5 pl-8 pr-2.5 text-xs"
          />
        </div>
      </div>

      {colorSwatches.length > 0 && (
        <section className="space-y-2.5">
          <h2
            className="text-[11px] font-semibold uppercase tracking-[0.06em]"
            style={{ color: "var(--text-low)" }}
          >
            Nuancier ({colorSwatches.length})
          </h2>
          <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-6">
            {colorSwatches.map((swatch) => (
              <button
                key={swatch.name}
                type="button"
                onClick={() => void handleCopyToken(swatch)}
                className="at-card group flex cursor-pointer flex-col overflow-hidden rounded-[12px] p-2 text-left transition-colors hover:border-[var(--brand-border)]"
                title={`Copier var(${swatch.name})`}
              >
                <span
                  className="mb-2 block h-10 w-full rounded-[8px] border"
                  style={{
                    backgroundColor: swatch.value,
                    borderColor: "var(--outline-low)",
                  }}
                  aria-hidden="true"
                />
                <code
                  className="font-mono-code truncate text-[10px] font-semibold"
                  style={{ color: "var(--text-high)" }}
                >
                  {swatch.name}
                </code>
                <span className="truncate text-[10px]" style={{ color: "var(--text-low)" }}>
                  {copiedToken === swatch.name ? "Copié !" : swatch.value}
                </span>
              </button>
            ))}
          </div>
        </section>
      )}

      <section className="at-card overflow-hidden rounded-[14px]">
        <div className="overflow-x-auto">
          <table className="w-full border-collapse text-left text-xs">
            <thead>
              <tr
                className="border-b text-[10px] uppercase tracking-[0.06em]"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-low)",
                }}
              >
                <th className="px-3.5 py-2 font-semibold">Token</th>
                <th className="px-3.5 py-2 font-semibold">Valeur</th>
                <th className="px-3.5 py-2 font-semibold">Catégorie</th>
                <th className="px-3.5 py-2 font-semibold">Source</th>
                <th className="px-3.5 py-2 text-right font-semibold">Copier</th>
              </tr>
            </thead>
            <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
              {filteredTokens.slice(0, 120).map((token) => (
                <tr key={token.name} style={{ borderColor: "var(--outline-low)" }}>
                  <td className="px-3.5 py-2">
                    <code className="font-mono-code text-[11px] font-medium" style={{ color: "var(--text-high)" }}>
                      {token.name}
                    </code>
                  </td>
                  <td className="px-3.5 py-2">
                    <div className="flex items-center gap-2">
                      {token.category === "color" && isSafeColorSwatch(token.value) && (
                        <span
                          className="h-3.5 w-3.5 shrink-0 rounded-[4px] border"
                          style={{
                            backgroundColor: token.value,
                            borderColor: "var(--outline-med)",
                          }}
                          aria-hidden="true"
                        />
                      )}
                      <code className="font-mono-code text-[11px]" style={{ color: "var(--text-med)" }}>
                        {token.value}
                      </code>
                    </div>
                  </td>
                  <td className="px-3.5 py-2">
                    <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
                      {token.category}
                    </Chip>
                  </td>
                  <td className="px-3.5 py-2">
                    <code className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
                      {token.source_file}
                    </code>
                  </td>
                  <td className="px-3.5 py-2 text-right">
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => void handleCopyToken(token)}
                      aria-label={`Copier ${token.name}`}
                    >
                      {copiedToken === token.name ? (
                        <Check className="h-3 w-3" aria-hidden="true" />
                      ) : (
                        <Copy className="h-3 w-3" aria-hidden="true" />
                      )}
                    </Button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        {filteredTokens.length > 120 && (
          <div
            className="border-t px-3.5 py-2 text-[11px]"
            style={{ borderColor: "var(--outline-low)", color: "var(--text-low)" }}
          >
            Affichage des 120 premiers tokens sur {filteredTokens.length}. Affinez la recherche pour tout voir.
          </div>
        )}
      </section>

      {contrastChecks.length > 0 && (
        <section className="at-card rounded-[16px] p-4" data-testid="wcag-section">
          <div className="flex flex-wrap items-center justify-between gap-2 pb-3">
            <h2
              className="text-[11px] font-semibold uppercase tracking-[0.06em]"
              style={{ color: "var(--text-low)" }}
            >
              Contraste WCAG 2.1 ({contrastChecks.length} paires)
            </h2>
            <Chip
              tone={contrastChecks.some((c) => !c.aa_normal) ? "warning" : "success"}
              mono
              className="tabular-nums px-1.5 py-0 text-[10px]"
            >
              {contrastChecks.filter((c) => c.aa_normal).length}/{contrastChecks.length} AA normal
            </Chip>
          </div>
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
            {contrastChecks.slice(0, 18).map((c) => (
              <div
                key={`${c.fg_token}:${c.bg_token}`}
                className="flex items-center justify-between gap-2 rounded-[10px] border p-2.5"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: c.aa_normal ? "var(--outline-low)" : "var(--warning-border)",
                }}
              >
                <div className="flex min-w-0 items-center gap-2">
                  <div
                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px] border text-[11px] font-bold"
                    style={{
                      backgroundColor: c.bg_value,
                      color: c.fg_value,
                      borderColor: "var(--outline-med)",
                    }}
                    aria-hidden="true"
                  >
                    Aa
                  </div>
                  <div className="min-w-0">
                    <div className="truncate font-mono-code text-[10px] font-semibold">
                      {c.fg_token}
                    </div>
                    <div
                      className="truncate font-mono-code text-[9px]"
                      style={{ color: "var(--text-low)" }}
                    >
                      sur {c.bg_token}
                    </div>
                  </div>
                </div>
                <div className="flex shrink-0 flex-col items-end gap-0.5">
                  <span className="font-mono-code tabular-nums text-[11px] font-semibold">
                    {(c.ratio_x100 / 100).toFixed(2)}:1
                  </span>
                  <Chip
                    tone={c.aaa_normal ? "success" : c.aa_normal ? "info" : "warning"}
                    mono
                    className="px-1 py-0 text-[9px]"
                  >
                    {c.aaa_normal ? "AAA" : c.aa_normal ? "AA" : c.aa_large ? "AA+" : "Fail"}
                  </Chip>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {components.length > 0 && (
        <section className="space-y-2.5">
          <h2
            className="text-[11px] font-semibold uppercase tracking-[0.06em]"
            style={{ color: "var(--text-low)" }}
          >
            Primitives UI détectées ({components.length})
          </h2>
          <div className="flex flex-wrap gap-1.5">
            {components.map((comp) => (
              <span key={comp.name} title={comp.source_file}>
                <Chip tone="neutral" mono className="px-2 py-1 text-[11px]">
                  {comp.name}
                </Chip>
              </span>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
