import { ClipboardCopy, Inbox, Search } from "lucide-react";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, Kbd, ThemeToggle } from "./ui";

export function TopBar() {
  const activeTab = useStudioStore((s) => s.activeTab);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const scenarios = useStudioStore((s) => s.scenarios);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const design = useStudioStore((s) => s.design);
  const diagnostics = useStudioStore((s) => s.diagnostics);
  const proposals = useStudioStore((s) => s.proposals);
  const proposalsOpen = useStudioStore((s) => s.proposalsOpen);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const setCommandPaletteOpen = useStudioStore((s) => s.setCommandPaletteOpen);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);
  const selectedId = useStudioStore((s) => s.selectedId);

  const pendingCount = proposals.filter((p) => p.state === "pending").length;
  const scenarioWarningCount =
    diagnostics?.items.filter((i) => i.code.startsWith("scenario_") && i.severity === "warning")
      .length ?? 0;
  const securityWarningCount =
    diagnostics?.items.filter(
      (i) =>
        i.code === "rls_ui_asymmetry" ||
        i.code === "object_missing_rls" ||
        i.code === "rule_unbound",
    ).length ?? 0;
  const staleTicketCount =
    diagnostics?.items.filter((i) => i.code === "stale_tracker_ticket").length ?? 0;
  const missingCount = surfaces.reduce((acc, s) => {
    const states = s.states;
    return (
      acc +
      (states.normal === "missing" ? 1 : 0) +
      (states.empty === "missing" ? 1 : 0) +
      (states.loading === "missing" ? 1 : 0) +
      (states.error === "missing" ? 1 : 0) +
      (states.unauthorized === "missing" ? 1 : 0)
    );
  }, 0);

  return (
    <header
      className="flex h-13 shrink-0 items-center justify-between gap-2.5 border-b px-3"
      style={{
        backgroundColor: "var(--surface-s0)",
        borderColor: "var(--outline-med)",
      }}
    >
      <div className="flex min-w-0 items-center gap-3">
        <div className="flex shrink-0 items-center gap-2">
          <span className="at-brand-mark" aria-hidden="true">
            <svg width="15" height="15" viewBox="0 0 16 16" fill="none">
              <path
                d="M3 4.5H7.5C8.88 4.5 10 5.62 10 7V9C10 10.38 11.12 11.5 12.5 11.5H13"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinecap="round"
              />
              <circle cx="3" cy="4.5" r="1.5" fill="currentColor" />
              <circle cx="13" cy="11.5" r="1.5" fill="currentColor" />
              <circle cx="3" cy="11.5" r="1.5" fill="currentColor" fillOpacity="0.55" />
            </svg>
          </span>
          <span
            className="font-display text-[15px] font-semibold tracking-[-0.02em]"
            style={{ color: "var(--text-high)" }}
          >
            RouteLoom
          </span>
        </div>

        <nav aria-label="Vues principales" className="at-switcher min-w-0 shrink overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          <button
            type="button"
            onClick={() => setActiveTab("decisions")}
            aria-pressed={activeTab === "decisions"}
            className="at-switcher-item"
          >
            <span>Décisions</span>
            <span
              className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
              style={{
                backgroundColor:
                  activeTab === "decisions" ? "var(--surface-s2)" : "transparent",
                color: "var(--text-med)",
              }}
            >
              {decisions.length}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("canvas")}
            aria-pressed={activeTab === "canvas"}
            className="at-switcher-item"
          >
            <span>Canvas</span>
            <span
              className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
              style={{
                backgroundColor:
                  activeTab === "canvas" ? "var(--surface-s2)" : "transparent",
                color: "var(--text-med)",
              }}
            >
              {surfaces.length}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("matrix")}
            aria-pressed={activeTab === "matrix"}
            className="at-switcher-item"
          >
            <span>Matrice</span>
            {missingCount > 0 && (
              <span
                className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
                style={{
                  backgroundColor: "var(--warning-tint)",
                  color: "var(--warning-text)",
                }}
              >
                {missingCount}
              </span>
            )}
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("wireframe")}
            aria-pressed={activeTab === "wireframe"}
            className="at-switcher-item"
          >
            <span>Wireframe</span>
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("scenarios")}
            aria-pressed={activeTab === "scenarios"}
            className="at-switcher-item"
          >
            <span>Parcours</span>
            <span
              className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
              style={{
                backgroundColor:
                  scenarioWarningCount > 0
                    ? "var(--warning-tint)"
                    : activeTab === "scenarios"
                      ? "var(--surface-s2)"
                      : "transparent",
                color: scenarioWarningCount > 0 ? "var(--warning-text)" : "var(--text-med)",
              }}
            >
              {scenarios.length}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("rules")}
            aria-pressed={activeTab === "rules"}
            className="at-switcher-item whitespace-nowrap"
            title="Règles métier & RLS"
          >
            <span>Règles</span>
            <span
              className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
              style={{
                backgroundColor:
                  securityWarningCount > 0
                    ? "var(--warning-tint)"
                    : activeTab === "rules"
                      ? "var(--surface-s2)"
                      : "transparent",
                color: securityWarningCount > 0 ? "var(--warning-text)" : "var(--text-med)",
              }}
            >
              {rules.length + objects.length}
            </span>
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("specs")}
            aria-pressed={activeTab === "specs"}
            className="at-switcher-item whitespace-nowrap"
            title="Specs, Roadmap & Linear"
          >
            <span>Specs</span>
            {staleTicketCount > 0 && (
              <span
                className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
                style={{
                  backgroundColor: "var(--warning-tint)",
                  color: "var(--warning-text)",
                }}
              >
                {staleTicketCount}
              </span>
            )}
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("design")}
            aria-pressed={activeTab === "design"}
            className="at-switcher-item whitespace-nowrap"
            title="Design System & Tokens"
          >
            <span>Design</span>
            {(design?.tokens.length ?? 0) > 0 && (
              <span
                className="tabular-nums font-mono-code rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
                style={{
                  backgroundColor:
                    activeTab === "design" ? "var(--surface-s2)" : "transparent",
                  color: "var(--text-med)",
                }}
              >
                {design?.tokens.length}
              </span>
            )}
          </button>
        </nav>
      </div>

      <div className="flex items-center gap-2">
        <Button
          variant="secondary"
          size="xs"
          onClick={() => setProposalsOpen(!proposalsOpen)}
          aria-pressed={proposalsOpen}
          style={{
            borderColor: proposalsOpen
              ? "var(--p-brand-500)"
              : pendingCount > 0
                ? "var(--brand-border)"
                : "var(--outline-med)",
            backgroundColor: proposalsOpen ? "var(--brand-tint)" : undefined,
          }}
        >
          <Inbox
            className="h-3.5 w-3.5"
            style={{ color: pendingCount > 0 ? "var(--brand-text)" : "var(--text-med)" }}
            aria-hidden="true"
          />
          <span className="hidden xl:inline">Propositions</span>
          <Chip
            tone={pendingCount > 0 ? "brand" : "neutral"}
            mono
            className="tabular-nums px-1.5 py-0 text-[10px]"
          >
            {pendingCount}
          </Chip>
        </Button>

        <Button
          variant="secondary"
          size="xs"
          onClick={() => void copyContextPack(selectedId)}
          aria-label="Copier Pack"
          title="Copier le Pack de contexte"
        >
          <ClipboardCopy className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
          <span className="hidden xl:inline">Copier Pack</span>
        </Button>

        <Button
          variant="secondary"
          size="xs"
          onClick={() => setCommandPaletteOpen(true)}
          aria-label="Ouvrir la palette de commandes"
          className="gap-1.5"
        >
          <Search className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
          <span className="hidden items-center gap-0.5 sm:inline-flex">
            <Kbd>⌘</Kbd>
            <Kbd>K</Kbd>
          </span>
        </Button>

        <div className="mx-0.5 h-5 w-px" style={{ backgroundColor: "var(--outline-med)" }} aria-hidden="true" />

        <ThemeToggle />
      </div>
    </header>
  );
}
