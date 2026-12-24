import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AuditView } from "../components/AuditView";
import { DecisionsView } from "../components/DecisionsView";
import { DesignSystemView } from "../components/DesignSystemView";
import { MatrixView } from "../components/MatrixView";
import { InlineMarkdown } from "../components/ui";
import type { AuditReport, Decision, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const BASE_SURFACE: Surface = {
  id: "surf_01j90000000000000000000001",
  title: "Espace Factures",
  summary: "Liste des factures",
  kind: "page",
  zone: "espace-v2",
  external_entry: false,
  status: "existing",
  fidelity: "wireframe",
  states: {
    normal: "covered",
    empty: "missing",
    loading: "missing",
    error: "covered",
    unauthorized: "na",
  },
  code_binding: {
    route_pattern: "/espace/factures",
    entry_file: "app/espace/factures/page.tsx",
    fingerprint: "abc12345",
    origin: "scanner-nextjs",
    confidence: "exact",
  },
  object_refs: [],
  direct_object_refs: [],
  edges: [],
  signals: [],
  dom_probe_findings: [],
  validated_refs: {},
  created_at: "2026-12-24T09:00:00Z",
  updated_at: "2026-12-24T09:00:00Z",
  rev_hash: "00000001",
};

const SAMPLE_AUDIT: AuditReport = {
  project_name: "Demo SaaS",
  generated_at: "2026-12-24T09:00:00Z",
  global_score: 72,
  axes: [
    {
      key: "security",
      label: "Sécurité & RLS",
      score: 65,
      summary: "10/10 tables RLS · 1/2 API gardées",
      issues_count: 1,
    },
    {
      key: "states",
      label: "États UI",
      score: 50,
      summary: "2/4 états couverts (2 manquants)",
      issues_count: 2,
    },
  ],
  action_items: [
    {
      id: "api:POST:/api/invoices",
      severity: "error",
      axis: "security",
      title: "API privilégiée non gardée : POST /api/invoices",
      detail: "Utilise un client service_role sans garde d'auth.",
      target_tab: "rules",
    },
    {
      id: "e2e:surf1",
      severity: "info",
      axis: "e2e",
      title: "Route sans test E2E : Espace Factures",
      detail: "Aucun scénario Playwright.",
      entity_id: BASE_SURFACE.id,
      target_tab: "matrix",
    },
  ],
  contrast_checks: [
    {
      fg_token: "--muted-foreground",
      bg_token: "--muted",
      fg_value: "#cbd5e1",
      bg_value: "#f1f5f9",
      ratio_x100: 132,
      aa_normal: false,
      aa_large: false,
      aaa_normal: false,
    },
  ],
  api_endpoints: [
    {
      method: "POST",
      path: "/api/invoices",
      source_file: "app/api/invoices/route.ts",
      uses_admin_client: true,
      is_public_webhook: false,
      object_ids: [],
      risk: "high",
    },
  ],
  e2e_covered_surfaces: 0,
  e2e_target_surfaces: 1,
  untested_surface_ids: [BASE_SURFACE.id],
  migration_lints: [],
  external_findings: [],
  external_tools_used: [],
  markdown_brief: "# Audit RouteLoom — Demo SaaS (72/100)\n",
};

describe("Audit & UI enrichments", () => {
  afterEach(() => {
    cleanup();
  });

  beforeEach(() => {
    useStudioStore.setState({
      auditReport: SAMPLE_AUDIT,
      surfaces: [BASE_SURFACE],
      scenarios: [],
      decisions: [],
      design: {
        theme_summary: "",
        source_files: ["globals.css"],
        updated_at: "2026-12-24T09:00:00Z",
        rev_hash: "00000001",
        tokens: [],
        components: [],
        canonical_glossary: [],
        anti_patterns: [],
        approved_registries: [],
        expressiveness_by_zone: {},
      },
      statuses: {},
      setToast: vi.fn(),
    });
  });

  it("renders InlineMarkdown without raw syntax markers", () => {
    render(<InlineMarkdown text={"Utiliser **domain-first** avec `rev_hash`"} />);
    expect(screen.getByText("domain-first").tagName).toBe("STRONG");
    expect(screen.getByText("rev_hash").tagName).toBe("CODE");
  });

  it("renders AuditView score, axes, risky API filter, and action jump", () => {
    const setActiveTab = vi.fn();
    useStudioStore.setState({ setActiveTab });

    render(<AuditView />);
    expect(screen.getByText("72")).toBeTruthy();
    expect(screen.getByText("Sécurité & RLS")).toBeTruthy();
    expect(screen.getByText("/api/invoices")).toBeTruthy();
    expect(screen.getByText("service_role")).toBeTruthy();

    fireEvent.click(screen.getByText("Sécurité & RLS"));
    expect(screen.queryByText(/Route sans test E2E/)).toBeNull();
    expect(screen.getByText(/API privilégiée non gardée/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Ouvrir/i }));
    expect(setActiveTab).toHaveBeenCalledWith("rules");
  });

  it("renders WCAG 2.1 contrast checks in DesignSystemView", () => {
    render(<DesignSystemView />);
    expect(screen.getByTestId("wcag-section")).toBeTruthy();
    expect(screen.getByText("1.32:1")).toBeTruthy();
    expect(screen.getByText("Fail")).toBeTruthy();
  });

  it("shows E2E column and Sans E2E filter in MatrixView", () => {
    render(<MatrixView />);
    expect(screen.getByText("0 E2E")).toBeTruthy();
    const toggle = screen.getByRole("button", { name: "Sans E2E" });
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("Espace Factures")).toBeTruthy();
  });

  it("sorts Decisions naturally by code and renders inline markdown", () => {
    const mk = (id: string, code: string, statement: string): Decision => ({
      id,
      code,
      title: `Titre ${code}`,
      status: "active",
      statement,
      rationale: "",
      alternatives_rejected: [],
      depends_on: [],
      origin: "scanner-adr",
      created_at: "2026-12-24T09:00:00Z",
      updated_at: "2026-12-24T09:00:00Z",
      rev_hash: "00000001",
      validated_refs: {},
    });
    useStudioStore.setState({
      decisions: [
        mk("dec_01j90000000000000000000010", "ADR-0010", "Ten"),
        mk("dec_01j90000000000000000000002", "ADR-0002", "Utiliser **strict** `SQL`"),
      ],
    });
    render(<DecisionsView />);
    const codes = screen.getAllByText(/^ADR-00(02|10)$/).map((el) => el.textContent);
    expect(codes[0]).toBe("ADR-0002");
    expect(codes[1]).toBe("ADR-0010");
    expect(screen.getByText("strict").tagName).toBe("STRONG");
    expect(screen.getByText("SQL").tagName).toBe("CODE");
  });
});
