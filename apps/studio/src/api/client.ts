import type {
  AgentOpsMetrics,
  AgentOpsRun,
  ApprovedRegistryEntry,
  AuditReport,
  BlastRadiusReport,
  BusinessRule,
  CanvasLayout,
  CompiledBundle,
  ContractVerifyReport,
  DaemonEvent,
  Decision,
  DesignContract,
  DiagnosticReport,
  DomainObject,
  DomProbeFinding,
  EntityStatusSummary,
  ExternalAuditFinding,
  ExternalAuditFormat,
  ExternalToolRunOutcome,
  ExternalToolStatus,
  FeatureImplementationContract,
  FeatureReadinessSummary,
  FeatureSlicePlan,
  FocusedContextPack,
  GeneratedTicket,
  GraphDiffReport,
  MacroIndexPack,
  PageGrillQuestion,
  PageIaBlueprint,
  PageImplementationContract,
  Persona,
  Proposal,
  ProposalDuelRequest,
  RatchetReport,
  RedesignParityReport,
  Scenario,
  Surface,
  SurfaceSignal,
  TrackerLink,
  UserPreferences,
  WaveDigestItem,
} from "../generated";

export interface PromoteZoneResponse {
  zone: string;
  promoted_count: number;
  surface_ids?: string[];
}

export interface ProbeRunReport {
  url: string;
  viewport_mobile_overflow_px: number;
  viewport_desktop_overflow_px: number;
  findings: DomProbeFinding[];
  duration_ms: number;
  engine?: string;
}

export interface ExternalToolsResponse {
  tools: ExternalToolStatus[];
  stored_findings_count: number;
  stored_tools: string[];
  axe_core_available: boolean;
}

export interface ImportExternalAuditResponse {
  imported_count: number;
  total_stored: number;
  findings: ExternalAuditFinding[];
}

export interface DetectedStack {
  has_js_ts: boolean;
  has_pnpm: boolean;
  has_rust: boolean;
  has_supabase_migrations: boolean;
  has_playwright: boolean;
}

export interface CiTemplatesPreview {
  detected_stack: DetectedStack;
  workflow_path: string;
  workflow_content: string;
  workflow_exists: boolean;
  codeowners_path: string;
  codeowners_content: string;
  codeowners_exists: boolean;
  codeowners_protects_routeloom: boolean;
}

export interface CiApplyResult {
  workflow_written: boolean;
  codeowners_written: boolean;
  workflow_path: string;
  codeowners_path: string;
  skipped: string[];
}

export interface PlaywrightImportResponse {
  runner: string;
  total_tests: number;
  passed: number;
  failed: number;
  flaky: number;
  skipped: number;
  signals_ingested: number;
  updated_surfaces: number;
  unmatched_count: number;
  external_findings_added: number;
  surface_ids: string[];
}

export interface SentryPullResponse {
  dry_run: boolean;
  issues_fetched: number;
  signals_ingested: number;
  updated_surfaces: number;
  unmatched_count: number;
  preview_items: ProdSignalItem[];
}

export interface IntegrationsOverviewResponse {
  audit_tools: ExternalToolsResponse;
  ai: AiConfigView;
  trackers: TrackerProviderInfo[];
  tracker_links_count: number;
  hub: HubStatusResponse;
  ci_and_prod: {
    has_workflow: boolean;
    has_codeowners: boolean;
    codeowners_protects_routeloom: boolean;
    ci_signals_count: number;
    sentry_signals_count: number;
    detected_stack: DetectedStack;
  };
  mcp: {
    readonly_tools_count: number;
    propose_tools_count: number;
    repo_root: string;
    claude_code_json: string;
    antigravity_json: string;
  };
}

export interface RunExternalToolsResponse {
  outcomes: ExternalToolRunOutcome[];
  total_findings: number;
  report: AuditReport;
}

export type PreviewSimulationMode =
  | "normal"
  | "loading"
  | "error_500"
  | "unauthorized_403";

export interface PreviewProfile {
  id: string;
  name: string;
  persona_id?: string | null;
  upstream_origin: string;
  simulation_mode: PreviewSimulationMode;
  cookie_count: number;
  updated_at: string;
}

export interface PreviewProfileInput {
  id: string;
  name: string;
  persona_id?: string | null;
  upstream_origin: string;
  simulation_mode?: PreviewSimulationMode;
}

