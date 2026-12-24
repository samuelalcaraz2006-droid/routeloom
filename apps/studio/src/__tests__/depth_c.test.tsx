import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type HubStatusResponse, type TrackerProviderInfo } from "../api/client";
import { CanvasView } from "../components/CanvasView";
import { HubRadarDrawer } from "../components/HubRadarDrawer";
import { SpecsExportView } from "../components/SpecsExportView";
import type { CompiledBundle } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const CONNECTED_HUB_STATUS: HubStatusResponse = {
  connected: true,
  hub_url: "http://127.0.0.1:4780",
  active_leases: [
    {
      lease_id: "lease_01",
      agent_id: "agent-alpha",
      repo_id: "demo",
      scopes: ["zone:billing", "surface:invoices"],
      ttl_seconds: 300,
      pr_number: 42,
      created_at: new Date().toISOString(),
      expires_at: new Date(Date.now() + 240_000).toISOString(),
    },
  ],
  collision_matrix: [],
  recent_collisions: [
    {
      timestamp: new Date().toISOString(),
      repo_id: "demo",
      requesting_agent: "agent-beta",
      requested_scopes: ["zone:billing"],
      conflicting_lease_ids: ["lease_01"],
      conflicting_agents: ["agent-alpha"],
      overlapping_scopes: ["zone:billing"],
      provenance_hash: "abc123",
    },
  ],
  merge_order: [
    {
      rank: 1,
      pr_number: 42,
      repo_id: "demo",
      agent_ids: ["agent-alpha"],
      lease_ids: ["lease_01"],
      scopes: ["zone:billing"],
      expires_at: new Date(Date.now() + 240_000).toISOString(),
      overlap_count: 0,
      depends_on_prs: [],
      rationale: "Aucun chevauchement bloquant",
    },
  ],
  recent_provenance: [],
  chain_valid: true,
};

const DISCONNECTED_HUB_STATUS: HubStatusResponse = {
  connected: false,
  hub_url: null,
  active_leases: [],
  collision_matrix: [],
  recent_collisions: [],
  merge_order: [],
  recent_provenance: [],
};

const SAMPLE_BUNDLE: CompiledBundle = {
  project_name: "demo",
  spec_markdown: "# Spec",
  roadmap_markdown: "# Roadmap",
  tickets: [],
  generated_at: "2026-12-24T10:00:00Z",
  diagnostic_summary: {
    items: [],
    error_count: 0,
    warning_count: 0,
  },
};

const LIVE_PROVIDERS: TrackerProviderInfo[] = [
  {
    id: "linear",
    label: "Linear",
    token_env_var: "LINEAR_API_KEY",
    token_configured: true,
    offline: false,
    no_ai: false,
    supports_dry_run: true,
    default_dry_run: true,
    live_write_available: true,
    notice: "Clé LINEAR_API_KEY détectée.",
  },
  {
    id: "jira",
    label: "Jira",
    token_env_var: "JIRA_API_TOKEN",
    token_configured: false,
    offline: false,
    no_ai: false,
    supports_dry_run: true,
    default_dry_run: true,
    live_write_available: false,
    notice: "Variable JIRA_API_TOKEN manquante.",
  },
];

