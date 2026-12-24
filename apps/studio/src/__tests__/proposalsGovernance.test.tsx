import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ProposalListItem } from "../api/client";
import { ProposalsDrawer } from "../components/ProposalsDrawer";
import { useStudioStore } from "../store/useStudioStore";

const makeProposal = (overrides: Partial<ProposalListItem>): ProposalListItem => ({
  id: "prop_01j90000000000000000000001",
  state: "pending",
  lens: "ergonomics",
  kind: "wireframe_proposal",
  target_ref: { surface_id: "surf_01j90000000000000000000001" },
  title: "Ajouter état vide",
  rationale: "Rendre l'état vide actionnable",
  patch: {
    op: "update_wireframe",
    surface_id: "surf_01j90000000000000000000001",
    blocks: [],
  },
  author: "scanner-nextjs",
  created_at: "2026-12-24T12:00:00Z",
  origin: "local",
  relative_path: ".routeloom/local/proposals/p1.toml",
  ...overrides,
});

describe("ProposalsDrawer ADR-0018 tiered governance & deduplication", () => {
  afterEach(() => {
    cleanup();
  });

  it("classifies Tier 0/1/2, folds duplicates, rejects duplicates, and batch-accepts Tier 0", async () => {
    const acceptProposal = vi.fn().mockResolvedValue(undefined);
    const rejectProposal = vi.fn().mockResolvedValue(undefined);

    const pTier0a = makeProposal({ id: "prop_01j90000000000000000000001" });
    const pTier0dup = makeProposal({
      id: "prop_01j90000000000000000000002",
      relative_path: ".routeloom/local/proposals/p2.toml",
    });
    const pTier2 = makeProposal({
      id: "prop_01j90000000000000000000003",
      lens: "security",
      kind: "rule_draft",
      title: "Verrouiller RLS",
      author: "mcp-agent",
      patch: {
        op: "create_business_rule",
        code: "RM-099",
        title: "RLS strict",
        statement: "Tenant uniquement",
        severity: "must",
        surface_ids: [],
      },
    });

    useStudioStore.setState({
      proposalsOpen: true,
      proposals: [pTier0a, pTier0dup, pTier2],
      surfaces: [],
      guidanceProfile: "standard",
      acceptProposal,
      rejectProposal,
      setToast: vi.fn(),
    });

    render(<ProposalsDrawer />);

    expect(screen.getByText("Palier 0 · Preuve statique")).toBeTruthy();
    expect(screen.getByText("Palier 2 · Gate humaine")).toBeTruthy();
    expect(screen.getByText("×2 doublons")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Rejeter 1 doublon/i }));
    await waitFor(() =>
      expect(rejectProposal).toHaveBeenCalledWith(pTier0dup.id, "Doublon dédupliqué"),
    );

    fireEvent.click(screen.getByRole("button", { name: /Palier 2 \(1\)/i }));
    expect(screen.getByText("Verrouiller RLS")).toBeTruthy();
    expect(screen.queryByText("Ajouter état vide")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /Tous \(2\)/i }));
    fireEvent.click(screen.getByRole("button", { name: /Tout accepter \(Palier 0 · 1\)/i }));
    await waitFor(() => expect(acceptProposal).toHaveBeenCalledWith(pTier0a.id));
  });
});
