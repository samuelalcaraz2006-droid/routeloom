import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { AuditView } from "../components/AuditView";
import { ProposalsDrawer } from "../components/ProposalsDrawer";
import { SpecsExportView } from "../components/SpecsExportView";
import type {
  AgentOpsMetrics,
  AuditReport,
  CompiledBundle,
  Decision,
  FeatureReadinessSummary,
  FeatureSlicePlan,
  RatchetReport,
  Surface,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const BILLING_SURFACES: Surface[] = [
  {
    id: "surf_01j900000000000000000000a1",
    title: "Liste des factures",
    summary: "Vue tabulaire des factures",
    kind: "page",
    zone: "facturation",
    external_entry: false,
    status: "existing",
    fidelity: "wireframe",
    states: {
      normal: "covered",
      empty: "covered",
      loading: "covered",
      error: "covered",
      unauthorized: "covered",
    },
    object_refs: ["obj_invoice"],
    direct_object_refs: ["obj_invoice"],
    edges: [],
    signals: [],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T10:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    rev_hash: "00000001",
  },
  {
    id: "surf_01j900000000000000000000a2",
    title: "Paramètres TVA",
    summary: "Taux par pays",
    kind: "page",
    zone: "facturation",
    external_entry: false,
    status: "existing",
    fidelity: "wireframe",
    states: {
      normal: "covered",
      empty: "missing",
      loading: "covered",
      error: "covered",
      unauthorized: "covered",
    },
    object_refs: ["obj_tax"],
    direct_object_refs: ["obj_tax"],
    edges: [],
    signals: [],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T10:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    rev_hash: "00000002",
  },
];

const SAMPLE_READINESS: FeatureReadinessSummary[] = [
  {
    zone: "facturation",
    surface_count: 2,
    intent_covered: 2,
    states_covered_pct: 90,
    wireframe_count: 2,
    rls_protected_objects: 2,
    total_objects: 2,
    readiness_score: 88,
    is_sandbox: false,
    sandbox_count: 0,
    product_uncertainty: 18,
    blast_radius_score: 42,
    risk_tier: "medium",
  },
];

const SAMPLE_BUNDLE: CompiledBundle = {
  project_name: "RouteLoom Studio",
  generated_at: "2026-12-24T10:00:00Z",
  spec_markdown: "# SPEC",
  roadmap_markdown: "# ROADMAP",
  tickets: [],
  diagnostic_summary: {
    items: [],
    error_count: 0,
    warning_count: 0,
  },
};

const SAMPLE_SLICE_PLAN: FeatureSlicePlan = {
  zone: "facturation",
  total_surfaces: 2,
  waves: [
    {
      wave_index: 0,
      parallel_safe: true,
      surface_ids: [BILLING_SURFACES[0].id, BILLING_SURFACES[1].id],
      titles: ["Liste des factures", "Paramètres TVA"],
      shared_objects: ["invoices"],
      rationale: "Aucun chevauchement d'écriture entre les deux surfaces.",
    },
    {
      wave_index: 1,
      parallel_safe: false,
      surface_ids: ["surf_01j900000000000000000000a3"],
      titles: ["Export comptable"],
      shared_objects: ["invoices", "vat_rates"],
      rationale: "Dépend des écritures de la vague précédente.",
    },
  ],
  markdown: "# Slice Plan: facturation",
};

const SAMPLE_AUDIT: AuditReport = {
  project_name: "RouteLoom Studio",
  generated_at: "2026-12-24T10:00:00Z",
  global_score: 82,
  axes: [
    {
      key: "security",
      label: "Sécurité & RLS",
      score: 84,
      summary: "OK",
      issues_count: 0,
    },
  ],
  action_items: [],
  contrast_checks: [],
  api_endpoints: [],
  e2e_covered_surfaces: 2,
  e2e_target_surfaces: 2,
  untested_surface_ids: [],
  migration_lints: [],
  external_findings: [],
  external_tools_used: [],
  markdown_brief: "# Audit",
};

const SAMPLE_RATCHET_BLOCKED: RatchetReport = {
  base_ref: "HEAD",
  passed: false,
  base_score: 88,
  current_score: 82,
  violations: [
    {
      kind: "score_regression",
      severity: "error",
      message: "Le score global a régressé de 88 à 82.",
    },
    {
      kind: "skipped_e2e_test",
      severity: "warning",
      message: "Test Playwright désactivé via .skip().",
      file: "e2e/billing.spec.ts",
    },
  ],
  markdown: "# Ratchet Report",
};

const INITIAL_AGENT_OPS: AgentOpsMetrics = {
  total_runs: 4,
  one_shot_count: 3,
  one_shot_rate_pct: 75,
  by_tier: {
    tier1_scoped: 2,
    tier2_multi_layer: 2,
  },
  top_failure_reasons: ["Contrat RLS incomplet"],
  recent_runs: [],
};

const UPDATED_AGENT_OPS: AgentOpsMetrics = {
  total_runs: 5,
  one_shot_count: 3,
  one_shot_rate_pct: 60,
  by_tier: {
    tier1_scoped: 2,
    tier2_multi_layer: 2,
    tier3_architecture: 1,
  },
  top_failure_reasons: ["Contrat RLS incomplet", "Migration SQL manquante"],
  recent_runs: [],
};

describe("Phase 4 (v0.3-dev) Studio views", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      surfaces: BILLING_SURFACES,
      decisions: [],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      trackerLinks: [],
      proposals: [],
      proposalsOpen: true,
      featureReadiness: SAMPLE_READINESS,
      compiledBundle: SAMPLE_BUNDLE,
      compileOnlyGaps: false,
      auditReport: SAMPLE_AUDIT,
      statuses: {},
      guidanceProfile: "standard",
      setToast: vi.fn(),
    });
  });

  it("displays TaskTier badge, contract_hash chip after copy, and FeatureSlicePlan waves in SpecsExportView", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    vi.spyOn(api, "fetchCompiledSpec").mockResolvedValue(SAMPLE_BUNDLE);
    const fetchContractSpy = vi.spyOn(api, "fetchFeatureContract").mockResolvedValue({
      zone: "facturation",
      surface_count: 2,
      markdown: "# Feature Contract: facturation",
      estimated_tokens: 510,
      contract_hash: "a1b2c3d4e5f67890",
      task_tier: "tier3_architecture",
    });
    const fetchSliceSpy = vi.spyOn(api, "fetchSlicePlan").mockResolvedValue(SAMPLE_SLICE_PLAN);

    render(<SpecsExportView />);

    const section = screen.getByRole("region", { name: /Contrats de Feature par zone/i });
    expect(within(section).getByText("Tier 1 Cadré")).toBeInTheDocument();

    fireEvent.click(within(section).getByRole("button", { name: /Copier Contrat Feature/i }));
    await waitFor(() => {
      expect(fetchContractSpy).toHaveBeenCalledWith("facturation");
      expect(within(section).getByText("Tier 3 Architecture")).toBeInTheDocument();
      expect(within(section).getByText("#a1b2c3d4e5f6")).toBeInTheDocument();
    });

    fireEvent.click(within(section).getByRole("button", { name: /Vagues parallèles \(Slice\)/i }));
    await waitFor(() => {
      expect(fetchSliceSpy).toHaveBeenCalledWith("facturation");
      expect(within(section).getByText("Vague 1")).toBeInTheDocument();
      expect(within(section).getByText("Parallèle OK")).toBeInTheDocument();
      expect(within(section).getByText("Liste des factures")).toBeInTheDocument();
      expect(within(section).getByText("Paramètres TVA")).toBeInTheDocument();
      expect(within(section).getByText("Vague 2")).toBeInTheDocument();
      expect(within(section).getByText("Séquentiel requis")).toBeInTheDocument();
      expect(within(section).getByText("vat_rates")).toBeInTheDocument();
    });
  });

  it("renders AuditView ratchet report and AgentOps local metrics with run recording", async () => {
    const fetchAgentOpsSpy = vi.spyOn(api, "fetchAgentOps").mockResolvedValue(INITIAL_AGENT_OPS);
    const fetchRatchetSpy = vi.spyOn(api, "fetchRatchet").mockResolvedValue(SAMPLE_RATCHET_BLOCKED);
    const recordRunSpy = vi.spyOn(api, "recordAgentOpsRun").mockResolvedValue(UPDATED_AGENT_OPS);
    const setToast = vi.fn();
    useStudioStore.setState({ setToast });

    render(<AuditView />);

    await waitFor(() => {
      expect(fetchAgentOpsSpy).toHaveBeenCalledTimes(1);
    });

    const agentOpsCard = screen.getByRole("region", { name: /Métriques AgentOps locales/i });
    expect(within(agentOpsCard).getByText("75%")).toBeInTheDocument();
    expect(within(agentOpsCard).getByText(/Tier 1 Cadré: 2/)).toBeInTheDocument();
    expect(within(agentOpsCard).getByText(/Contrat RLS incomplet/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Lancer le cliquet/i }));
    const ratchetCard = screen.getByRole("region", { name: /Cliquet Anti-Triche/i });
    await waitFor(() => {
      expect(fetchRatchetSpy).toHaveBeenCalledWith("HEAD");
      expect(within(ratchetCard).getByText("blocked")).toBeInTheDocument();
      expect(within(ratchetCard).getByText("Δ -6")).toBeInTheDocument();
      expect(within(ratchetCard).getByText("score_regression")).toBeInTheDocument();
      expect(within(ratchetCard).getByText("e2e/billing.spec.ts")).toBeInTheDocument();
    });

    fireEvent.change(within(agentOpsCard).getByLabelText("Cible du run AgentOps"), {
      target: { value: "zone:facturation" },
    });
    fireEvent.change(within(agentOpsCard).getByLabelText("Tier du run AgentOps"), {
      target: { value: "tier3_architecture" },
    });
    fireEvent.click(within(agentOpsCard).getByLabelText("One-shot"));
    fireEvent.change(within(agentOpsCard).getByLabelText("Itérations AgentOps"), {
      target: { value: "3" },
    });
    fireEvent.change(within(agentOpsCard).getByLabelText("Raison d'échec AgentOps"), {
      target: { value: "Migration SQL manquante" },
    });
    fireEvent.click(within(agentOpsCard).getByRole("button", { name: /Enregistrer le run/i }));

    await waitFor(() => {
      expect(recordRunSpy).toHaveBeenCalledWith(
        expect.objectContaining({
          target: "zone:facturation",
          task_tier: "tier3_architecture",
          one_shot: false,
          iterations: 3,
          failure_reason: "Migration SQL manquante",
        }),
      );
      expect(within(agentOpsCard).getByText("60%")).toBeInTheDocument();
      expect(within(agentOpsCard).getByText(/Tier 3 Architecture: 1/)).toBeInTheDocument();
      expect(setToast).toHaveBeenCalledWith("Run AgentOps enregistré localement.");
    });
  });

  it("submits ProposalDuelRequest from ProposalsDrawer, refreshes graph, and shows toast", async () => {
    const createdDecision: Decision = {
      id: "dec_01j90000000000000000000099",
      code: "ADR-014",
      title: "Stratégie de file de jobs",
      status: "active",
      statement: "Utiliser Postgres SKIP LOCKED",
      rationale: "Moins d'infrastructure à exploiter en v0.3.",
      alternatives_rejected: ["Broker externe dédié"],
      depends_on: [],
      validated_refs: {},
      origin: "manual",
      created_at: "2026-12-24T10:00:00Z",
      updated_at: "2026-12-24T10:00:00Z",
      rev_hash: "00000001",
    };

    const duelSpy = vi.spyOn(api, "submitProposalDuel").mockResolvedValue(createdDecision);
    const refreshGraph = vi.fn().mockResolvedValue(undefined);
    const setToast = vi.fn();
    useStudioStore.setState({ refreshGraph, setToast });

    render(<ProposalsDrawer />);

    fireEvent.click(screen.getByRole("button", { name: /Duel de Propositions/i }));

    const form = screen.getByRole("form", { name: /Formulaire Duel de Propositions/i });
    fireEvent.change(within(form).getByLabelText("Code ADR du duel"), {
      target: { value: "adr-014" },
    });
    fireEvent.change(within(form).getByLabelText("Titre du duel"), {
      target: { value: "Stratégie de file de jobs" },
    });
    fireEvent.change(within(form).getByLabelText("Option A — titre"), {
      target: { value: "Broker externe dédié" },
    });
    fireEvent.change(within(form).getByLabelText("Option A — énoncé"), {
      target: { value: "Déployer un broker séparé" },
    });
    fireEvent.change(within(form).getByLabelText("Option B — titre"), {
      target: { value: "Postgres SKIP LOCKED" },
    });
    fireEvent.change(within(form).getByLabelText("Option B — énoncé"), {
      target: { value: "Utiliser Postgres SKIP LOCKED" },
    });
    fireEvent.click(within(form).getByLabelText(/Option B \(gagnante\)/i));
    fireEvent.change(within(form).getByLabelText("Justification du duel"), {
      target: { value: "Moins d'infrastructure à exploiter en v0.3." },
    });

    fireEvent.click(within(form).getByRole("button", { name: /Créer l'ADR/i }));

    await waitFor(() => {
      expect(duelSpy).toHaveBeenCalledWith({
        title: "Stratégie de file de jobs",
        code: "ADR-014",
        option_a_title: "Broker externe dédié",
        option_a_statement: "Déployer un broker séparé",
        option_b_title: "Postgres SKIP LOCKED",
        option_b_statement: "Utiliser Postgres SKIP LOCKED",
        winner: "b",
        rationale: "Moins d'infrastructure à exploiter en v0.3.",
      });
      expect(refreshGraph).toHaveBeenCalledTimes(1);
      expect(setToast).toHaveBeenCalledWith(
        "ADR ADR-014 créé via duel (1 alternative rejetée enregistrée).",
      );
    });
  });
});
