import { useCallback, useEffect, useState } from "react";
import { Check, CheckCheck, Eye, GitPullRequestArrow, Info, Scale, X } from "lucide-react";
import { archetypeLabel } from "../data/wireframeCatalog";
import type { ProposalPatch, Surface } from "../generated";
import { api, type ProposalListItem } from "../api/client";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, Kbd, SocraticGuardDialog } from "./ui";

function isSensitiveProposal(prop: ProposalListItem): boolean {
  return (
    prop.lens === "security" ||
    prop.kind === "persona_draft" ||
    prop.patch.op === "create_persona"
  );
}

type ProposalGovernanceTier = 0 | 1 | 2;

const TIER_META: Record<
  ProposalGovernanceTier,
  { label: string; shortLabel: string; tone: "success" | "info" | "warning" }
> = {
  0: { label: "Palier 0 · Preuve statique", shortLabel: "Palier 0", tone: "success" },
  1: { label: "Palier 1 · Regroupé", shortLabel: "Palier 1", tone: "info" },
  2: { label: "Palier 2 · Gate humaine", shortLabel: "Palier 2", tone: "warning" },
};

function classifyProposalTier(prop: ProposalListItem): ProposalGovernanceTier {
  if (
    isSensitiveProposal(prop) ||
    prop.patch.op === "create_decision" ||
    prop.patch.op === "create_business_rule" ||
    prop.patch.op === "create_scenario"
  ) {
    return 2;
  }
  const op = prop.patch.op as string;
  if (
    prop.author.toLowerCase().includes("scanner") ||
    op === "update_wireframe" ||
    op === "update_surface"
  ) {
    return 0;
  }
  return 1;
}

function proposalDedupKey(prop: ProposalListItem): string {
  return `${prop.patch.op}::${JSON.stringify(prop.target_ref)}::${prop.title.trim().toLowerCase()}`;
}

interface GroupedProposal {
  primary: ProposalListItem;
  duplicates: ProposalListItem[];
  tier: ProposalGovernanceTier;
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
  const refreshGraph = useStudioStore((s) => s.refreshGraph);
  const setToast = useStudioStore((s) => s.setToast);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const pending = proposals.filter((p) => p.state === "pending");
  const pendingPersonaDrafts = pending.filter((p) => p.kind === "persona_draft");
  const [tierFilter, setTierFilter] = useState<"all" | ProposalGovernanceTier>("all");
  const [acceptingTier0, setAcceptingTier0] = useState(false);

  const groupedPending: GroupedProposal[] = (() => {
    const groups = new Map<string, GroupedProposal>();
    for (const prop of pending) {
      const key = proposalDedupKey(prop);
      const existing = groups.get(key);
      if (existing) {
        existing.duplicates.push(prop);
      } else {
        groups.set(key, {
          primary: prop,
          duplicates: [],
          tier: classifyProposalTier(prop),
        });
      }
    }
    return Array.from(groups.values());
  })();

  const tierCounts: Record<ProposalGovernanceTier, number> = { 0: 0, 1: 0, 2: 0 };
  for (const g of groupedPending) {
    tierCounts[g.tier] += 1;
  }
  const tier0Primaries = groupedPending.filter((g) => g.tier === 0).map((g) => g.primary);
  const visibleGroups =
    tierFilter === "all" ? groupedPending : groupedPending.filter((g) => g.tier === tierFilter);

  const [focusedIndex, setFocusedIndex] = useState(0);
  const [acceptingAll, setAcceptingAll] = useState(false);
  const [pendingReject, setPendingReject] = useState<ProposalListItem | null>(null);
  const [duelOpen, setDuelOpen] = useState(false);
  const [duelSubmitting, setDuelSubmitting] = useState(false);
  const [duelError, setDuelError] = useState<string | null>(null);
  const [duelTitle, setDuelTitle] = useState("");
  const [duelCode, setDuelCode] = useState("");
  const [duelOptionATitle, setDuelOptionATitle] = useState("");
  const [duelOptionAStatement, setDuelOptionAStatement] = useState("");
  const [duelOptionBTitle, setDuelOptionBTitle] = useState("");
  const [duelOptionBStatement, setDuelOptionBStatement] = useState("");
  const [duelWinner, setDuelWinner] = useState<"a" | "b">("a");
  const [duelRationale, setDuelRationale] = useState("");
  const active = visibleGroups[focusedIndex]?.primary ?? visibleGroups[0]?.primary ?? null;