export interface LinearExportResponse {
  dry_run: true;
  ticket_count: number;
  linear_json: unknown;
}

export interface PiiFieldFinding {
  object_id: string;
  object_name: string;
  table_name?: string | null;
  field_name: string;
  category: string;
  legal_basis_hint: string;
  rls_enabled: boolean;
}

export interface ComplianceReport {
  project_name: string;
  pii_fields: PiiFieldFinding[];
  pii_without_rls_count: number;
  total_objects: number;
  rls_coverage_pct: number;
  active_decisions: number;
  rule_count: number;
  frameworks: string[];
  audit_trail_markdown: string;
}

export type ProdSignalSource = "sentry" | "lcp" | "ci" | "analytics";

export interface ProdSignalItem {
  route_pattern?: string;
  surface_id?: string;
  rule_code?: string;
  scenario_code?: string;
  severity: string;
  summary: string;
  count: number;
  cost_cents?: number;
}

export interface ProdSignalsIngestPayload {
  source: ProdSignalSource;
  items: ProdSignalItem[];
}

export interface ProdSignalsIngestResponse {
  updated_surfaces: number;
  unmatched_count: number;
}

export type TrackerSyncProviderId = "linear" | "github" | "jira";

export interface TrackerProviderInfo {
  id: TrackerSyncProviderId;
  label: string;
  token_env_var: string;
  token_configured: boolean;
  offline: boolean;
  no_ai: boolean;
  supports_dry_run: boolean;
  default_dry_run: boolean;
  live_write_available: boolean;
  notice?: string;
}

export interface TrackerSyncPlan {
  provider: TrackerSyncProviderId;
  dry_run: boolean;
  to_create: GeneratedTicket[];
  to_update: TrackerLink[];
  markdown: string;
}

export interface TrackerSyncResponse {
  plan: TrackerSyncPlan;
  payload: unknown;
  live_executed?: boolean;
  live_refused: boolean;
  created_links?: TrackerLink[];
  notice?: string;
}

export interface TrackerPullResponse {
  provider: TrackerSyncProviderId;
  updated_count: number;
  checked_count: number;
  links: TrackerLink[];
  live_executed: boolean;
  live_refused: boolean;
  notice?: string;
}

export interface HubLease {
  lease_id: string;
  agent_id: string;
  repo_id: string;
  scopes: string[];
  ttl_seconds: number;
  pr_number?: number | null;
  contract_hash?: string | null;
  created_at: string;
  expires_at: string;
}

export interface HubCollisionMatrixEntry {
  lease_a: string;
  lease_b: string;
  agent_a: string;
  agent_b: string;
  repo_id: string;
  overlapping_scopes: string[];
}

export interface HubRecentCollision {
  timestamp: string;
  repo_id: string;
  requesting_agent: string;
  requested_scopes: string[];
  conflicting_lease_ids: string[];
  conflicting_agents: string[];
  overlapping_scopes: string[];
  provenance_hash: string;
}

export interface HubMergeOrderEntry {
  rank: number;
  pr_number: number;
  repo_id: string;
  agent_ids: string[];
  lease_ids: string[];
  scopes: string[];
  expires_at: string;
  overlap_count: number;
  depends_on_prs: number[];
  rationale: string;
}

export interface HubProvenanceEvent {
  seq: number;
  timestamp: string;
  event_type: string;
  agent_id: string;
  lease_id?: string | null;
  pr_number?: number | null;
  scopes: string[];
  event_hash: string;
}

export interface HubStatusResponse {
  connected: boolean;
  hub_url?: string | null;
  repo_id?: string | null;
  active_leases: HubLease[];
  collision_matrix: HubCollisionMatrixEntry[];
  recent_collisions: HubRecentCollision[];
  merge_order: HubMergeOrderEntry[];
  recent_provenance: HubProvenanceEvent[];
  chain_valid?: boolean | null;
  error?: string | null;
}

export interface HubLeaseAcquireRequest {
  agent_id: string;
  repo_id?: string;
  scopes: string[];
  ttl_seconds: number;
  pr_number?: number;
}

export interface HubLeaseConflictDetail {
  lease_id: string;
  agent_id: string;
  pr_number?: number | null;
  overlapping_scopes: string[];
}

export interface HubLeaseAcquireResult {
  ok: boolean;
  status: number;
  lease?: HubLease;
  conflicts?: HubLeaseConflictDetail[];
  error?: string;
}

