import { ClipboardCopy, Command, Inbox } from "lucide-react";
import { useStudioStore } from "../store/useStudioStore";

export function TopBar() {
  const activeTab = useStudioStore((s) => s.activeTab);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const proposals = useStudioStore((s) => s.proposals);
  const proposalsOpen = useStudioStore((s) => s.proposalsOpen);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const setCommandPaletteOpen = useStudioStore((s) => s.setCommandPaletteOpen);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);
  const selectedId = useStudioStore((s) => s.selectedId);

  const pendingCount = proposals.filter((p) => p.state === "pending").length;

  return (
    <header
      className="flex h-11 shrink-0 items-center justify-between border-b px-4"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div className="flex items-center gap-5">
        <span className="text-sm font-semibold tracking-tight">RouteLoom</span>
        <nav aria-label="Vues principales" className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => setActiveTab("decisions")}
            aria-pressed={activeTab === "decisions"}
            className="min-h-7 rounded-md px-2.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor:
                activeTab === "decisions" ? "var(--bg-canvas)" : "transparent",
              color:
                activeTab === "decisions"
                  ? "var(--text-primary)"
                  : "var(--text-secondary)",
            }}
          >
            Décisions
          </button>
          <button
            type="button"
            onClick={() => setActiveTab("canvas")}
            aria-pressed={activeTab === "canvas"}
            className="min-h-7 rounded-md px-2.5 text-xs font-medium transition-colors"
            style={{
              backgroundColor:
                activeTab === "canvas" ? "var(--bg-canvas)" : "transparent",
              color:
                activeTab === "canvas"
                  ? "var(--text-primary)"
                  : "var(--text-secondary)",
            }}
          >
            Canvas
          </button>
        </nav>
      </div>

      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={() => setProposalsOpen(!proposalsOpen)}
          aria-pressed={proposalsOpen}
          className="inline-flex min-h-7 items-center gap-1.5 rounded-md border px-2.5 text-xs font-medium"
          style={{
            borderColor:
              pendingCount > 0 ? "var(--accent-indigo)" : "var(--border-subtle)",
            color:
              pendingCount > 0 ? "var(--accent-indigo)" : "var(--text-secondary)",
            backgroundColor: proposalsOpen ? "var(--bg-canvas)" : "transparent",
          }}
        >
          <Inbox className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Propositions</span>
          <span
            className="font-mono-code rounded px-1 text-[11px]"
            style={{ backgroundColor: "var(--bg-canvas)" }}
          >
            {pendingCount}
          </span>
        </button>

        <button
          type="button"
          onClick={() => void copyContextPack(selectedId)}
          className="inline-flex min-h-7 items-center gap-1.5 rounded-md border px-2.5 text-xs font-medium"
          style={{
            borderColor: "var(--border-subtle)",
            color: "var(--text-primary)",
          }}
        >
          <ClipboardCopy className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Copier Pack</span>
        </button>

        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          aria-label="Ouvrir la palette de commandes"
          className="inline-flex min-h-7 items-center gap-1 rounded-md border px-2 text-xs font-medium"
          style={{
            borderColor: "var(--border-subtle)",
            color: "var(--text-secondary)",
          }}
        >
          <Command className="h-3.5 w-3.5" aria-hidden="true" />
          <span className="font-mono-code">K</span>
        </button>
      </div>
    </header>
  );
}
