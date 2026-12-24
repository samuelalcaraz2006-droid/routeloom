import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AuditView } from "../components/AuditView";
import { CockpitView } from "../components/CockpitView";
import { RulesRlsView } from "../components/RulesRlsView";
import { PedagogyTip } from "../components/ui";
import type {
  AuditReport,
  DomainObject,
  FeatureReadinessSummary,
  Surface,
  WaveDigestItem,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SANDBOX_SURFACE: Surface = {
  id: "surf_01j90000000000000000000011",
  title: "Brouillon Devis",
  summary: "Prototype du nouveau flux devis",
  kind: "page",
  zone: "devis-lab",
  external_entry: false,
  status: "sandbox",
  fidelity: "wireframe",
  states: {
    normal: "covered",
    empty: "missing",
    loading: "draft",
    error: "missing",
    unauthorized: "na",
  },
  code_binding: {
    route_pattern: "/devis-lab",
    entry_file: "app/devis-lab/page.tsx",
    fingerprint: "abc99999",
    origin: "manual",
    confidence: "manual",
  },
  object_refs: [],
  direct_object_refs: [],
  edges: [],
  signals: [],
  dom_probe_findings: [],
  validated_refs: {},
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
};

const SAMPLE_READINESS: FeatureReadinessSummary[] = [
  {
    zone: "devis-lab",
    surface_count: 1,
    intent_covered: 1,
    states_covered_pct: 40,
    wireframe_count: 1,
    rls_protected_objects: 1,
    total_objects: 1,
    readiness_score: 52,
    is_sandbox: true,
    sandbox_count: 1,
    product_uncertainty: 68,
    blast_radius_score: 24,
    risk_tier: "medium",
  },
];

const SAMPLE_WAVE_DIGESTS: WaveDigestItem[] = [
  {
    zone: "devis-lab",
    risk_tier: "medium",
    surface_count: 1,
    sandbox_count: 1,
    readiness_score: 52,
    product_uncertainty: 68,
    blast_radius_score: 24,
    pending_proposals: 2,
    critical_findings: 0,
    summary: "1 surface sandbox en exploration avec faible blast radius.",
  },
];

const SAMPLE_OBJECT: DomainObject = {
  id: "obj_01j90000000000000000000001",
  name: "Invoice",
  table_name: "invoices",
  description: "Facture client",
  rls_enabled: true,
  endpoints: ["GET /api/invoices"],
  endpoint_audits: [],
  fields: [],
  raw_policies: [],
  rls_matrix: {},
  lifecycle: {
    initial_state: "draft",
    states: ["draft", "sent", "paid"],
    terminal_states: ["paid"],
    transitions: [
      {
        from: "draft",
        to: "sent",
        trigger: "send_invoice",
        allowed_roles: ["admin"],
        rule_codes: ["RM-001"],
        side_effects: ["notify_customer"],
      },
    ],
  },
  validated_refs: {},
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
};

const SAMPLE_AUDIT_WITH_LINTS: AuditReport = {
  project_name: "RouteLoom Demo",
  generated_at: "2026-12-24T10:00:00Z",
  global_score: 78,
  axes: [
    {
      key: "security",
      label: "Sécurité & RLS",
      score: 80,
      summary: "OK",
      issues_count: 0,
    },
  ],
  action_items: [],
  contrast_checks: [],
  api_endpoints: [],
  e2e_covered_surfaces: 0,
  e2e_target_surfaces: 0,
  untested_surface_ids: [],
  external_findings: [],
  external_tools_used: [],
  migration_lints: [
    {
      file: "supabase/migrations/20261224_drop_legacy.sql",
      line: 14,
      kind: "drop_column",
      table_name: "invoices",
      column_name: "legacy_total",
      severity: "error",
      message: "Suppression directe de la colonne legacy_total.",
      expand_contract_hint:
        "Ajoutez la nouvelle colonne, double-écrivez, migrez les lectures, puis supprimez ensuite.",
      impacted_surface_ids: [SANDBOX_SURFACE.id],
    },
  ],
  markdown_brief: "# Audit",
};

describe("v0.5 Studio views", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      guidanceProfile: "standard",
      surfaces: [SANDBOX_SURFACE],
      decisions: [],
      scenarios: [],
      rules: [],
      objects: [SAMPLE_OBJECT],
      personas: [],
      proposals: [],
      parityReports: [],
      featureReadiness: SAMPLE_READINESS,
      waveDigests: SAMPLE_WAVE_DIGESTS,
      auditReport: SAMPLE_AUDIT_WITH_LINTS,
      diagnostics: null,
      statuses: {},
      design: null,
      focusedRuleId: null,
      setToast: vi.fn(),
    });
  });

  it("shows PedagogyTip in guided mode and hides it in expert mode", () => {
    useStudioStore.setState({ guidanceProfile: "guided" });
    const { rerender, container } = render(<PedagogyTip topic="sandbox" />);
    expect(container.textContent).toMatch(/Comprendre en 15s/i);

    act(() => {
      useStudioStore.setState({ guidanceProfile: "expert" });
    });
    rerender(<PedagogyTip topic="sandbox" />);
    expect(container.innerHTML).toBe("");
  });

  it("renders CockpitView double gauge, Sandbox badge, promote action, and Wave Digests", () => {
    const promoteZone = vi.fn().mockResolvedValue(undefined);
    useStudioStore.setState({ promoteZone });

    render(<CockpitView />);

    expect(screen.getByText("Incertitude Produit")).toBeInTheDocument();
    expect(screen.getByText("68%")).toBeInTheDocument();
    expect(screen.getByText("Blast Radius")).toBeInTheDocument();
    expect(screen.getByText("24%")).toBeInTheDocument();
    expect(screen.getByText(/Sandbox · 0 blocage CI/i)).toBeInTheDocument();
    expect(screen.getByText(/Digests de Vague/i)).toBeInTheDocument();
    expect(
      screen.getByText("1 surface sandbox en exploration avec faible blast radius."),
    ).toBeInTheDocument();

    const promoteButtons = screen.getAllByRole("button", { name: "Promouvoir en active" });
    fireEvent.click(promoteButtons[0]);
    expect(promoteZone).toHaveBeenCalledWith("devis-lab");
  });

  it("renders AuditView SQL Expand/Contract migration lints and jumps to impacted surface", () => {
    const selectEntity = vi.fn();
    const setActiveTab = vi.fn();
    useStudioStore.setState({ selectEntity, setActiveTab });

    render(<AuditView />);

    expect(screen.getByText(/Migrations SQL — Linter Expand\/Contract/i)).toBeInTheDocument();
    expect(screen.getByText("drop_column")).toBeInTheDocument();
    expect(screen.getByText("invoices.legacy_total")).toBeInTheDocument();
    expect(screen.getByText(/20261224_drop_legacy\.sql:14/)).toBeInTheDocument();
    expect(screen.getByText(/double-écrivez/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "/devis-lab" }));
    expect(selectEntity).toHaveBeenCalledWith(SANDBOX_SURFACE.id, true);
    expect(setActiveTab).toHaveBeenCalledWith("canvas");
  });

  it("renders RulesRlsView lifecycle editor and saves updated transitions via updateObject", async () => {
    const updateObject = vi.fn().mockImplementation(async (obj: DomainObject) => obj);
    useStudioStore.setState({ updateObject });

    render(<RulesRlsView />);

    expect(screen.getByText(/Cycle de vie \(Machine à états\)/i)).toBeInTheDocument();
    expect(screen.getByDisplayValue("draft, sent, paid")).toBeInTheDocument();
    expect(screen.getByText(/send_invoice/)).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Transition depuis (from)"), {
      target: { value: "sent" },
    });
    fireEvent.change(screen.getByLabelText("Transition vers (to)"), {
      target: { value: "paid" },
    });
    fireEvent.change(screen.getByLabelText("Déclencheur de la transition"), {
      target: { value: "mark_paid" },
    });
    fireEvent.change(screen.getByLabelText("Rôles autorisés"), {
      target: { value: "billing, admin" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter" }));

    expect(screen.getByText(/mark_paid/)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Enregistrer/i }));
    await waitFor(() => {
      expect(updateObject).toHaveBeenCalledTimes(1);
    });
    const saved = updateObject.mock.calls[0][0] as DomainObject;
    expect(saved.lifecycle?.transitions).toHaveLength(2);
    expect(saved.lifecycle?.transitions[1]).toEqual({
      from: "sent",
      to: "paid",
      trigger: "mark_paid",
      allowed_roles: ["billing", "admin"],
      rule_codes: [],
      side_effects: [],
    });
  });
});