export interface LoomPackMeta {
  id: string;
  name: string;
  description: string;
  decision_count?: number;
  rule_count?: number;
  persona_count?: number;
  object_count?: number;
  surface_count?: number;
}

export interface LoomPackApplyResult {
  pack_id: string;
  decisions_created: number;
  rules_created: number;
  personas_created: number;
  objects_created: number;
  surfaces_created: number;
  skipped_existing: number;
}

export type AiProviderKind = "openai_compatible" | "anthropic" | "cli" | "none";

export interface AiConfigInput {
  provider_kind: AiProviderKind;
  base_url: string;
  model: string;
  api_key_env: string;
  cli_binary: string;
  cli_args: string[];
}

export interface AiConfigView extends AiConfigInput {
  api_key_present: boolean;
  offline: boolean;
  no_ai: boolean;
}

export interface AiTestResponse {
  ok: boolean;
  provider: string;
  latency_ms: number;
  message: string;
}

export interface ArtDirectionPalette {
  bg: string;
  card: string;
  border: string;
  ink: string;
  muted: string;
  accent: string;
  accent_ink: string;
}

export interface ArtDirectionDirection {
  id: string;
  name: string;
  tagline: string;
  layout: string;
  palette: ArtDirectionPalette;
  font_pairing: string;
  motion_ms: number;
  rationale: string;
  fixes_rejected: string;
}

export interface ArtDirectionRequest {
  surface_id?: string;
  door?: string;
  prompt?: string;
  rejected_directions: string[];
  sliders: {
    calm_to_spectacular: number;
    warm_to_surgical: number;
    editorial_to_app: number;
  };
  reference_urls: string[];
}

export interface AiGrillResponse {
  surface_id: string;
  source: string;
  provider: string;
  questions: PageGrillQuestion[];
  note?: string;
}

export interface ArtDirectionResponse {
  source: "ai" | "maieutic-local";
  summary: string;
  rebound_note: string;
  directions: ArtDirectionDirection[];
}

export interface EnrichedRegistryEntry extends ApprovedRegistryEntry {
  package_names?: string[];
  installed?: boolean;
  installed_version?: string | null;
}

export interface LiveRegistryItem {
  name: string;
  type?: string;
  description?: string;
  install_cmd?: string;
  url?: string;
}

export interface LiveRegistriesResponse {
  source: "live" | "cache" | "local";
  items: LiveRegistryItem[];
}

export interface GraphResponse {
  decisions: Decision[];
  surfaces: Surface[];
  personas: Persona[];
  scenarios: Scenario[];
  rules?: BusinessRule[];
  objects?: DomainObject[];
  design?: DesignContract | null;
  tracker_links?: TrackerLink[];
  statuses: EntityStatusSummary[];
  missing_refs: string[];
  layout: CanvasLayout;
  parse_errors_count: number;
}

export interface ProposalListItem extends Proposal {
  origin: "local" | "staged";
  relative_path: string;
}