describe("Pillar C2 — Live routeloom-hub Radar & Real Tracker Push/Pull UI", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      surfaces: [],
      decisions: [],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      trackerLinks: [],
      featureReadiness: [],
      parityReports: [],
      statuses: {},
      layout: { nodes: {}, notes: [] },
      canvasZoneFilter: "all",
      compiledBundle: SAMPLE_BUNDLE,
      compileOnlyGaps: false,
      setToast: vi.fn(),
      refreshGraph: vi.fn().mockResolvedValue(undefined),
    });
  });

  it("CanvasView displays live Hub badge with lease & collision counts and opens HubRadarDrawer", async () => {
    const fetchStatusSpy = vi
      .spyOn(api, "fetchHubStatus")
      .mockResolvedValue(CONNECTED_HUB_STATUS);

    render(<CanvasView />);

    await waitFor(() => {
      expect(fetchStatusSpy).toHaveBeenCalled();
      expect(screen.getByText(/Hub Live · 1 lease · 1 collision/i)).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Hub Live/i }));
    const drawer = screen.getByRole("dialog", { name: /Radar routeloom-hub live/i });
    expect(within(drawer).getByText("Connecté")).toBeInTheDocument();
    const leasesSection = within(drawer).getByRole("region", { name: /Leases sémantiques actifs/i });
    expect(within(leasesSection).getByText("agent-alpha")).toBeInTheDocument();
    expect(within(leasesSection).getByText("PR #42")).toBeInTheDocument();
    expect(within(drawer).getByText(/1 collision\(s\) détectée\(s\)/i)).toBeInTheDocument();
    expect(within(drawer).getByText(/Provenance OK/i)).toBeInTheDocument();
  });

  it("HubRadarDrawer connects, handles 409 conflict on lease acquire, releases a lease, and disconnects", async () => {
    const onStatusChange = vi.fn();
    const saveCfgSpy = vi
      .spyOn(api, "saveHubConfig")
      .mockResolvedValueOnce(CONNECTED_HUB_STATUS)
      .mockResolvedValueOnce(DISCONNECTED_HUB_STATUS);
    const acquireSpy = vi
      .spyOn(api, "acquireHubLease")
      .mockResolvedValueOnce({
        ok: false,
        status: 409,
        error: "scope collision with active lease(s)",
        conflicts: [
          {
            lease_id: "lease_01",
            agent_id: "agent-alpha",
            pr_number: 42,
            overlapping_scopes: ["zone:billing"],
          },
        ],
      })
      .mockResolvedValueOnce({
        ok: true,
        status: 201,
        lease: CONNECTED_HUB_STATUS.active_leases[0],
      });
    const releaseSpy = vi
      .spyOn(api, "releaseHubLease")
      .mockResolvedValue({ deleted: true, lease_id: "lease_01" });
    vi.spyOn(api, "fetchHubStatus").mockResolvedValue(CONNECTED_HUB_STATUS);

    const { rerender } = render(
      <HubRadarDrawer
        open
        status={DISCONNECTED_HUB_STATUS}
        onStatusChange={onStatusChange}
        onClose={vi.fn()}
      />,
    );

    // Connect
    fireEvent.change(screen.getByLabelText(/URL du serveur routeloom-hub/i), {
      target: { value: "http://127.0.0.1:4780" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Connecter/i }));
    await waitFor(() => {
      expect(saveCfgSpy).toHaveBeenCalledWith("http://127.0.0.1:4780");
      expect(onStatusChange).toHaveBeenCalledWith(CONNECTED_HUB_STATUS);
    });

    // Rerender with connected status
    rerender(
      <HubRadarDrawer
        open
        status={CONNECTED_HUB_STATUS}
        onStatusChange={onStatusChange}
        onClose={vi.fn()}
      />,
    );

    // Acquire overlapping lease -> shows 409 collision
    fireEvent.change(screen.getByLabelText("Agent ID"), { target: { value: "agent-beta" } });
    fireEvent.change(screen.getByLabelText("Scopes"), { target: { value: "zone:billing" } });
    fireEvent.change(screen.getByLabelText("Numéro de PR"), { target: { value: "43" } });
    fireEvent.click(screen.getByRole("button", { name: /Acquérir le lease/i }));

    await waitFor(() => {
      expect(acquireSpy).toHaveBeenCalledWith({
        agent_id: "agent-beta",
        scopes: ["zone:billing"],
        ttl_seconds: 300,
        pr_number: 43,
      });
      expect(screen.getByText(/Conflit 409/i)).toBeInTheDocument();
      expect(screen.getByText(/agent-alpha \(PR #42\)/i)).toBeInTheDocument();
    });

    // Non-overlapping acquire -> 201 OK clears error
    fireEvent.change(screen.getByLabelText("Scopes"), { target: { value: "zone:settings" } });
    fireEvent.click(screen.getByRole("button", { name: /Acquérir le lease/i }));
    await waitFor(() => {
      expect(acquireSpy).toHaveBeenCalledTimes(2);
    });

    // Release active lease
    fireEvent.click(screen.getByRole("button", { name: /Libérer agent-alpha/i }));
    await waitFor(() => {
      expect(releaseSpy).toHaveBeenCalledWith("lease_01");
    });

    // Disconnect
    fireEvent.click(screen.getByRole("button", { name: /Déconnecter/i }));
    await waitFor(() => {
      expect(saveCfgSpy).toHaveBeenLastCalledWith(null);
      expect(onStatusChange).toHaveBeenLastCalledWith(DISCONNECTED_HUB_STATUS);
    });
  });

  it("SpecsExportView shows live tracker status, pushes live, pulls statuses, and disables unavailable providers", async () => {
    const refreshGraph = vi.fn().mockResolvedValue(undefined);
    const setToast = vi.fn();
    useStudioStore.setState({ refreshGraph, setToast });

    vi.spyOn(api, "fetchCompiledSpec").mockResolvedValue(SAMPLE_BUNDLE);
    vi.spyOn(api, "fetchTrackerProviders").mockResolvedValue(LIVE_PROVIDERS);
    const syncSpy = vi.spyOn(api, "syncTracker").mockResolvedValue({
      plan: {
        provider: "linear",
        dry_run: false,
        to_create: [],
        to_update: [],
        markdown: "# Live plan",
      },
      payload: {},
      live_executed: true,
      live_refused: false,
      created_links: [],
    });
    const pullSpy = vi.spyOn(api, "pullTrackerStatus").mockResolvedValue({
      provider: "linear",
      updated_count: 2,
      checked_count: 3,
      links: [],
      live_executed: true,
      live_refused: false,
    });

    render(<SpecsExportView />);

    const section = screen.getByRole("region", {
      name: /Synchronisation Multi-Trackers/i,
    });

    await waitFor(() => {
      expect(within(section).getByText("LINEAR_API_KEY")).toBeInTheDocument();
      expect(within(section).getByText("Live prêt")).toBeInTheDocument();
      expect(within(section).getByText("Clé LINEAR_API_KEY détectée.")).toBeInTheDocument();
    });

    const pushBtn = within(section).getByRole("button", { name: /Synchroniser en live/i });
    const pullBtn = within(section).getByRole("button", { name: /Tirer les statuts \(Pull\)/i });
    expect(pushBtn).not.toBeDisabled();
    expect(pullBtn).not.toBeDisabled();

    fireEvent.click(pushBtn);
    await waitFor(() => {
      expect(syncSpy).toHaveBeenCalledWith("linear", false);
      expect(refreshGraph).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(pullBtn);
    await waitFor(() => {
      expect(pullSpy).toHaveBeenCalledWith("linear");
      expect(refreshGraph).toHaveBeenCalledTimes(2);
      expect(setToast).toHaveBeenCalledWith(
        expect.stringContaining("2 mis à jour sur 3"),
      );
    });

    // Switch to unavailable provider -> live controls disabled
    fireEvent.click(within(section).getByRole("button", { name: "Jira" }));
    expect(within(section).getByText("JIRA_API_TOKEN")).toBeInTheDocument();
    expect(within(section).getByText("Variable JIRA_API_TOKEN manquante.")).toBeInTheDocument();
    expect(within(section).getByRole("button", { name: /Synchroniser en live/i })).toBeDisabled();
    expect(within(section).getByRole("button", { name: /Tirer les statuts \(Pull\)/i })).toBeDisabled();
  });
});
