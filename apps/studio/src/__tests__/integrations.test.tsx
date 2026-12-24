import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type IntegrationsOverviewResponse } from "../api/client";
import { IntegrationsView } from "../components/IntegrationsView";
import { useStudioStore } from "../store/useStudioStore";

const OVERVIEW: IntegrationsOverviewResponse = {
  audit_tools: {
    tools: [
      {
        id: "gitleaks",
        name: "Gitleaks",
        category: "secrets",
        license: "MIT",
        installed: true,
        version: "8.30.1",
        supports_sarif: true,
        requires_url: false,
        install_hint: "brew install gitleaks",
      },
      {
        id: "semgrep",
        name: "Semgrep OSS",
        category: "sast",
        license: "LGPL-2.1",
        installed: false,
        supports_sarif: true,
        requires_url: false,
        install_hint: "pipx install semgrep",
      },
    ],
    stored_findings_count: 12,
    stored_tools: ["gitleaks"],
    axe_core_available: true,
  },
  ai: {
    provider_kind: "none",
    base_url: "",
    model: "",
    api_key_env: "",
    cli_binary: "",
    cli_args: [],
    api_key_present: false,
    offline: true,
    no_ai: true,
  },
  trackers: [
    {
      id: "linear",
      label: "Linear",
      token_env_var: "LINEAR_API_KEY",
      token_configured: false,
      offline: true,
      no_ai: true,
      supports_dry_run: true,
      default_dry_run: true,
      live_write_available: false,
    },
  ],
  tracker_links_count: 3,
  hub: {
    connected: true,
    hub_url: "http://127.0.0.1:4780",
    active_leases: [],
    collision_matrix: [],
    recent_collisions: [],
    merge_order: [],
    recent_provenance: [],
  },
  ci_and_prod: {
    has_workflow: false,
    has_codeowners: false,
    codeowners_protects_routeloom: false,
    ci_signals_count: 2,
    sentry_signals_count: 1,
    detected_stack: {
      has_js_ts: true,
      has_pnpm: true,
      has_rust: false,
      has_supabase_migrations: true,
      has_playwright: true,
    },
  },
  mcp: {
    readonly_tools_count: 15,
    propose_tools_count: 16,
    repo_root: "/tmp/demo",
    claude_code_json: '{"mcpServers":{"routeloom":{}}}',
    antigravity_json: '{"mcpServers":{"routeloom":{"args":["read-only"]}}}',
  },
};

describe("IntegrationsView unified Control Tower", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    vi.spyOn(api, "fetchIntegrationsOverview").mockResolvedValue(OVERVIEW);
    useStudioStore.setState({
      loadAudit: vi.fn().mockResolvedValue(undefined),
      refreshGraph: vi.fn().mockResolvedValue(undefined),
      setActiveTab: vi.fn(),
      setToast: vi.fn(),
    });
  });

  afterEach(() => {
    cleanup();
  });

  it("renders all 6 integration pillars and triggers CI apply and Playwright import", async () => {
    const applyCiSpy = vi.spyOn(api, "applyCiTemplates").mockResolvedValue({
      workflow_written: true,
      codeowners_written: true,
      workflow_path: ".github/workflows/routeloom-audit.yml",
      codeowners_path: ".github/CODEOWNERS",
      skipped: [],
    });
    const pwSpy = vi.spyOn(api, "importPlaywrightReport").mockResolvedValue({
      runner: "playwright",
      total_tests: 4,
      passed: 3,
      failed: 1,
      flaky: 0,
      skipped: 0,
      signals_ingested: 1,
      updated_surfaces: 1,
      unmatched_count: 0,
      external_findings_added: 1,
      surface_ids: [],
    });

    render(<IntegrationsView />);
    expect(await screen.findByText("Intégrations & Outils")).toBeTruthy();
    expect(screen.getByText("1/2 installés")).toBeTruthy();
    expect(screen.getByText("axe-core CDP")).toBeTruthy();
    expect(screen.getByText(/Hub connecté/i)).toBeTruthy();
    expect(screen.getByText("16 outils")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Générer CI/i }));
    await waitFor(() => expect(applyCiSpy).toHaveBeenCalledTimes(1));

    const pwInput = screen.getByLabelText(/Importer un rapport Playwright JSON ou JUnit XML/i);
    const file = new File(['{"suites":[]}'], "pw.json", { type: "application/json" });
    Object.defineProperty(file, "text", { value: () => Promise.resolve('{"suites":[]}') });
    fireEvent.change(pwInput, { target: { files: [file] } });
    await waitFor(() => expect(pwSpy).toHaveBeenCalledTimes(1));
    expect(await screen.findByText("3/4 OK · 1 KO")).toBeTruthy();
  });
});