export interface IngestionPack {
  zones: unknown;
  objects: unknown;
  personas: unknown;
  surfaces_without_intent: unknown;
  instructions: unknown;
  estimated_tokens: number;
  [key: string]: unknown;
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
  applied?: boolean;
  sql_scan?: unknown;
  apply_summary?: Record<string, unknown>;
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
  runScan: (apply?: boolean) =>
    requestJson<ScanResponse>(apply ? "/api/scan?apply=true" : "/api/scan", {
      method: "POST",
    }),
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
  deleteSurface: (surfaceId: string) =>
    requestJson<{ deleted: string }>(`/api/surfaces/${encodeURIComponent(surfaceId)}`, {
      method: "DELETE",
    }),
  deleteDecision: (decisionId: string) =>
    requestJson<{ deleted: string }>(`/api/decisions/${encodeURIComponent(decisionId)}`, {
      method: "DELETE",
    }),
  reconcileSurface: (surfaceId: string) =>
    requestJson<Surface>(`/api/surfaces/${encodeURIComponent(surfaceId)}/reconcile`, {
      method: "POST",
    }),
  submitDomProbe: (surfaceId: string, findings: DomProbeFinding[], replace = true) =>
    requestJson<Surface>(
      `/api/surfaces/${encodeURIComponent(surfaceId)}/dom-probe?replace=${replace ? "true" : "false"}`,
      {
        method: "POST",
        body: JSON.stringify(findings),
      },
    ),
  runLiveDomProbe: (surfaceId: string, url: string) =>
    requestJson<ProbeRunReport>(
      `/api/surfaces/${encodeURIComponent(surfaceId)}/probe-run`,
      {
        method: "POST",
        body: JSON.stringify({ url }),
      },
    ),
  addSurfaceSignal: (surfaceId: string, signal: SurfaceSignal) =>
    requestJson<Surface>(`/api/surfaces/${encodeURIComponent(surfaceId)}/signals`, {
      method: "POST",
      body: JSON.stringify(signal),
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

  fetchRules: () => requestJson<BusinessRule[]>("/api/rules"),
  createRule: (rule: BusinessRule) =>
    requestJson<BusinessRule>("/api/rules", {
      method: "POST",
      body: JSON.stringify(rule),
    }),
  updateRule: (rule: BusinessRule) =>
    requestJson<BusinessRule>(`/api/rules/${encodeURIComponent(rule.id)}`, {
      method: "PUT",
      body: JSON.stringify(rule),
    }),
  deleteRule: (ruleId: string) =>
    requestJson<{ deleted: string }>(`/api/rules/${encodeURIComponent(ruleId)}`, {
      method: "DELETE",
    }),

  fetchObjects: () => requestJson<DomainObject[]>("/api/objects"),
  createObject: (object: DomainObject) =>
    requestJson<DomainObject>("/api/objects", {
      method: "POST",
      body: JSON.stringify(object),
    }),
  updateObject: (object: DomainObject) =>
    requestJson<DomainObject>(`/api/objects/${encodeURIComponent(object.id)}`, {
      method: "PUT",
      body: JSON.stringify(object),
    }),
  deleteObject: (objectId: string) =>
    requestJson<{ deleted: string }>(`/api/objects/${encodeURIComponent(objectId)}`, {
      method: "DELETE",
    }),

  fetchTrackerLinks: () => requestJson<TrackerLink[]>("/api/tracker-links"),
  createTrackerLink: (link: TrackerLink) =>
    requestJson<TrackerLink>("/api/tracker-links", {
      method: "POST",
      body: JSON.stringify(link),
    }),
  updateTrackerLink: (link: TrackerLink) =>
    requestJson<TrackerLink>(`/api/tracker-links/${encodeURIComponent(link.id)}`, {
      method: "PUT",
      body: JSON.stringify(link),
    }),
  deleteTrackerLink: (linkId: string) =>
    requestJson<{ deleted: string }>(`/api/tracker-links/${encodeURIComponent(linkId)}`, {
      method: "DELETE",
    }),

  compileSpec: (onlyGaps?: boolean) =>
    requestJson<CompiledBundle>(
      onlyGaps === undefined
        ? "/api/compile"
        : `/api/compile?only_gaps=${onlyGaps ? "true" : "false"}`,
    ),
  fetchCompiledSpec: (onlyGaps = false) =>
    requestJson<CompiledBundle>(`/api/compile?only_gaps=${onlyGaps ? "true" : "false"}`),
  fetchIngestionPack: () => requestJson<IngestionPack>("/api/packs/ingestion"),
  fetchPageIa: (surfaceId: string) =>
    requestJson<PageIaBlueprint>(`/api/surfaces/${encodeURIComponent(surfaceId)}/page-ia`),
  fetchPageIaPack: (surfaceId: string) =>
    requestJson<Record<string, unknown>>(`/api/packs/page-ia/${encodeURIComponent(surfaceId)}`),
  fetchPageContract: (surfaceId: string) =>
    requestJson<PageImplementationContract>(
      `/api/surfaces/${encodeURIComponent(surfaceId)}/page-contract`,
    ),
  fetchDesign: () => requestJson<DesignContract | null>("/api/design"),
  fetchDesignRegistries: () => requestJson<EnrichedRegistryEntry[]>("/api/design/registries"),
  fetchLiveRegistries: (query: string) =>
    requestJson<LiveRegistriesResponse>(
      `/api/design/registries/live?q=${encodeURIComponent(query)}`,
    ),
  runAiGrill: (surfaceId: string) =>
    requestJson<AiGrillResponse>("/api/ai/grill", {
      method: "POST",
      body: JSON.stringify({ surface_id: surfaceId }),
    }),
  fetchAiConfig: () => requestJson<AiConfigView>("/api/ai/config"),
  saveAiConfig: (cfg: AiConfigInput) =>
    requestJson<AiConfigView>("/api/ai/config", {
      method: "PUT",
      body: JSON.stringify(cfg),
    }),
  testAiProvider: () =>
    requestJson<AiTestResponse>("/api/ai/test", { method: "POST" }),
  generateArtDirection: (req: ArtDirectionRequest) =>
    requestJson<ArtDirectionResponse>("/api/ai/art-direction", {
      method: "POST",
      body: JSON.stringify(req),
    }),
  saveDesign: (design: DesignContract) =>
    requestJson<DesignContract>("/api/design", {
      method: "PUT",
      body: JSON.stringify(design),
    }),
  fetchParity: () => requestJson<RedesignParityReport[]>("/api/parity"),
  fetchAudit: () => requestJson<AuditReport>("/api/audit"),
  fetchExternalTools: () => requestJson<ExternalToolsResponse>("/api/tools"),
  importExternalAudit: (body: {
    format: ExternalAuditFormat;
    payload: string;
    tool_name?: string;
    url?: string;
  }) =>
    requestJson<ImportExternalAuditResponse>("/api/audit/import", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  runExternalTools: (body: { tools?: string[]; url?: string }) =>
    requestJson<RunExternalToolsResponse>("/api/audit/run-tools", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  clearExternalAudit: (tool?: string) =>
    requestJson<{ remaining: number }>(
      tool
        ? `/api/audit/external?tool=${encodeURIComponent(tool)}`
        : "/api/audit/external",
      { method: "DELETE" },
    ),
  fetchIntegrationsOverview: () =>
    requestJson<IntegrationsOverviewResponse>("/api/integrations/overview"),
  importPlaywrightReport: (body: { format: "json" | "junit"; payload: string }) =>
    requestJson<PlaywrightImportResponse>("/api/signals/playwright", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  pullSentryIssues: (body: {
    org: string;
    project: string;
    base_url?: string;
    token_env?: string;
    dry_run?: boolean;
  }) =>
    requestJson<SentryPullResponse>("/api/signals/sentry-pull", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  fetchCiPreview: () => requestJson<CiTemplatesPreview>("/api/ci/preview"),
  applyCiTemplates: (body: { owners?: string; force?: boolean }) =>
    requestJson<CiApplyResult>("/api/ci/apply", {
      method: "POST",
      body: JSON.stringify(body),
    }),
  fetchCompliance: () => requestJson<ComplianceReport>("/api/compliance"),
  ingestProdSignals: (payload: ProdSignalsIngestPayload) =>
    requestJson<ProdSignalsIngestResponse>("/api/signals/ingest", {
      method: "POST",
      body: JSON.stringify(payload),
    }),
  fetchTrackerProviders: () =>
    requestJson<TrackerProviderInfo[]>("/api/tracker/providers"),
  syncTracker: (provider: TrackerSyncProviderId, dryRun = true) =>
    requestJson<TrackerSyncResponse>("/api/tracker/sync", {
      method: "POST",
      body: JSON.stringify({ provider, dry_run: dryRun }),
    }),
  pullTrackerStatus: (provider: TrackerSyncProviderId) =>
    requestJson<TrackerPullResponse>("/api/tracker/pull", {
      method: "POST",
      body: JSON.stringify({ provider }),
    }),
  fetchHubStatus: (repoId?: string) =>
    requestJson<HubStatusResponse>(
      repoId
        ? `/api/hub/status?repo_id=${encodeURIComponent(repoId)}`
        : "/api/hub/status",
    ),
  saveHubConfig: (hubUrl: string | null) =>
    requestJson<HubStatusResponse>("/api/hub/config", {
      method: "PUT",
      body: JSON.stringify({ hub_url: hubUrl }),
    }),
  acquireHubLease: async (
    req: HubLeaseAcquireRequest,
  ): Promise<HubLeaseAcquireResult> => {
    const res = await fetch("/api/hub/leases", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    });
    const body = (await res.json().catch(() => ({}))) as {
      error?: string;
      lease?: HubLease;
      conflicts?: HubLeaseConflictDetail[];
    };
    if (res.ok) {
      return { ok: true, status: res.status, lease: body.lease };
    }
    return {
      ok: false,
      status: res.status,
      conflicts: body.conflicts,
      error: body.error ?? `HTTP ${res.status}`,
    };
  },
  releaseHubLease: (leaseId: string) =>
    requestJson<{ deleted: boolean; lease_id: string }>(
      `/api/hub/leases/${encodeURIComponent(leaseId)}`,
      { method: "DELETE" },
    ),
  fetchLoomPacks: () => requestJson<LoomPackMeta[]>("/api/loom-packs"),
  applyLoomPack: (packId: string) =>
    requestJson<LoomPackApplyResult>("/api/loom-packs/apply", {
      method: "POST",
      body: JSON.stringify({ pack_id: packId }),
    }),
  fetchPreferences: () => requestJson<UserPreferences>("/api/preferences"),
  savePreferences: (prefs: UserPreferences) =>
    requestJson<UserPreferences>("/api/preferences", {
      method: "PUT",
      body: JSON.stringify(prefs),
    }),
  fetchWaveDigests: () => requestJson<WaveDigestItem[]>("/api/wave-digests"),
  promoteZone: (zone: string) =>
    requestJson<PromoteZoneResponse>("/api/zones/promote", {
      method: "POST",
      body: JSON.stringify({ zone }),
    }),
  fetchDiff: (base = "HEAD") =>
    requestJson<GraphDiffReport>(`/api/diff?base=${encodeURIComponent(base)}`),
  fetchRatchet: (base = "HEAD") =>
    requestJson<RatchetReport>(`/api/ratchet?base=${encodeURIComponent(base)}`),
  fetchSlicePlan: (zone: string) =>
    requestJson<FeatureSlicePlan>(`/api/slice?zone=${encodeURIComponent(zone)}`),
  verifyContract: (target: string, baseHash: string) =>
    requestJson<ContractVerifyReport>(
      `/api/contracts/verify?target=${encodeURIComponent(target)}&base_hash=${encodeURIComponent(baseHash)}`,
    ),
  fetchAgentOps: () => requestJson<AgentOpsMetrics>("/api/agent-ops"),
  recordAgentOpsRun: (run: AgentOpsRun) =>
    requestJson<AgentOpsMetrics>("/api/agent-ops/runs", {
      method: "POST",
      body: JSON.stringify(run),
    }),
  submitProposalDuel: (req: ProposalDuelRequest) =>
    requestJson<Decision>("/api/proposals/duel", {
      method: "POST",
      body: JSON.stringify(req),
    }),
  fetchReadiness: () => requestJson<FeatureReadinessSummary[]>("/api/readiness"),
  fetchFeatureContract: (zone: string) =>
    requestJson<FeatureImplementationContract>(
      `/api/feature-contract?zone=${encodeURIComponent(zone)}`,
    ),
  applyFlowLayout: (zone?: string) =>
    requestJson<CanvasLayout>("/api/layout/flow", {
      method: "POST",
      body: JSON.stringify(zone ? { zone } : {}),
    }),
  exportLinearDryRun: () =>
    requestJson<LinearExportResponse>("/api/export/linear", {
      method: "POST",
      body: JSON.stringify({ dry_run: true }),
    }),

  fetchPreviewProfiles: () => requestJson<PreviewProfile[]>("/api/preview-profiles"),
  createPreviewProfile: (profile: PreviewProfileInput) =>
    requestJson<PreviewProfile>("/api/preview-profiles", {
      method: "POST",
      body: JSON.stringify(profile),
    }),
  updatePreviewProfile: (profile: PreviewProfileInput) =>
    requestJson<PreviewProfile>(`/api/preview-profiles/${encodeURIComponent(profile.id)}`, {
      method: "PUT",
      body: JSON.stringify(profile),
    }),
  deletePreviewProfile: (profileId: string) =>
    requestJson<{ deleted: string }>(`/api/preview-profiles/${encodeURIComponent(profileId)}`, {
      method: "DELETE",
    }),
  simulatePreviewProfile: (profileId: string, mode: PreviewSimulationMode) =>
    requestJson<PreviewProfile>(
      `/api/preview-profiles/${encodeURIComponent(profileId)}/simulate`,
      {
        method: "POST",
        body: JSON.stringify({ mode }),
      },
    ),
  clearPreviewCookies: (profileId: string) =>
    requestJson<PreviewProfile>(
      `/api/preview-profiles/${encodeURIComponent(profileId)}/clear-cookies`,
      { method: "POST" },
    ),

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
