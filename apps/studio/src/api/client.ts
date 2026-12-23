import type {
  BlastRadiusReport,
  CanvasLayout,
  DaemonEvent,
  Decision,
  DiagnosticReport,
  EntityStatusSummary,
  FocusedContextPack,
  MacroIndexPack,
  Persona,
  Proposal,
  Scenario,
  Surface,
} from "../generated";

export interface GraphResponse {
  decisions: Decision[];
  surfaces: Surface[];
  personas: Persona[];
  scenarios: Scenario[];
  statuses: EntityStatusSummary[];
  missing_refs: string[];
  layout: CanvasLayout;
  parse_errors_count: number;
}

export interface ProposalListItem extends Proposal {
  origin: "local" | "staged";
  relative_path: string;
}

export interface ScanResponse {
  scan: {
    scanner_name: string;
    surfaces: Array<{
      title: string;
      route_pattern: string;
      entry_file: string;
      fingerprint: string;
      states: Record<string, string>;
      overlays: string[];
    }>;
    warnings: Array<{ path?: string; message: string }>;
    scanned_files: number;
    skipped_files: number;
  };
  diff: {
    new_surfaces: Array<{ title: string; route_pattern: string }>;
    updated_surfaces: Array<{ surface_id: string; route_pattern: string }>;
    missing_from_code: string[];
    unchanged_count: number;
  };
}

export interface SupersedePayload {
  code: string;
  title: string;
  statement: string;
  rationale: string;
  alternatives_rejected: string[];
  depends_on: string[];
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  if (init?.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const res = await fetch(url, {
    credentials: "same-origin",
    ...init,
    headers,
  });
  if (!res.ok) {
    let message = `HTTP ${res.status}`;
    try {
      const payload = (await res.json()) as { error?: string };
      if (payload.error) {
        message = payload.error;
      }
    } catch {
      // keep fallback message
    }
    throw new Error(message);
  }
  return (await res.json()) as T;
}

export const api = {
  fetchGraph: () => requestJson<GraphResponse>("/api/graph"),
  runScan: () => requestJson<ScanResponse>("/api/scan", { method: "POST" }),
  fetchCheck: (scope = "all") =>
    requestJson<DiagnosticReport>(`/api/check?scope=${encodeURIComponent(scope)}`),

  createDecision: (decision: Decision) =>
    requestJson<Decision>("/api/decisions", {
      method: "POST",
      body: JSON.stringify(decision),
    }),
  updateDecision: (decision: Decision) =>
    requestJson<Decision>(`/api/decisions/${encodeURIComponent(decision.id)}`, {
      method: "PUT",
      body: JSON.stringify(decision),
    }),
  simulateBlastRadius: (decisionId: string) =>
    requestJson<BlastRadiusReport>(
      `/api/decisions/${encodeURIComponent(decisionId)}/blast-radius`,
      { method: "POST" },
    ),
  supersedeDecision: (decisionId: string, payload: SupersedePayload) =>
    requestJson<{ superseded: Decision; replacement: Decision }>(
      `/api/decisions/${encodeURIComponent(decisionId)}/supersede`,
      { method: "POST", body: JSON.stringify(payload) },
    ),

  createSurface: (surface: Surface) =>
    requestJson<Surface>("/api/surfaces", {
      method: "POST",
      body: JSON.stringify(surface),
    }),
  updateSurface: (surface: Surface) =>
    requestJson<Surface>(`/api/surfaces/${encodeURIComponent(surface.id)}`, {
      method: "PUT",
      body: JSON.stringify(surface),
    }),
  reconcileSurface: (surfaceId: string) =>
    requestJson<Surface>(`/api/surfaces/${encodeURIComponent(surfaceId)}/reconcile`, {
      method: "POST",
    }),

  createPersona: (persona: Persona) =>
    requestJson<Persona>("/api/personas", {
      method: "POST",
      body: JSON.stringify(persona),
    }),
  updatePersona: (persona: Persona) =>
    requestJson<Persona>(`/api/personas/${encodeURIComponent(persona.id)}`, {
      method: "PUT",
      body: JSON.stringify(persona),
    }),
  deletePersona: (personaId: string) =>
    requestJson<{ deleted: string }>(`/api/personas/${encodeURIComponent(personaId)}`, {
      method: "DELETE",
    }),

  createScenario: (scenario: Scenario) =>
    requestJson<Scenario>("/api/scenarios", {
      method: "POST",
      body: JSON.stringify(scenario),
    }),
  updateScenario: (scenario: Scenario) =>
    requestJson<Scenario>(`/api/scenarios/${encodeURIComponent(scenario.id)}`, {
      method: "PUT",
      body: JSON.stringify(scenario),
    }),
  deleteScenario: (scenarioId: string) =>
    requestJson<{ deleted: string }>(`/api/scenarios/${encodeURIComponent(scenarioId)}`, {
      method: "DELETE",
    }),

  saveLayout: (layout: CanvasLayout) =>
    requestJson<CanvasLayout>("/api/layout", {
      method: "PUT",
      body: JSON.stringify(layout),
    }),

  fetchProposals: () => requestJson<ProposalListItem[]>("/api/proposals"),
  acceptProposal: (proposalId: string) =>
    requestJson<Proposal>(`/api/proposals/${encodeURIComponent(proposalId)}/accept`, {
      method: "POST",
    }),
  rejectProposal: (proposalId: string, reason?: string) =>
    requestJson<Proposal>(`/api/proposals/${encodeURIComponent(proposalId)}/reject`, {
      method: "POST",
      body: JSON.stringify({ reason }),
    }),
  stageProposal: (proposalId: string) =>
    requestJson<{ proposal_id: string; staged_path: string }>(
      `/api/proposals/${encodeURIComponent(proposalId)}/stage`,
      { method: "POST" },
    ),

  fetchMacroPack: () => requestJson<MacroIndexPack>("/api/packs/macro"),
  fetchFocusedPack: (targetId: string, budget = 3000) =>
    requestJson<FocusedContextPack>(
      `/api/packs/focused?target=${encodeURIComponent(targetId)}&budget=${budget}`,
    ),

  subscribeEvents: (onEvent: (event: DaemonEvent) => void): (() => void) => {
    if (typeof EventSource === "undefined") {
      return () => {};
    }
    const source = new EventSource("/api/events", { withCredentials: true });
    const names = [
      "graph.updated",
      "layout.updated",
      "proposal.added",
      "proposal.updated",
      "scan.completed",
    ];
    const handler = (msg: MessageEvent<string>) => {
      try {
        const parsed = JSON.parse(msg.data) as DaemonEvent;
        onEvent(parsed);
      } catch {
        // ignore malformed SSE frame
      }
    };
    for (const name of names) {
      source.addEventListener(name, handler as EventListener);
    }
    return () => {
      source.close();
    };
  },
};