  async function handleAcceptAllTier0() {
    setAcceptingTier0(true);
    try {
      for (const prop of tier0Primaries) {
        await acceptProposal(prop.id);
      }
      setToast(`${tier0Primaries.length} proposition(s) Palier 0 acceptée(s).`);
    } finally {
      setAcceptingTier0(false);
    }
  }

  async function handleRejectDuplicates(duplicates: ProposalListItem[]) {
    for (const dup of duplicates) {
      await rejectProposal(dup.id, "Doublon dédupliqué");
    }
    setToast(`${duplicates.length} doublon(s) rejeté(s).`);
  }

  async function handleSubmitDuel(e: React.FormEvent) {
    e.preventDefault();
    if (
      !duelTitle.trim() ||
      !duelCode.trim() ||
      !duelOptionATitle.trim() ||
      !duelOptionAStatement.trim() ||
      !duelOptionBTitle.trim() ||
      !duelOptionBStatement.trim()
    ) {
      return;
    }
    setDuelSubmitting(true);
    setDuelError(null);
    try {
      const created = await api.submitProposalDuel({
        title: duelTitle.trim(),
        code: duelCode.trim().toUpperCase(),
        option_a_title: duelOptionATitle.trim(),
        option_a_statement: duelOptionAStatement.trim(),
        option_b_title: duelOptionBTitle.trim(),
        option_b_statement: duelOptionBStatement.trim(),
        winner: duelWinner,
        rationale: duelRationale.trim(),
      });
      await refreshGraph();
      setToast(
        `ADR ${created.code} créé via duel (${created.alternatives_rejected.length} alternative rejetée enregistrée).`,
      );
      setDuelTitle("");
      setDuelCode("");
      setDuelOptionATitle("");
      setDuelOptionAStatement("");
      setDuelOptionBTitle("");
      setDuelOptionBStatement("");
      setDuelWinner("a");
      setDuelRationale("");
      setDuelOpen(false);
    } catch (err) {
      setDuelError(err instanceof Error ? err.message : "Échec de la création de l'ADR duel.");
    } finally {
      setDuelSubmitting(false);
    }
  }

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
        <div className="space-y-2">
          <Button
            variant={duelOpen ? "primary" : "secondary"}
            size="xs"
            aria-expanded={duelOpen}
            onClick={() => setDuelOpen((prev) => !prev)}
            className="w-full justify-center"
          >
            <Scale className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Duel de Propositions</span>
          </Button>

          {duelOpen && (
            <form
              onSubmit={(e) => void handleSubmitDuel(e)}
              aria-label="Formulaire Duel de Propositions"
              className="space-y-2.5 rounded-[12px] border p-3 text-xs"
              style={{
                backgroundColor: "var(--surface-s1)",
                borderColor: "var(--outline-med)",
              }}
            >
              <div className="text-[11px] font-semibold" style={{ color: "var(--text-high)" }}>
                Arbitrer deux options → ADR avec alternative rejetée
              </div>
              <div className="grid grid-cols-3 gap-2">
                <input
                  aria-label="Code ADR du duel"
                  required
                  value={duelCode}
                  onChange={(e) => setDuelCode(e.target.value)}
                  placeholder="ADR-014"
                  className="at-input font-mono-code px-2 py-1.5 text-[11px]"
                />
                <input
                  aria-label="Titre du duel"
                  required
                  value={duelTitle}
                  onChange={(e) => setDuelTitle(e.target.value)}
                  placeholder="Titre de la décision"
                  className="at-input col-span-2 px-2 py-1.5 text-[11px]"
                />
              </div>

              <div
                className="space-y-1.5 rounded-[8px] border p-2"
                style={{
                  backgroundColor: "var(--surface-s0)",
                  borderColor: duelWinner === "a" ? "var(--brand-border)" : "var(--outline-low)",
                }}
              >
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] font-semibold">
                  <input
                    type="radio"
                    name="duel-winner"
                    value="a"
                    checked={duelWinner === "a"}
                    onChange={() => setDuelWinner("a")}
                  />
                  <span>Option A (gagnante)</span>
                </label>
                <input
                  aria-label="Option A — titre"
                  required
                  value={duelOptionATitle}
                  onChange={(e) => setDuelOptionATitle(e.target.value)}
                  placeholder="Titre option A"
                  className="at-input w-full px-2 py-1 text-[11px]"
                />
                <textarea
                  aria-label="Option A — énoncé"
                  required
                  rows={2}
                  value={duelOptionAStatement}
                  onChange={(e) => setDuelOptionAStatement(e.target.value)}
                  placeholder="Énoncé de l'option A"
                  className="at-input w-full px-2 py-1 text-[11px]"
                />
              </div>

              <div
                className="space-y-1.5 rounded-[8px] border p-2"
                style={{
                  backgroundColor: "var(--surface-s0)",
                  borderColor: duelWinner === "b" ? "var(--brand-border)" : "var(--outline-low)",
                }}
              >
                <label className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] font-semibold">
                  <input
                    type="radio"
                    name="duel-winner"
                    value="b"
                    checked={duelWinner === "b"}
                    onChange={() => setDuelWinner("b")}
                  />
                  <span>Option B (gagnante)</span>
                </label>
                <input
                  aria-label="Option B — titre"
                  required
                  value={duelOptionBTitle}
                  onChange={(e) => setDuelOptionBTitle(e.target.value)}
                  placeholder="Titre option B"
                  className="at-input w-full px-2 py-1 text-[11px]"
                />
                <textarea
                  aria-label="Option B — énoncé"
                  required
                  rows={2}
                  value={duelOptionBStatement}
                  onChange={(e) => setDuelOptionBStatement(e.target.value)}
                  placeholder="Énoncé de l'option B"
                  className="at-input w-full px-2 py-1 text-[11px]"
                />
              </div>

