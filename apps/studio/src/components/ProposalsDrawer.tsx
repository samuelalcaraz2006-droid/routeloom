import { useEffect, useState } from "react";
import { Check, Eye, GitPullRequestArrow, X } from "lucide-react";
import { useStudioStore } from "../store/useStudioStore";

export function ProposalsDrawer() {
  const proposalsOpen = useStudioStore((s) => s.proposalsOpen);
  const proposals = useStudioStore((s) => s.proposals);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const acceptProposal = useStudioStore((s) => s.acceptProposal);
  const rejectProposal = useStudioStore((s) => s.rejectProposal);
  const stageProposal = useStudioStore((s) => s.stageProposal);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const pending = proposals.filter((p) => p.state === "pending");
  const [focusedIndex, setFocusedIndex] = useState(0);
  const active = pending[focusedIndex] ?? pending[0] ?? null;

  useEffect(() => {
    if (!proposalsOpen || !active) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) {
        return;
      }
      const key = e.key.toLowerCase();
      if (key === "a") {
        e.preventDefault();
        void acceptProposal(active.id);
      } else if (key === "r") {
        e.preventDefault();
        void rejectProposal(active.id);
      } else if (key === "e") {
        e.preventDefault();
        const refId = active.target_ref.surface_id ?? active.target_ref.decision_id;
        if (refId) {
          setActiveTab(active.target_ref.surface_id ? "canvas" : "decisions");
          selectEntity(refId, true);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [proposalsOpen, active, acceptProposal, rejectProposal, selectEntity, setActiveTab]);

  if (!proposalsOpen) {
    return null;
  }

  return (
    <aside
      aria-label="File des propositions IA"
      className="flex h-full w-96 shrink-0 flex-col border-l"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-subtle)",
      }}
    >
      <div
        className="flex h-11 shrink-0 items-center justify-between border-b px-4"
        style={{ borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-2">
          <span className="text-xs font-semibold">Propositions ({pending.length})</span>
          <span className="font-mono-code text-[10px]" style={{ color: "var(--text-secondary)" }}>
            A · E · R
          </span>
        </div>
        <button
          type="button"
          onClick={() => setProposalsOpen(false)}
          aria-label="Fermer la file des propositions"
          className="inline-flex h-7 w-7 items-center justify-center rounded-md"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      <div className="flex-1 space-y-3 overflow-y-auto p-4">
        {pending.length === 0 ? (
          <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Aucune proposition en attente. Les suggestions émises par vos agents MCP
            apparaîtront ici sans perturber votre travail.
          </p>
        ) : (
          pending.map((prop, idx) => (
            <article
              key={prop.id}
              onClick={() => setFocusedIndex(idx)}
              className="rounded-lg border p-3 text-xs"
              style={{
                backgroundColor: "var(--bg-canvas)",
                borderColor:
                  active?.id === prop.id ? "var(--accent-indigo)" : "var(--border-subtle)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className="font-mono-code text-[10px] font-medium"
                  style={{ color: "var(--accent-indigo)" }}
                >
                  {prop.lens} · {prop.kind}
                </span>
                <span className="text-[10px]" style={{ color: "var(--text-secondary)" }}>
                  {prop.origin}
                </span>
              </div>
              <h2 className="mt-1.5 text-sm font-medium">{prop.title}</h2>
              <p className="mt-1 leading-relaxed" style={{ color: "var(--text-secondary)" }}>
                {prop.rationale}
              </p>
              <div className="mt-3 flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void acceptProposal(prop.id)}
                  className="inline-flex min-h-7 items-center gap-1 rounded-md px-2.5 text-[11px] font-medium text-white"
                  style={{ backgroundColor: "var(--accent-sage)" }}
                >
                  <Check className="h-3 w-3" aria-hidden="true" />
                  <span>Accepter (A)</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const refId = prop.target_ref.surface_id ?? prop.target_ref.decision_id;
                    if (refId) {
                      setActiveTab(prop.target_ref.surface_id ? "canvas" : "decisions");
                      selectEntity(refId, true);
                    }
                  }}
                  className="inline-flex min-h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <Eye className="h-3 w-3" aria-hidden="true" />
                  <span>Inspecter (E)</span>
                </button>
                <button
                  type="button"
                  onClick={() => void rejectProposal(prop.id)}
                  className="inline-flex min-h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <span>Rejeter (R)</span>
                </button>
                {prop.origin === "local" && (
                  <button
                    type="button"
                    onClick={() => void stageProposal(prop.id)}
                    className="inline-flex min-h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <GitPullRequestArrow className="h-3 w-3" aria-hidden="true" />
                    <span>Promouvoir PR</span>
                  </button>
                )}
              </div>
            </article>
          ))
        )}
      </div>
    </aside>
  );
}
