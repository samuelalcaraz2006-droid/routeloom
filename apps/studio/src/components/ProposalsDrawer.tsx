import { useEffect, useState } from "react";
import { Check, Eye, GitPullRequestArrow, Info, X } from "lucide-react";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, Kbd } from "./ui";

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
        backgroundColor: "var(--surface-s0)",
        borderColor: "var(--outline-med)",
        boxShadow: "var(--shadow-e3)",
      }}
    >
      <div
        className="flex h-13 shrink-0 items-center justify-between border-b px-4"
        style={{ borderColor: "var(--outline-low)" }}
      >
        <div className="flex items-center gap-2.5">
          <span className="font-display text-xs font-semibold">
            Propositions ({pending.length})
          </span>
          <span className="inline-flex items-center gap-1" aria-hidden="true">
            <Kbd>A</Kbd>
            <Kbd>E</Kbd>
            <Kbd>R</Kbd>
          </span>
        </div>
        <Button
          variant="ghost"
          size="xs"
          onClick={() => setProposalsOpen(false)}
          aria-label="Fermer la file des propositions"
          className="h-8 w-8 p-0"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </Button>
      </div>

      <div className="flex-1 space-y-3 overflow-y-auto p-4">
        {pending.length === 0 ? (
          <InfoNote
            tone="info"
            icon={<Info className="h-4 w-4" />}
            title="Aucune proposition en attente"
          >
            <p className="text-pretty text-xs leading-relaxed" style={{ color: "var(--text-med)" }}>
              Les suggestions émises par vos agents MCP apparaîtront ici sans perturber votre
              travail.
            </p>
          </InfoNote>
        ) : (
          pending.map((prop, idx) => {
            const isActive = active?.id === prop.id;
            return (
              <article
                key={prop.id}
                onClick={() => setFocusedIndex(idx)}
                className="rounded-[14px] border p-3.5 text-xs transition-shadow"
                style={{
                  backgroundColor: isActive ? "var(--surface-s0)" : "var(--surface-s1)",
                  borderColor: isActive ? "var(--p-brand-500)" : "var(--outline-med)",
                  boxShadow: isActive ? "var(--ring-primary), var(--shadow-e2)" : "var(--shadow-e1)",
                }}
              >
                <div className="flex items-center justify-between gap-2">
                  <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                    {prop.lens} · {prop.kind}
                  </Chip>
                  <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
                    {prop.origin}
                  </Chip>
                </div>
                <h2 className="mt-2.5 text-sm font-semibold" style={{ color: "var(--text-high)" }}>
                  {prop.title}
                </h2>
                <p
                  className="text-pretty mt-1 leading-relaxed"
                  style={{ color: "var(--text-med)" }}
                >
                  {prop.rationale}
                </p>
                <div className="mt-3.5 flex flex-wrap items-center gap-1.5">
                  <Button
                    variant="success"
                    size="xs"
                    onClick={() => void acceptProposal(prop.id)}
                  >
                    <Check className="h-3 w-3" aria-hidden="true" />
                    <span>Accepter (A)</span>
                  </Button>
                  <Button
                    variant="secondary"
                    size="xs"
                    onClick={() => {
                      const refId = prop.target_ref.surface_id ?? prop.target_ref.decision_id;
                      if (refId) {
                        setActiveTab(prop.target_ref.surface_id ? "canvas" : "decisions");
                        selectEntity(refId, true);
                      }
                    }}
                  >
                    <Eye className="h-3 w-3" aria-hidden="true" />
                    <span>Inspecter (E)</span>
                  </Button>
                  <Button
                    variant="ghost"
                    size="xs"
                    onClick={() => void rejectProposal(prop.id)}
                  >
                    <span>Rejeter (R)</span>
                  </Button>
                  {prop.origin === "local" && (
                    <Button
                      variant="secondary"
                      size="xs"
                      onClick={() => void stageProposal(prop.id)}
                    >
                      <GitPullRequestArrow className="h-3 w-3" aria-hidden="true" />
                      <span>Promouvoir PR</span>
                    </Button>
                  )}
                </div>
              </article>
            );
          })
        )}
      </div>
    </aside>
  );
}
