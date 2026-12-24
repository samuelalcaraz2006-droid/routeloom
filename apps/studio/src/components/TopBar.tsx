import { ClipboardCopy, Inbox, ScanSearch, Search } from "lucide-react";
import type { GuidanceProfile } from "../generated";
import { useStudioStore } from "../store/useStudioStore";
import { ACTIVE_TAB_LABELS } from "./SidebarNav";
import { Button, Chip, Kbd, ThemeToggle } from "./ui";

const GUIDANCE_OPTIONS: Array<{ value: GuidanceProfile; label: string; title: string }> = [
  {
    value: "guided",
    label: "Guidé",
    title: "Explications complètes et garde-fous socratiques avant actions sensibles",
  },
  {
    value: "standard",
    label: "Standard",
    title: "Aides contextuelles repliées et confirmations rapides",
  },
  {
    value: "expert",
    label: "Expert",
    title: "Mode silencieux sans friction ni cartes pédagogiques",
  },
];

export function TopBar() {
  const activeTab = useStudioStore((s) => s.activeTab);
  const proposals = useStudioStore((s) => s.proposals);
  const proposalsOpen = useStudioStore((s) => s.proposalsOpen);
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const setGuidanceProfile = useStudioStore((s) => s.setGuidanceProfile);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const setCommandPaletteOpen = useStudioStore((s) => s.setCommandPaletteOpen);
  const setScanModalOpen = useStudioStore((s) => s.setScanModalOpen);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);
  const selectedId = useStudioStore((s) => s.selectedId);

  const pendingCount = proposals.filter((p) => p.state === "pending").length;

  return (
    <header
      className="flex h-13 shrink-0 items-center justify-between gap-3 border-b px-3"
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

        <span
          className="h-4 w-px shrink-0"
          style={{ backgroundColor: "var(--outline-med)" }}
          aria-hidden="true"
        />

        <h1 className="m-0 truncate text-xs font-medium" style={{ color: "var(--text-med)" }}>
          {ACTIVE_TAB_LABELS[activeTab]}
        </h1>
      </div>

      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        <div
          role="group"
          aria-label="Profil d'accompagnement"
          className="at-switcher shrink-0 p-[2px]"
        >
          {GUIDANCE_OPTIONS.map((opt) => {
            const active = guidanceProfile === opt.value;
            return (
              <button
                key={opt.value}
                type="button"
                aria-pressed={active}
                title={opt.title}
                onClick={() => void setGuidanceProfile(opt.value)}
                className="at-switcher-item min-h-[1.5rem] px-2 text-[11px] leading-none max-sm:min-h-[44px] max-sm:min-w-[44px]"
              >
                {opt.label}
              </button>
            );
          })}
        </div>

        <Button
          variant="secondary"
          size="xs"
          onClick={() => setScanModalOpen(true)}
          aria-label="Scanner le code"
          title="Prévisualiser et appliquer le scan du dépôt"
        >
          <ScanSearch className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
          <span className="hidden md:inline">Scanner</span>
        </Button>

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
          <span className="hidden lg:inline">Propositions</span>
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
          aria-label="Ouvrir la palette de commandes ⌘ K"
          title="Ouvrir la palette de commandes (⌘K)"
          className="gap-1.5"
        >
          <Search className="h-3.5 w-3.5" style={{ color: "var(--text-med)" }} aria-hidden="true" />
          <span className="hidden items-center gap-0.5 sm:inline-flex" aria-hidden="true">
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