              <textarea
                aria-label="Justification du duel"
                rows={2}
                value={duelRationale}
                onChange={(e) => setDuelRationale(e.target.value)}
                placeholder="Justification du choix retenu"
                className="at-input w-full px-2 py-1.5 text-[11px]"
              />

              {duelError && (
                <p className="text-[11px]" style={{ color: "var(--danger-text)" }}>
                  {duelError}
                </p>
              )}

              <div className="flex items-center justify-end gap-2">
                <Button variant="ghost" size="xs" type="button" onClick={() => setDuelOpen(false)}>
                  Annuler
                </Button>
                <Button variant="primary" size="xs" type="submit" disabled={duelSubmitting}>
                  {duelSubmitting ? "Création..." : "Créer l'ADR"}
                </Button>
              </div>
            </form>
          )}
        </div>

        {groupedPending.length > 0 && (
          <div className="flex flex-wrap items-center gap-1" role="group" aria-label="Filtrer par palier de gouvernance">
            <button
              type="button"
              onClick={() => setTierFilter("all")}
              aria-pressed={tierFilter === "all"}
              className="cursor-pointer rounded-[7px]"
            >
              <Chip tone={tierFilter === "all" ? "brand" : "neutral"} mono className="px-2 py-0.5 text-[10px]">
                Tous ({groupedPending.length})
              </Chip>
            </button>
            {([0, 1, 2] as const).map((tier) => (
              <button
                key={tier}
                type="button"
                onClick={() => setTierFilter(tier)}
                aria-pressed={tierFilter === tier}
                className="cursor-pointer rounded-[7px]"
              >
                <Chip
                  tone={tierFilter === tier ? TIER_META[tier].tone : "neutral"}
                  mono
                  className="px-2 py-0.5 text-[10px]"
                >
                  {TIER_META[tier].shortLabel} ({tierCounts[tier]})
                </Chip>
              </button>
            ))}
          </div>
        )}

        {tier0Primaries.length > 0 && (
          <Button
            variant="secondary"
            size="xs"
            disabled={acceptingTier0}
            onClick={() => void handleAcceptAllTier0()}
            className="w-full justify-center"
          >
            <CheckCheck className="h-3.5 w-3.5" aria-hidden="true" />
            <span>
              {acceptingTier0
                ? "Acceptation Palier 0..."
                : `Tout accepter (Palier 0 · ${tier0Primaries.length})`}
            </span>
          </Button>
        )}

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
          visibleGroups.map((group, idx) => {
            const prop = group.primary;
            const isActive = active?.id === prop.id;
            const tierMeta = TIER_META[group.tier];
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
                <div className="flex flex-wrap items-center justify-between gap-1.5">
                  <div className="flex flex-wrap items-center gap-1">
                    <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                      {prop.lens} · {prop.kind}
                    </Chip>
                    <Chip tone={tierMeta.tone} className="px-1.5 py-0 text-[10px]">
                      {tierMeta.label}
                    </Chip>
                  </div>
                  <div className="flex items-center gap-1">
                    {group.duplicates.length > 0 && (
                      <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
                        ×{group.duplicates.length + 1} doublons
                      </Chip>
                    )}
                    <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
                      {prop.origin}
                    </Chip>
                  </div>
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
                  {group.duplicates.length > 0 && (
                    <Button
                      variant="ghost"
                      size="xs"
                      onClick={() => void handleRejectDuplicates(group.duplicates)}
                    >
                      <span>Rejeter {group.duplicates.length} doublon(s)</span>
                    </Button>
                  )}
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
