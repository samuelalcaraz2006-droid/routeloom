import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { AuditView } from "../components/AuditView";
import type { AuditReport, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SURFACE: Surface = {
  id: "surf_01j90000000000000000000099",
  title: "Devis",
  summary: "Création de devis",
  kind: "page",
  zone: "sales",
  external_entry: false,
  status: "existing",
  fidelity: "wireframe",
  states: {
    normal: "covered",
    empty: "covered",
    loading: "covered",
    error: "covered",
    unauthorized: "na",
  },
  code_binding: {
    route_pattern: "/devis",
    entry_file: "apps/web/src/app/(dashboard)/devis/page.tsx",
    fingerprint: "abc",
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

const BASE_AUDIT: AuditReport = {
  project_name: "Demo",
  generated_at: "2026-12-24T09:00:00Z",
  global_score: 80,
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
  e2e_covered_surfaces: 1,
  e2e_target_surfaces: 1,
  untested_surface_ids: [],
  migration_lints: [],
  external_findings: [],
  external_tools_used: [],
  markdown_brief: "# Audit",
};

describe("External open-source audit federation UI", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.spyOn(api, "fetchAgentOps").mockResolvedValue({
      total_runs: 0,
      one_shot_count: 0,
      one_shot_rate_pct: 0,
      by_tier: {},
      top_failure_reasons: [],
      recent_runs: [],
    });
    vi.spyOn(api, "fetchCompliance").mockResolvedValue({
      project_name: "Demo",
      pii_fields: [],
      pii_without_rls_count: 0,
      total_objects: 0,
      rls_coverage_pct: 100,
      active_decisions: 0,
      rule_count: 0,
      frameworks: [],
      audit_trail_markdown: "",
    });
    vi.spyOn(api, "fetchExternalTools").mockResolvedValue({
      tools: [
        {
          id: "semgrep",
          name: "Semgrep OSS",
          category: "sast",
          license: "LGPL-2.1",
          installed: true,
          version: "1.99.0",
          supports_sarif: true,
          requires_url: false,
          install_hint: "pipx install semgrep",
        },
        {
          id: "gitleaks",
          name: "Gitleaks",
          category: "secrets",
          license: "MIT",
          installed: false,
          supports_sarif: true,
          requires_url: false,
          install_hint: "brew install gitleaks",
        },
      ],
      stored_findings_count: 0,
      stored_tools: [],
      axe_core_available: true,
    });
    useStudioStore.setState({
      surfaces: [SURFACE],
      objects: [],
      auditReport: BASE_AUDIT,
      loadAudit: vi.fn().mockResolvedValue(undefined),
      setToast: vi.fn(),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders detected/missing OSS tools and axe-core status", async () => {
    render(<AuditView />);
    expect(await screen.findByText(/semgrep · 1.99.0/i)).toBeTruthy();
    expect(screen.getByText(/gitleaks · absent/i)).toBeTruthy();
    expect(screen.getByText(/axe-core CDP actif/i)).toBeTruthy();
  });

  it("imports a SARIF file and triggers run-tools and clear", async () => {
    const importSpy = vi.spyOn(api, "importExternalAudit").mockResolvedValue({
      imported_count: 1,
      total_stored: 1,
      findings: [],
    });
    const runSpy = vi.spyOn(api, "runExternalTools").mockResolvedValue({
      outcomes: [],
      total_findings: 1,
      report: BASE_AUDIT,
    });
    const clearSpy = vi.spyOn(api, "clearExternalAudit").mockResolvedValue({
      remaining: 0,
    });

    useStudioStore.setState({
      auditReport: {
        ...BASE_AUDIT,
        external_tools_used: ["semgrep"],
        external_findings: [
          {
            id: "ef_1234567890abcdef",
            tool: "semgrep",
            format: "sarif",
            rule_id: "ts.security.xss",
            axis: "security",
            severity: "error",
            message: "Dangerous HTML sink",
            file_path: "apps/web/src/app/(dashboard)/devis/page.tsx",
            line: 12,
            surface_ids: [SURFACE.id],
            object_ids: [],
            zones: ["sales"],
          },
        ],
      },
    });

    render(<AuditView />);
    expect(await screen.findByText("ts.security.xss")).toBeTruthy();
    expect(screen.getByText("Dangerous HTML sink")).toBeTruthy();
    expect(screen.getByText("/devis")).toBeTruthy();

    const fileInput = screen.getByLabelText(/Importer un fichier SARIF ou JSON/i);
    const sarifFile = new File(['{"runs":[]}'], "semgrep.sarif", {
      type: "application/json",
    });
    Object.defineProperty(sarifFile, "text", {
      value: () => Promise.resolve('{"runs":[]}'),
    });
    fireEvent.change(fileInput, { target: { files: [sarifFile] } });
    await waitFor(() => expect(importSpy).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole("button", { name: /Lancer les outils installés/i }));
    await waitFor(() => expect(runSpy).toHaveBeenCalledTimes(1));

    fireEvent.click(screen.getByRole("button", { name: /Effacer les imports externes/i }));
    await waitFor(() => expect(clearSpy).toHaveBeenCalledTimes(1));
  });

  it("filters external findings by tool and correlated-only toggle", async () => {
    useStudioStore.setState({
      auditReport: {
        ...BASE_AUDIT,
        external_tools_used: ["gitleaks", "oxlint"],
        external_findings: [
          {
            id: "ef_gl_1",
            tool: "gitleaks",
            format: "sarif",
            rule_id: "generic-api-key",
            axis: "security",
            severity: "warning",
            message: "Secret candidate",
            file_path: "scripts/deploy.sh",
            line: 5,
            surface_ids: [],
            object_ids: [],
            zones: [],
          },
          {
            id: "ef_ox_1",
            tool: "oxlint",
            format: "sarif",
            rule_id: "unicorn/no-useless-spread",
            axis: "truth",
            severity: "warning",
            message: "Useless spread",
            file_path: "apps/web/src/app/(dashboard)/devis/page.tsx",
            line: 10,
            surface_ids: [SURFACE.id],
            object_ids: [],
            zones: ["sales"],
          },
        ],
      },
    });

    render(<AuditView />);
    expect(await screen.findByText("generic-api-key")).toBeTruthy();
    expect(screen.getByText("unicorn/no-useless-spread")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /gitleaks \(1\)/i }));
    expect(screen.getByText("generic-api-key")).toBeTruthy();
    expect(screen.queryByText("unicorn/no-useless-spread")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /Tous \(2\)/i }));
    fireEvent.click(screen.getByRole("button", { name: /Corrélés au graphe uniquement/i }));
    expect(screen.queryByText("generic-api-key")).toBeNull();
    expect(screen.getByText("unicorn/no-useless-spread")).toBeTruthy();
  });
});
