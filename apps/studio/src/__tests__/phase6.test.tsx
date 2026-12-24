import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  api,
  type ComplianceReport,
  type LoomPackMeta,
  type TrackerProviderInfo,
  type TrackerSyncResponse,
} from "../api/client";
import { AuditView } from "../components/AuditView";
import { CanvasView } from "../components/CanvasView";
import { CockpitView } from "../components/CockpitView";
import { SpecsExportView } from "../components/SpecsExportView";
import type { AuditReport, CompiledBundle, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SAMPLE_SURFACES: Surface[] = [
  {
    id: "surf_01j900000000000000000000p1",
    title: "Tableau Factures",
    summary: "Liste des factures clients",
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
    signals: [
      {
        id: "sig_sentry_1",
        source: "sentry",
        severity: "error",
        summary: "Timeout PDF export",
        count: 4,
      },
    ],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T10:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    rev_hash: "00000001",
  },
  {
    id: "surf_01j900000000000000000000p2",
    title: "Prototype Onboarding",
    summary: "Parcours brouillon",
    kind: "page",
    zone: "onboarding",
    external_entry: false,
    status: "sandbox",
    fidelity: "intention",
    states: {
      normal: "draft",
      empty: "missing",
      loading: "missing",
      error: "missing",
      unauthorized: "missing",
    },
    object_refs: [],
    direct_object_refs: [],
    edges: [],
    signals: [],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T10:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    rev_hash: "00000002",
  },
];

const SAMPLE_AUDIT: AuditReport = {
  project_name: "RouteLoom Studio",
  generated_at: "2026-12-24T11:00:00Z",
  global_score: 84,
  axes: [
    {
      key: "security",
      label: "Sécurité & RLS",
      score: 82,
      summary: "OK",
      issues_count: 1,
    },
  ],
  action_items: [],
  contrast_checks: [],
  api_endpoints: [],
  e2e_covered_surfaces: 1,
  e2e_target_surfaces: 2,
  untested_surface_ids: [],
  migration_lints: [],
  external_findings: [],
  external_tools_used: [],
  markdown_brief: "# Audit",
};

const SAMPLE_COMPLIANCE: ComplianceReport = {
  project_name: "RouteLoom Studio",
  pii_fields: [
    {
      object_id: "obj_customer",
      object_name: "Customer",
      table_name: "customers",
      field_name: "email",
      category: "contact",
      legal_basis_hint: "contract",
      rls_enabled: true,
    },
    {
      object_id: "obj_customer",
      object_name: "Customer",
      table_name: "customers",
      field_name: "iban",
      category: "financial",
      legal_basis_hint: "legal_obligation",
      rls_enabled: false,
    },
  ],
  pii_without_rls_count: 1,
  total_objects: 3,
  rls_coverage_pct: 67,
  active_decisions: 4,
  rule_count: 6,
  frameworks: ["RGPD", "SOC 2", "ISO 27001", "EAA"],
  audit_trail_markdown: "# Audit Trail\n\n- Customer.iban sans RLS\n",
};

const SAMPLE_BUNDLE: CompiledBundle = {
  project_name: "RouteLoom Studio",
  generated_at: "2026-12-24T11:00:00Z",
  spec_markdown: "# SPEC",
  roadmap_markdown: "# ROADMAP",
  tickets: [],
  diagnostic_summary: {
    items: [],
    error_count: 0,
    warning_count: 0,
  },
};

const SAMPLE_PROVIDERS: TrackerProviderInfo[] = [
  {
    id: "linear",
    label: "Linear",
    token_env_var: "LINEAR_API_KEY",
    token_configured: false,
    offline: true,
    no_ai: false,
    supports_dry_run: true,
    default_dry_run: true,
    live_write_available: false,
  },
  {
    id: "github",
    label: "GitHub Issues",
    token_env_var: "GITHUB_TOKEN",
    token_configured: false,
    offline: true,
    no_ai: false,
    supports_dry_run: true,
    default_dry_run: true,
    live_write_available: false,
  },
  {
    id: "jira",
    label: "Jira",
    token_env_var: "JIRA_API_TOKEN",
    token_configured: false,
    offline: true,
    no_ai: false,
    supports_dry_run: true,
    default_dry_run: true,
    live_write_available: false,
  },
];

const SAMPLE_SYNC_GITHUB: TrackerSyncResponse = {
  plan: {
    provider: "github",
    dry_run: true,
    to_create: [
      {
        code: "RL-001",
        title: "Sécuriser IBAN RLS",
        description: "Activer RLS sur customers",
        layer: "back",
        priority: "high",
        labels: ["security"],
        entity_ids: [],
      },
      {
        code: "RL-002",
        title: "Compléter état vide onboarding",
        description: "Ajouter empty state",
        layer: "front",
        priority: "medium",
        labels: ["ux"],
        entity_ids: [],
      },
    ],
    to_update: [
      {
        id: "trk_01",
        entity_id: SAMPLE_SURFACES[0].id,
        provider: "linear",
        ticket_key: "GH-42",
        title: "Export PDF timeout",
        layer: "back",
        status: "in_progress",
        created_at: "2026-12-24T10:00:00Z",
        updated_at: "2026-12-24T10:00:00Z",
      },
    ],
    markdown: "## Plan GitHub Issues (dry-run)\n\n- Create RL-001\n- Update GH-42",
  },
  payload: { issues: [] },
  live_executed: false,
  live_refused: true,
  notice: "Écriture live vers GitHub Issues refusée : mode --offline actif.",
};

const SAMPLE_PACKS: LoomPackMeta[] = [
  {
    id: "saas-b2b",
    name: "SaaS B2B Starter",
    description: "Workspaces, RBAC, billing",
    surface_count: 3,
    rule_count: 2,
  },
  {
    id: "ecommerce",
    name: "E-Commerce Storefront",
    description: "Catalog, cart, checkout",
    surface_count: 3,
    rule_count: 2,
  },
  {
    id: "design-agency",
    name: "Design & Creative Agency",
    description: "Client portal & deliverables",
    surface_count: 2,
    rule_count: 1,
  },
  {
    id: "rgpd",
    name: "RGPD / GDPR Compliance",
    description: "Consent ledger & DSAR queue",
    surface_count: 2,
    rule_count: 2,
  },
];

describe("Phase 6C Studio Enterprise Polish", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      surfaces: SAMPLE_SURFACES,
      personas: [],
      scenarios: [],
      decisions: [],
      rules: [],
      objects: [],
      trackerLinks: [],
      proposals: [],
      parityReports: [],
      featureReadiness: [],
      waveDigests: [],
      design: null,
      statuses: {},
      layout: { nodes: {}, notes: [] },
      canvasZoneFilter: "all",
      compiledBundle: SAMPLE_BUNDLE,
      compileOnlyGaps: false,
      auditReport: SAMPLE_AUDIT,
      setToast: vi.fn(),
      refreshGraph: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("toggles CanvasView multi-domain zone overview, displays Hub local-first pill, and filters by zone", () => {
    render(<CanvasView />);

    expect(screen.getByText("Hub: mode local-first")).toBeInTheDocument();
    const toggleBtn = screen.getByRole("button", { name: /Vue Multi-Domaines \(Zones\)/i });
    expect(toggleBtn).toHaveAttribute("aria-pressed", "false");

    fireEvent.click(toggleBtn);
    expect(toggleBtn).toHaveAttribute("aria-pressed", "true");

    const overview = screen.getByRole("region", { name: /Vue Multi-Domaines \(Zones\)/i });
    expect(within(overview).getByText("facturation")).toBeInTheDocument();
    expect(within(overview).getByText("1 signal")).toBeInTheDocument();
    expect(within(overview).getByText("onboarding")).toBeInTheDocument();
    expect(within(overview).getByText("1 sandbox")).toBeInTheDocument();

    fireEvent.click(within(overview).getByRole("button", { name: /onboarding/i }));
    expect(useStudioStore.getState().canvasZoneFilter).toBe("onboarding");
  });

  it("renders AuditView PII/RGPD compliance card, framework chips, and copies Audit Trail Markdown", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const setToast = vi.fn();
    useStudioStore.setState({ setToast });

    vi.spyOn(api, "fetchAgentOps").mockRejectedValue(new Error("offline"));
    const complianceSpy = vi.spyOn(api, "fetchCompliance").mockResolvedValue(SAMPLE_COMPLIANCE);

    render(<AuditView />);

    const card = screen.getByRole("region", { name: /Conformité PII \/ RGPD & Audit Trail/i });
    await waitFor(() => {
      expect(complianceSpy).toHaveBeenCalledTimes(1);
      expect(within(card).getByText("1 PII sans RLS")).toBeInTheDocument();
    });

    expect(within(card).getByText("RGPD")).toBeInTheDocument();
    expect(within(card).getByText("SOC 2")).toBeInTheDocument();
    expect(within(card).getByText("ISO 27001")).toBeInTheDocument();
    expect(within(card).getByText("EAA")).toBeInTheDocument();
    expect(within(card).getByText("email")).toBeInTheDocument();
    expect(within(card).getByText("iban")).toBeInTheDocument();
    expect(within(card).getByText("Sans RLS")).toBeInTheDocument();

    fireEvent.click(within(card).getByRole("button", { name: /Copier Audit Trail \(MD\)/i }));
    await waitFor(() => {
      expect(writeText).toHaveBeenCalledWith(SAMPLE_COMPLIANCE.audit_trail_markdown);
      expect(setToast).toHaveBeenCalledWith("Audit Trail Markdown copié.");
    });
  });

  it("runs multi-tracker dry-run sync in SpecsExportView and renders plan counts, markdown, and notice", async () => {
    vi.spyOn(api, "fetchCompiledSpec").mockResolvedValue(SAMPLE_BUNDLE);
    const providersSpy = vi
      .spyOn(api, "fetchTrackerProviders")
      .mockResolvedValue(SAMPLE_PROVIDERS);
    const syncSpy = vi.spyOn(api, "syncTracker").mockResolvedValue(SAMPLE_SYNC_GITHUB);

    render(<SpecsExportView />);

    const section = screen.getByRole("region", {
      name: /Synchronisation Multi-Trackers \(dry-run\)/i,
    });

    await waitFor(() => {
      expect(providersSpy).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(within(section).getByRole("button", { name: "GitHub Issues" }));
    fireEvent.click(
      within(section).getByRole("button", { name: /Prévisualiser la sync \(dry-run\)/i }),
    );

    await waitFor(() => {
      expect(syncSpy).toHaveBeenCalledWith("github", true);
      expect(within(section).getByText("2 à créer")).toBeInTheDocument();
      expect(within(section).getByText("1 à mettre à jour")).toBeInTheDocument();
      expect(
        within(section).getByText(/Écriture live vers GitHub Issues refusée/i),
      ).toBeInTheDocument();
      expect(within(section).getByText(/Create RL-001/i)).toBeInTheDocument();
    });
  });

  it("lists Loom Packs in CockpitView and applies rgpd with refreshGraph and toast", async () => {
    const refreshGraph = vi.fn().mockResolvedValue(undefined);
    const setToast = vi.fn();
    useStudioStore.setState({ refreshGraph, setToast });

    const listSpy = vi.spyOn(api, "fetchLoomPacks").mockResolvedValue(SAMPLE_PACKS);
    const applySpy = vi.spyOn(api, "applyLoomPack").mockResolvedValue({
      pack_id: "rgpd",
      decisions_created: 2,
      rules_created: 2,
      personas_created: 2,
      objects_created: 2,
      surfaces_created: 2,
      skipped_existing: 0,
    });

    render(<CockpitView />);

    const section = screen.getByRole("region", {
      name: /Loom Packs \(accélérateurs métier\)/i,
    });

    await waitFor(() => {
      expect(listSpy).toHaveBeenCalledTimes(1);
    });

    expect(within(section).getByText("saas-b2b")).toBeInTheDocument();
    expect(within(section).getByText("ecommerce")).toBeInTheDocument();
    expect(within(section).getByText("design-agency")).toBeInTheDocument();
    expect(within(section).getByText("rgpd")).toBeInTheDocument();

    fireEvent.click(within(section).getByRole("button", { name: "Appliquer rgpd" }));

    await waitFor(() => {
      expect(applySpy).toHaveBeenCalledWith("rgpd");
      expect(refreshGraph).toHaveBeenCalledTimes(1);
      expect(setToast).toHaveBeenCalledWith(
        expect.stringContaining("Pack « RGPD / GDPR Compliance » appliqué"),
      );
    });
  });
});
