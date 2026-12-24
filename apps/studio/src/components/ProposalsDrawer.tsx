import { useCallback, useEffect, useState } from "react";
import { Check, CheckCheck, Eye, GitPullRequestArrow, Info, X } from "lucide-react";
import { archetypeLabel } from "../data/wireframeCatalog";
import type { ProposalPatch, Surface } from "../generated";
import type { ProposalListItem } from "../api/client";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, Kbd, SocraticGuardDialog } from "./ui";

function isSensitiveProposal(prop: ProposalListItem): boolean {
  return (
    prop.lens === "security" ||
    prop.kind === "persona_draft" ||
    prop.patch.op === "create_persona"
  );
}

function ProposalPatchPreview({
  patch,
  surfaces,
}: {
  patch: ProposalPatch;
  surfaces: Surface[];
}) {
  if (patch.op === "create_persona") {
    return (
      <div
        className="mt-2.5 space-y-1.5 rounded-[10px] border p-2.5 text-[11px]"
        style={{ backgroundColor: "var(--surface-s2)", borderColor: "var(--outline-low)" }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip tone="brand" className="px-1.5 py-0 text-[10px]">
            Nouveau persona
          </Chip>
          <span className="font-semibold" style={{ color: "var(--text-high)" }}>
            {patch.name}
          </span>
        </div>
        <div className="flex flex-wrap gap-x-3 gap-y-0.5" style={{ color: "var(--text-med)" }}>
          <span>
            Rôle : <code className="font-mono-code">{patch.role}</code>
          </span>
          {patch.plan && (
            <span>
              Plan : <code className="font-mono-code">{patch.plan}</code>
            </span>
          )}
        </div>
        {patch.context && (
          <p className="leading-snug" style={{ color: "var(--text-med)" }}>
            {patch.context}
          </p>
        )}
      </div>
    );
  }

  if (patch.op === "create_business_rule") {
    return (
      <div
        className="mt-2.5 space-y-1.5 rounded-[10px] border p-2.5 text-[11px]"
        style={{ backgroundColor: "var(--surface-s2)", borderColor: "var(--outline-low)" }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
            {patch.code}
          </Chip>
          <Chip
            tone={
              patch.severity === "must"
                ? "danger"
                : patch.severity === "should"
                  ? "warning"
                  : "info"
            }
            className="px-1.5 py-0 text-[10px]"
          >
            {patch.severity.toUpperCase()}
          </Chip>
          <span className="font-semibold" style={{ color: "var(--text-high)" }}>
            {patch.title}
          </span>
        </div>
        <p className="leading-snug" style={{ color: "var(--text-med)" }}>
          {patch.statement}
        </p>
        {(patch.object_id || patch.surface_ids.length > 0) && (
          <div className="tabular-nums" style={{ color: "var(--text-low)" }}>
            {patch.object_id ? "1 objet lié" : ""}
            {patch.object_id && patch.surface_ids.length > 0 ? " · " : ""}
            {patch.surface_ids.length > 0
              ? `${patch.surface_ids.length} surface${patch.surface_ids.length > 1 ? "s" : ""} liée${patch.surface_ids.length > 1 ? "s" : ""}`
              : ""}
          </div>
        )}
      </div>
    );
  }

  if (patch.op === "create_scenario") {
    return (
      <div
        className="mt-2.5 space-y-1.5 rounded-[10px] border p-2.5 text-[11px]"
        style={{ backgroundColor: "var(--surface-s2)", borderColor: "var(--outline-low)" }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
            {patch.code}
          </Chip>
          <span className="font-semibold" style={{ color: "var(--text-high)" }}>
            {patch.title}
          </span>
          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
            {patch.steps.length} étape{patch.steps.length > 1 ? "s" : ""}
          </Chip>
        </div>
        {patch.goal && (
          <p className="leading-snug" style={{ color: "var(--text-med)" }}>
            {patch.goal}
          </p>
        )}
      </div>
    );
  }

  if (patch.op === "update_wireframe") {
    const p1Count = patch.blocks.filter((b) => b.priority === "P1").length;
    const p2Count = patch.blocks.filter((b) => b.priority === "P2").length;
    const p3Count = patch.blocks.filter((b) => b.priority === "P3").length;
    const targetSurface = surfaces.find((s) => s.id === patch.surface_id);
    const previewBlocks = patch.blocks.slice(0, 8);
    const remainingCount = Math.max(0, patch.blocks.length - previewBlocks.length);
    return (
      <div
        className="mt-2.5 space-y-2 rounded-[10px] border p-2.5 text-[11px]"
        style={{ backgroundColor: "var(--surface-s2)", borderColor: "var(--outline-low)" }}
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <Chip tone="brand" className="px-1.5 py-0 text-[10px]">
            Wireframe IA
          </Chip>
          {patch.archetype && (
            <Chip tone="info" className="px-1.5 py-0 text-[10px]">
              {archetypeLabel(patch.archetype)}
            </Chip>
          )}
          {targetSurface && (
            <span className="truncate font-semibold" style={{ color: "var(--text-high)" }}>
              {targetSurface.title}
            </span>
          )}
        </div>
        <div className="flex flex-wrap items-center gap-1.5 tabular-nums">
          <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
            P1 {p1Count}
          </Chip>
          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
            P2 {p2Count}
          </Chip>
          <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
            P3 {p3Count}
          </Chip>
        </div>
        {previewBlocks.length > 0 && (
          <ul className="space-y-0.5" style={{ color: "var(--text-med)" }}>
            {previewBlocks.map((block, i) => (
              <li key={`${block.block_type}-${i}`} className="flex items-center gap-1.5">
                <code className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>
                  {block.priority}
                </code>
                <span className="truncate">{block.label}</span>
              </li>
            ))}
            {remainingCount > 0 && (
              <li className="text-[10px]" style={{ color: "var(--text-low)" }}>
                +{remainingCount} autre{remainingCount > 1 ? "s" : ""} bloc
                {remainingCount > 1 ? "s" : ""}
              </li>
            )}
          </ul>
        )}
      </div>
    );
  }

  return null;
}

export function ProposalsDrawer() {
  const proposalsOpen = useStudioStore((s) => s.proposalsOpen);
  const proposals = useStudioStore((s) => s.proposals);
  const surfaces = useStudioStore((s) => s.surfaces);
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const acceptProposal = useStudioStore((s) => s.acceptProposal);
  const acceptAllPersonaDrafts = useStudioStore((s) => s.acceptAllPersonaDrafts);
  const rejectProposal = useStudioStore((s) => s.rejectProposal);
  const stageProposal = useStudioStore((s) => s.stageProposal);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const pending = proposals.filter((p) => p.state === "pending");
  const pendingPersonaDrafts = pending.filter((p) => p.kind === "persona_draft");
  const [focusedIndex, setFocusedIndex] = useState(0);
  const [acceptingAll, setAcceptingAll] = useState(false);
  const [pendingReject, setPendingReject] = useState<ProposalListItem | null>(null);
  const active = pending[focusedIndex] ?? pending[0] ?? null;

  const requestReject = useCallback(
    (prop: ProposalListItem) => {
      if (isSensitiveProposal(prop) && guidanceProfile !== "expert") {
        setPendingReject(prop);
        return;
      }
      void rejectProposal(prop.id);
    },
    [guidanceProfile, rejectProposal],
  );

  useEffect(() => {
    if (!proposalsOpen || !active || pendingReject !== null) {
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
        requestReject(active);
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
  }, [
    proposalsOpen,
    active,
    pendingReject,
    acceptProposal,
    requestReject,
    selectEntity,
    setActiveTab,
  ]);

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
        {pendingPersonaDrafts.length >= 2 && (
          <Button
            variant="success"
            size="xs"
            disabled={acceptingAll}
            onClick={() => {
              setAcceptingAll(true);
              void acceptAllPersonaDrafts().finally(() => setAcceptingAll(false));
            }}
            className="w-full justify-center"
          >
            <CheckCheck className="h-3.5 w-3.5" aria-hidden="true" />
            <span>
              {acceptingAll
                ? "Acceptation en cours..."
                : `Tout accepter (rôles détectés · ${pendingPersonaDrafts.length})`}
            </span>
          </Button>
        )}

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
                <ProposalPatchPreview patch={prop.patch} surfaces={surfaces} />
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
                    onClick={() => requestReject(prop)}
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

      <SocraticGuardDialog
        open={pendingReject !== null}
        title={
          pendingReject?.lens === "security"
            ? "Rejeter une proposition de sécurité ?"
            : "Rejeter ce persona détecté ?"
        }
        question={
          pendingReject?.lens === "security"
            ? "Si vous rejetez cette proposition de sécurité, quelle protection garantit qu'un utilisateur non autorisé ne pourra pas accéder à cette donnée ou route ?"
            : "En rejetant ce persona, comment vérifierez-vous que ses droits d'accès et ses états « accès refusé » restent couverts sur les écrans concernés ?"
        }
        consequence={
          pendingReject ? `Proposition concernée : « ${pendingReject.title} ».` : undefined
        }
        confirmLabel="Rejeter quand même"
        cancelLabel="Conserver"
        confirmVariant="warning"
        bypassKey={
          pendingReject?.lens === "security"
            ? "reject-security-proposal"
            : "reject-persona-proposal"
        }
        onConfirm={() => {
          const target = pendingReject;
          setPendingReject(null);
          if (target) {
            void rejectProposal(target.id);
          }
        }}
        onCancel={() => setPendingReject(null)}
      />
    </aside>
  );
}
