import { create } from "zustand";
import type {
  AuditReport,
  BlastRadiusReport,
  BusinessRule,
  CanvasLayout,
  CanvasNote,
  CompiledBundle,
  DaemonEvent,
  Decision,
  DiagnosticReport,
  DomainObject,
  DesignContract,
  FeatureImplementationContract,
  FeatureReadinessSummary,
  GuidanceProfile,
  PageIaBlueprint,
  PageImplementationContract,
  Persona,
  RedesignParityReport,
  Scenario,
  StaleStatus,
  Surface,
  TrackerLink,
  WaveDigestItem,
} from "../generated";
import {
  api,
  type IngestionPack,
  type LinearExportResponse,
  type PreviewProfile,
  type PreviewProfileInput,
  type PreviewSimulationMode,
  type PromoteZoneResponse,
  type ProposalListItem,
  type ScanResponse,
  type SupersedePayload,
} from "../api/client";

export type ActiveTab =
  | "cockpit"
  | "audit"
  | "integrations"
  | "canvas"
  | "decisions"
  | "matrix"
  | "wireframe"
  | "scenarios"
  | "rules"
  | "specs"
  | "design";

export interface StudioState {
  decisions: Decision[];
  surfaces: Surface[];
  personas: Persona[];
  scenarios: Scenario[];
  rules: BusinessRule[];
  objects: DomainObject[];
  design: DesignContract | null;
  parityReports: RedesignParityReport[];
  featureReadiness: FeatureReadinessSummary[];
  waveDigests: WaveDigestItem[];
  auditReport: AuditReport | null;
  guidanceProfile: GuidanceProfile;
  trackerLinks: TrackerLink[];
  previewProfiles: PreviewProfile[];
  compiledBundle: CompiledBundle | null;
  compileOnlyGaps: boolean;
  activePreviewProfileId: string | null;
  focusedRuleId: string | null;
  statuses: Record<string, StaleStatus>;
  missingRefs: string[];
  layout: CanvasLayout;
  proposals: ProposalListItem[];
  diagnostics: DiagnosticReport | null;
  activeTab: ActiveTab;
  sidebarCollapsed: boolean;
  canvasZoneFilter: string;
  scanModalOpen: boolean;
  selectedId: string | null;
  inspectorOpen: boolean;
  proposalsOpen: boolean;
  commandPaletteOpen: boolean;
  blastRadius: BlastRadiusReport | null;
  activePersonaId: string | null;
  walkthroughScenarioId: string | null;
  walkthroughStepIndex: number;
  expandedSurfaceIds: Record<string, boolean>;
  lastScanResult: ScanResponse | null;
  toast: string | null;
  loading: boolean;
  error: string | null;

  loadAll: () => Promise<void>;
  loadAudit: () => Promise<void>;
  refreshGraph: () => Promise<void>;
  refreshProposals: () => Promise<void>;
  refreshPreviewProfiles: () => Promise<void>;
  handleSseEvent: (event: DaemonEvent) => void;
  setActiveTab: (tab: ActiveTab) => void;
  toggleSidebar: () => void;
  setCanvasZoneFilter: (zone: string) => void;
  openCanvasZone: (zone: string) => void;
  setScanModalOpen: (open: boolean) => void;
  openWireframeForSurface: (surfaceId: string) => void;
  openRule: (ruleId: string) => void;
  openObject: (objectId: string) => void;
  clearFocusedRule: () => void;
  setActivePreviewProfileId: (profileId: string | null) => void;
  selectEntity: (id: string | null, openInspector?: boolean) => void;
  setInspectorOpen: (open: boolean) => void;
  setProposalsOpen: (open: boolean) => void;
  setCommandPaletteOpen: (open: boolean) => void;
  setActivePersonaId: (id: string | null) => void;
  startWalkthrough: (scenarioId: string) => void;
  stepWalkthrough: (delta: -1 | 1) => void;
  setWalkthroughStepIndex: (index: number) => void;
  stopWalkthrough: () => void;
  toggleSurfaceExpanded: (id: string) => void;
  setToast: (message: string | null) => void;
  setGuidanceProfile: (profile: GuidanceProfile) => Promise<void>;
  promoteZone: (zone: string) => Promise<PromoteZoneResponse | null>;

  runScan: (apply?: boolean) => Promise<ScanResponse | null>;
  updateNodePosition: (id: string, x: number, y: number) => Promise<void>;
  addCanvasNote: (note: CanvasNote) => Promise<void>;
  updateCanvasNote: (id: string, patch: Partial<CanvasNote>) => Promise<void>;
  deleteCanvasNote: (id: string) => Promise<void>;
  createSurface: (surface: Surface) => Promise<Surface>;
  updateSurface: (surface: Surface) => Promise<Surface>;
  deleteSurface: (id: string) => Promise<void>;
  reconcileSurface: (id: string) => Promise<void>;
  createPersona: (persona: Persona) => Promise<Persona>;
  updatePersona: (persona: Persona) => Promise<Persona>;
  deletePersona: (id: string) => Promise<void>;
  createScenario: (scenario: Scenario) => Promise<Scenario>;
  updateScenario: (scenario: Scenario) => Promise<Scenario>;
  deleteScenario: (id: string) => Promise<void>;
  createRule: (rule: BusinessRule) => Promise<BusinessRule>;
  updateRule: (rule: BusinessRule) => Promise<BusinessRule>;
  deleteRule: (id: string) => Promise<void>;
  createObject: (object: DomainObject) => Promise<DomainObject>;
  updateObject: (object: DomainObject) => Promise<DomainObject>;
  deleteObject: (id: string) => Promise<void>;
  createTrackerLink: (link: TrackerLink) => Promise<TrackerLink>;
  updateTrackerLink: (link: TrackerLink) => Promise<TrackerLink>;
  deleteTrackerLink: (id: string) => Promise<void>;
  compileSpec: (onlyGaps?: boolean) => Promise<CompiledBundle | null>;
  fetchCompiledSpec: (onlyGaps?: boolean) => Promise<CompiledBundle | null>;
  fetchIngestionPack: () => Promise<IngestionPack | null>;
  fetchPageIa: (surfaceId: string) => Promise<PageIaBlueprint | null>;
  fetchPageIaPack: (surfaceId: string) => Promise<Record<string, unknown> | null>;
  fetchPageContract: (surfaceId: string) => Promise<PageImplementationContract | null>;
  copyPageContract: (surfaceId: string) => Promise<void>;
  fetchFeatureContract: (zone: string) => Promise<FeatureImplementationContract | null>;
  copyFeatureContract: (zone: string) => Promise<void>;
  applyFlowLayout: (zone?: string) => Promise<void>;
  saveDesignContract: (design: DesignContract) => Promise<DesignContract>;
  exportLinearDryRun: () => Promise<LinearExportResponse | null>;
  createPreviewProfile: (profile: PreviewProfileInput) => Promise<PreviewProfile>;
  updatePreviewProfile: (profile: PreviewProfileInput) => Promise<PreviewProfile>;
  deletePreviewProfile: (id: string) => Promise<void>;
  simulatePreviewProfile: (id: string, mode: PreviewSimulationMode) => Promise<PreviewProfile>;
  clearPreviewCookies: (id: string) => Promise<PreviewProfile>;
  createDecision: (decision: Decision) => Promise<Decision>;
  updateDecision: (decision: Decision) => Promise<Decision>;
  deleteDecision: (id: string) => Promise<void>;
  simulateBlastRadius: (decisionId: string) => Promise<void>;
  clearBlastRadius: () => void;
  supersedeDecision: (decisionId: string, payload: SupersedePayload) => Promise<void>;
  acceptProposal: (proposalId: string) => Promise<void>;
  acceptAllPersonaDrafts: () => Promise<number>;
  rejectProposal: (proposalId: string, reason?: string) => Promise<void>;
  stageProposal: (proposalId: string) => Promise<void>;
  copyContextPack: (targetId?: string | null) => Promise<void>;
}

const CROCKFORD = "0123456789abcdefghjkmnpqrstvwxyz";

export function generateUlidId(
  prefix: "dec" | "surf" | "prop" | "pers" | "scen" | "rm" | "obj" | "trk" | "note",
): string {
  // First char 0..7 keeps the 128-bit ULID valid.
  let out = "01j9";
  const bytes = new Uint8Array(22);
  if (typeof crypto !== "undefined" && crypto.getRandomValues) {
    crypto.getRandomValues(bytes);
  } else {
    for (let i = 0; i < bytes.length; i += 1) {
      bytes[i] = Math.floor(Math.random() * 256);
    }
  }
  for (let i = 0; i < 22; i += 1) {
    out += CROCKFORD[bytes[i] % 32];
  }
  return `${prefix}_${out}`;
}

export const useStudioStore = create<StudioState>((set, get) => ({
  decisions: [],
  surfaces: [],
  personas: [],
  scenarios: [],
  rules: [],
  objects: [],
  design: null,
  parityReports: [],
  featureReadiness: [],
  waveDigests: [],
  auditReport: null,
  guidanceProfile: "standard",
  trackerLinks: [],
  previewProfiles: [],
  compiledBundle: null,
  compileOnlyGaps: false,
  activePreviewProfileId: null,
  focusedRuleId: null,
  statuses: {},
  missingRefs: [],
  layout: { nodes: {}, notes: [] },
  proposals: [],
  diagnostics: null,
  activeTab: "canvas",
  sidebarCollapsed: false,
  canvasZoneFilter: "all",
  scanModalOpen: false,
  selectedId: null,
  inspectorOpen: false,
  proposalsOpen: false,
  commandPaletteOpen: false,
  blastRadius: null,
  activePersonaId: null,
  walkthroughScenarioId: null,
  walkthroughStepIndex: 0,
  expandedSurfaceIds: {},
  lastScanResult: null,
  toast: null,
  loading: false,
  error: null,

  loadAll: async () => {
    set({ loading: true, error: null });
    try {
      const [
        graph,
        proposals,
        diagnostics,
        previewProfiles,
        parityReports,
        featureReadiness,
        auditReport,
        preferences,
        waveDigests,
      ] = await Promise.all([
        api.fetchGraph(),
        api.fetchProposals(),
        api.fetchCheck("all"),
        Promise.resolve()
          .then(() => api.fetchPreviewProfiles())
          .catch(() => [] as PreviewProfile[]),
        Promise.resolve()
          .then(() => api.fetchParity())
          .catch(() => [] as RedesignParityReport[]),
        Promise.resolve()
          .then(() => api.fetchReadiness())
          .catch(() => [] as FeatureReadinessSummary[]),
        Promise.resolve()
          .then(() => api.fetchAudit())
          .catch(() => null as AuditReport | null),
        Promise.resolve()
          .then(() => api.fetchPreferences())
          .catch(() => null),
        Promise.resolve()
          .then(() => api.fetchWaveDigests())
          .catch(() => [] as WaveDigestItem[]),
      ]);
      const statuses: Record<string, StaleStatus> = {};
      for (const s of graph.statuses) {
        statuses[s.id] = s.stale;
      }
      set({
        decisions: graph.decisions,
        surfaces: graph.surfaces,
        personas: graph.personas ?? [],
        scenarios: graph.scenarios ?? [],
        rules: graph.rules ?? [],
        objects: graph.objects ?? [],
        design: graph.design ?? null,
        parityReports: Array.isArray(parityReports) ? parityReports : [],
        featureReadiness: Array.isArray(featureReadiness) ? featureReadiness : [],
        waveDigests: Array.isArray(waveDigests) ? waveDigests : [],
        auditReport,
        guidanceProfile: preferences?.guidance_profile ?? get().guidanceProfile,
        trackerLinks: graph.tracker_links ?? [],
        previewProfiles: Array.isArray(previewProfiles) ? previewProfiles : [],
        statuses,
        missingRefs: graph.missing_refs,
        layout: {
          nodes: graph.layout?.nodes ?? {},
          notes: graph.layout?.notes ?? [],
        },
        proposals,
        diagnostics,
        loading: false,
      });
    } catch (err) {
      set({
        loading: false,
        error: err instanceof Error ? err.message : "Impossible de charger le graphe",
      });
    }
  },

  loadAudit: async () => {
    try {
      const auditReport = await api.fetchAudit();
      set({ auditReport });
    } catch {
      // Keep previous audit snapshot if transient refresh fails.
    }
  },

  refreshGraph: async () => {
    try {
      const [graph, diagnostics, parityReports, featureReadiness, auditReport, waveDigests] =
        await Promise.all([
          api.fetchGraph(),
          api.fetchCheck("all"),
          Promise.resolve()
            .then(() => api.fetchParity())
            .catch(() => [] as RedesignParityReport[]),
          Promise.resolve()
            .then(() => api.fetchReadiness())
            .catch(() => [] as FeatureReadinessSummary[]),
          Promise.resolve()
            .then(() => api.fetchAudit())
            .catch(() => null as AuditReport | null),
          Promise.resolve()
            .then(() => api.fetchWaveDigests())
            .catch(() => [] as WaveDigestItem[]),
        ]);
      const statuses: Record<string, StaleStatus> = {};
      for (const s of graph.statuses) {
        statuses[s.id] = s.stale;
      }
      set({
        decisions: graph.decisions,
        surfaces: graph.surfaces,
        personas: graph.personas ?? [],
        scenarios: graph.scenarios ?? [],
        rules: graph.rules ?? [],
        objects: graph.objects ?? [],
        design: graph.design ?? null,
        parityReports: Array.isArray(parityReports) ? parityReports : [],
        featureReadiness: Array.isArray(featureReadiness) ? featureReadiness : [],
        waveDigests: Array.isArray(waveDigests) ? waveDigests : [],
        auditReport,
        trackerLinks: graph.tracker_links ?? [],
        statuses,
        missingRefs: graph.missing_refs,
        layout: {
          nodes: graph.layout?.nodes ?? {},
          notes: graph.layout?.notes ?? [],
        },
        diagnostics,
        error: null,
      });
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Erreur de synchronisation" });
    }
  },

  refreshProposals: async () => {
    try {
      const proposals = await api.fetchProposals();
      set({ proposals });
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Erreur chargement propositions" });
    }
  },

  refreshPreviewProfiles: async () => {
    try {
      const previewProfiles = await api.fetchPreviewProfiles();
      set({ previewProfiles: Array.isArray(previewProfiles) ? previewProfiles : [] });
    } catch {
      // Preview proxy profiles may be unavailable in older/mocked environments.
    }
  },

  handleSseEvent: (event) => {
    if (event.type === "graph_updated" || event.type === "layout_updated") {
      void get().refreshGraph();
    } else if (event.type === "proposal_added") {
      void get().refreshProposals();
      set({ toast: "Nouvelle proposition ajoutée en quarantaine." });
    } else if (event.type === "proposal_updated") {
      void get().refreshProposals();
    }
  },

  setActiveTab: (activeTab) => set({ activeTab }),
  toggleSidebar: () => set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
  setCanvasZoneFilter: (canvasZoneFilter) => set({ canvasZoneFilter }),
  openCanvasZone: (canvasZoneFilter) => set({ activeTab: "canvas", canvasZoneFilter }),
  setScanModalOpen: (scanModalOpen) => set({ scanModalOpen }),
  openWireframeForSurface: (surfaceId) =>
    set({ selectedId: surfaceId, activeTab: "wireframe", inspectorOpen: false }),
  openRule: (ruleId) =>
    set({ focusedRuleId: ruleId, activeTab: "rules", inspectorOpen: false }),
  openObject: (objectId) =>
    set({ focusedRuleId: objectId, activeTab: "rules", inspectorOpen: false }),
  clearFocusedRule: () => set({ focusedRuleId: null }),
  setActivePreviewProfileId: (activePreviewProfileId) => set({ activePreviewProfileId }),
  selectEntity: (selectedId, openInspector = true) =>
    set({ selectedId, inspectorOpen: Boolean(selectedId && openInspector) }),
  setInspectorOpen: (inspectorOpen) => set({ inspectorOpen }),
  setProposalsOpen: (proposalsOpen) => set({ proposalsOpen }),
  setCommandPaletteOpen: (commandPaletteOpen) => set({ commandPaletteOpen }),
  setActivePersonaId: (activePersonaId) => set({ activePersonaId }),
  startWalkthrough: (scenarioId) => {
    const scenario = get().scenarios.find((s) => s.id === scenarioId);
    if (!scenario) {
      return;
    }
    if (scenario.steps.length === 0) {
      set({
        toast: `Le scénario ${scenario.code} n'a pas encore d'étapes.`,
        activeTab: "scenarios",
      });
      return;
    }
    set((state) => ({
      activeTab: "canvas",
      inspectorOpen: false,
      walkthroughScenarioId: scenarioId,
      walkthroughStepIndex: 0,
      activePersonaId: scenario.persona_id ?? state.activePersonaId,
      toast: `Walkthrough ${scenario.code} démarré (← / → pour avancer, Échap pour quitter).`,
    }));
  },
  stepWalkthrough: (delta) =>
    set((state) => {
      if (!state.walkthroughScenarioId) {
        return state;
      }
      const scenario = state.scenarios.find((s) => s.id === state.walkthroughScenarioId);
      if (!scenario || scenario.steps.length === 0) {
        return { walkthroughScenarioId: null, walkthroughStepIndex: 0 };
      }
      const next = Math.max(
        0,
        Math.min(scenario.steps.length - 1, state.walkthroughStepIndex + delta),
      );
      return { walkthroughStepIndex: next };
    }),
  setWalkthroughStepIndex: (index) =>
    set((state) => {
      const scenario = state.scenarios.find((s) => s.id === state.walkthroughScenarioId);
      if (!scenario || scenario.steps.length === 0) {
        return { walkthroughStepIndex: 0 };
      }
      return {
        walkthroughStepIndex: Math.max(0, Math.min(scenario.steps.length - 1, index)),
      };
    }),
  stopWalkthrough: () => set({ walkthroughScenarioId: null, walkthroughStepIndex: 0 }),
  toggleSurfaceExpanded: (id) =>
    set((state) => ({
      expandedSurfaceIds: {
        ...state.expandedSurfaceIds,
        [id]: !state.expandedSurfaceIds[id],
      },
    })),
  setToast: (toast) => set({ toast }),

  setGuidanceProfile: async (profile) => {
    set({ guidanceProfile: profile });
    try {
      const saved = await api.savePreferences({ guidance_profile: profile });
      if (saved?.guidance_profile) {
        set({ guidanceProfile: saved.guidance_profile });
      }
    } catch (err) {
      set({
        error:
          err instanceof Error
            ? err.message
            : "Impossible d'enregistrer le profil d'accompagnement",
      });
    }
  },

  promoteZone: async (zone) => {
    try {
      const res = await api.promoteZone(zone);
      await get().refreshGraph();
      const count = res.promoted_count;
      set({
        toast: `Zone « ${res.zone} » promue : ${count} surface${count > 1 ? "s" : ""} passée${count > 1 ? "s" : ""} en active.`,
        error: null,
      });
      return res;
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Échec de la promotion de zone",
      });
      return null;
    }
  },

  runScan: async (apply = false) => {
    try {
      const res = await api.runScan(apply);
      if (apply) {
        await Promise.all([get().refreshGraph(), get().refreshProposals()]);
      }
      set({
        lastScanResult: res,
        toast: apply
          ? `Scan appliqué : ${res.scan.surfaces.length} route(s) synchronisée(s).`
          : `Scan terminé : ${res.scan.surfaces.length} route(s) détectée(s).`,
      });
      return res;
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Échec du scan" });
      return null;
    }
  },

  updateNodePosition: async (id, x, y) => {
    const current = get().layout;
    const prev = current.nodes[id];
    const nextLayout: CanvasLayout = {
      nodes: {
        ...current.nodes,
        [id]: {
          x,
          y,
          collapsed: prev?.collapsed ?? true,
          group: prev?.group,
        },
      },
      notes: current.notes ?? [],
    };
    set({ layout: nextLayout });
    try {
      await api.saveLayout(nextLayout);
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Impossible d'enregistrer le layout" });
    }
  },

  addCanvasNote: async (note) => {
    const current = get().layout;
    const nextLayout: CanvasLayout = {
      nodes: current.nodes,
      notes: [...(current.notes ?? []), note],
    };
    set({ layout: nextLayout });
    try {
      await api.saveLayout(nextLayout);
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Impossible d'ajouter la note" });
    }
  },

  updateCanvasNote: async (id, patch) => {
    const current = get().layout;
    const nextLayout: CanvasLayout = {
      nodes: current.nodes,
      notes: (current.notes ?? []).map((note) =>
        note.id === id ? { ...note, ...patch, id } : note,
      ),
    };
    set({ layout: nextLayout });
    try {
      await api.saveLayout(nextLayout);
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Impossible de mettre à jour la note",
      });
    }
  },

  deleteCanvasNote: async (id) => {
    const current = get().layout;
    const nextLayout: CanvasLayout = {
      nodes: current.nodes,
      notes: (current.notes ?? []).filter((note) => note.id !== id),
    };
    set({ layout: nextLayout });
    try {
      await api.saveLayout(nextLayout);
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Impossible de supprimer la note" });
    }
  },

  createSurface: async (surface) => {
    const saved = await api.createSurface(surface);
    await get().refreshGraph();
    set({ toast: `Surface « ${saved.title} » ajoutée.` });
    return saved;
  },

  updateSurface: async (surface) => {
    const saved = await api.updateSurface(surface);
    await get().refreshGraph();
    set({ toast: `Surface « ${saved.title} » enregistrée.` });
    return saved;
  },

  deleteSurface: async (id) => {
    await api.deleteSurface(id);
    const curSelected = get().selectedId;
    if (curSelected === id) {
      set({ selectedId: null, inspectorOpen: false });
    }
    await get().refreshGraph();
    set({ toast: "Surface supprimée." });
  },

  reconcileSurface: async (id) => {
    const saved = await api.reconcileSurface(id);
    await get().refreshGraph();
    set({ toast: `Surface « ${saved.title} » réconciliée.` });
  },

  createPersona: async (persona) => {
    const saved = await api.createPersona(persona);
    await get().refreshGraph();
    set({ toast: `Persona « ${saved.name} » créé.` });
    return saved;
  },

  updatePersona: async (persona) => {
    const saved = await api.updatePersona(persona);
    await get().refreshGraph();
    set({ toast: `Persona « ${saved.name} » enregistré.` });
    return saved;
  },

  deletePersona: async (id) => {
    await api.deletePersona(id);
    if (get().activePersonaId === id) {
      set({ activePersonaId: null });
    }
    await get().refreshGraph();
    set({ toast: "Persona supprimé." });
  },

  createScenario: async (scenario) => {
    const saved = await api.createScenario(scenario);
    await get().refreshGraph();
    set({ toast: `Scénario ${saved.code} créé.` });
    return saved;
  },

  updateScenario: async (scenario) => {
    const saved = await api.updateScenario(scenario);
    await get().refreshGraph();
    set({ toast: `Scénario ${saved.code} enregistré.` });
    return saved;
  },

  deleteScenario: async (id) => {
    await api.deleteScenario(id);
    if (get().walkthroughScenarioId === id) {
      set({ walkthroughScenarioId: null, walkthroughStepIndex: 0 });
    }
    await get().refreshGraph();
    set({ toast: "Scénario supprimé." });
  },

  createRule: async (rule) => {
    const saved = await api.createRule(rule);
    await get().refreshGraph();
    set({ toast: `Règle ${saved.code} créée.` });
    return saved;
  },

  updateRule: async (rule) => {
    const saved = await api.updateRule(rule);
    await get().refreshGraph();
    set({ toast: `Règle ${saved.code} enregistrée.` });
    return saved;
  },

  deleteRule: async (id) => {
    await api.deleteRule(id);
    if (get().focusedRuleId === id) {
      set({ focusedRuleId: null });
    }
    await get().refreshGraph();
    set({ toast: "Règle métier supprimée." });
  },

  createObject: async (object) => {
    const saved = await api.createObject(object);
    await get().refreshGraph();
    set({ toast: `Objet « ${saved.name} » créé.` });
    return saved;
  },

  updateObject: async (object) => {
    const saved = await api.updateObject(object);
    await get().refreshGraph();
    set({ toast: `Objet « ${saved.name} » enregistré.` });
    return saved;
  },

  deleteObject: async (id) => {
    await api.deleteObject(id);
    await get().refreshGraph();
    set({ toast: "Objet métier supprimé." });
  },

  createTrackerLink: async (link) => {
    const saved = await api.createTrackerLink(link);
    await get().refreshGraph();
    set({ toast: `Ticket ${saved.ticket_key} lié.` });
    return saved;
  },

  updateTrackerLink: async (link) => {
    const saved = await api.updateTrackerLink(link);
    await get().refreshGraph();
    set({ toast: `Ticket ${saved.ticket_key} mis à jour.` });
    return saved;
  },

  deleteTrackerLink: async (id) => {
    await api.deleteTrackerLink(id);
    await get().refreshGraph();
    set({ toast: "Lien de traçabilité supprimé." });
  },

  fetchCompiledSpec: async (onlyGaps) => {
    const effectiveOnlyGaps = onlyGaps ?? get().compileOnlyGaps;
    try {
      const bundle = await api.fetchCompiledSpec(effectiveOnlyGaps);
      set({
        compiledBundle: bundle,
        compileOnlyGaps: effectiveOnlyGaps,
        error: null,
      });
      return bundle;
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Échec de la compilation" });
      return null;
    }
  },

  compileSpec: async (onlyGaps) => get().fetchCompiledSpec(onlyGaps),

  fetchIngestionPack: async () => {
    try {
      const pack = await api.fetchIngestionPack();
      set({ error: null });
      return pack;
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Échec du chargement du Pack d'ingestion",
      });
      return null;
    }
  },

  fetchPageIa: async (surfaceId) => {
    try {
      return await api.fetchPageIa(surfaceId);
    } catch {
      return null;
    }
  },

  fetchPageIaPack: async (surfaceId) => {
    try {
      const pack = await api.fetchPageIaPack(surfaceId);
      set({ error: null });
      return pack;
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Échec du chargement du Pack Page IA",
      });
      return null;
    }
  },

  fetchPageContract: async (surfaceId) => {
    try {
      const contract = await api.fetchPageContract(surfaceId);
      set({ error: null });
      return contract;
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Échec du chargement du Contrat de Page",
      });
      return null;
    }
  },

  copyPageContract: async (surfaceId) => {
    const contract = await get().fetchPageContract(surfaceId);
    if (!contract) {
      return;
    }
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(contract.markdown);
    }
    set({
      toast: `Contrat de Page copié (${contract.estimated_tokens} tokens).`,
    });
  },

  fetchFeatureContract: async (zone) => {
    try {
      const contract = await api.fetchFeatureContract(zone);
      set({ error: null });
      return contract;
    } catch (err) {
      set({
        error:
          err instanceof Error ? err.message : "Échec du chargement du Contrat de Feature",
      });
      return null;
    }
  },

  copyFeatureContract: async (zone) => {
    const contract = await get().fetchFeatureContract(zone);
    if (!contract) {
      return;
    }
    if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(contract.markdown);
    }
    set({
      toast: `Contrat Feature « ${zone} » copié (${contract.estimated_tokens} tokens).`,
    });
  },

  applyFlowLayout: async (zone) => {
    try {
      const layout = await api.applyFlowLayout(zone);
      set({
        layout,
        toast: zone
          ? `Zone « ${zone} » réorganisée en flux gauche → droite.`
          : "Canvas réorganisé en flux gauche → droite.",
        error: null,
      });
    } catch (err) {
      set({
        error: err instanceof Error ? err.message : "Échec de la réorganisation en flux",
      });
    }
  },

  saveDesignContract: async (design) => {
    const saved = await api.saveDesign(design);
    set({ design: saved, toast: "Contrat Design System enregistré." });
    return saved;
  },

  exportLinearDryRun: async () => {
    try {
      const res = await api.exportLinearDryRun();
      set({
        toast: `Export Linear prêt (${res.ticket_count} ticket${res.ticket_count > 1 ? "s" : ""}).`,
        error: null,
      });
      return res;
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Échec de l'export Linear" });
      return null;
    }
  },

  createPreviewProfile: async (profile) => {
    const saved = await api.createPreviewProfile(profile);
    set((state) => ({
      previewProfiles: [...state.previewProfiles.filter((p) => p.id !== saved.id), saved],
      activePreviewProfileId: saved.id,
      toast: `Profil de preview « ${saved.name} » créé.`,
    }));
    return saved;
  },

  updatePreviewProfile: async (profile) => {
    const saved = await api.updatePreviewProfile(profile);
    set((state) => ({
      previewProfiles: state.previewProfiles.map((p) => (p.id === saved.id ? saved : p)),
      toast: `Profil « ${saved.name} » mis à jour.`,
    }));
    return saved;
  },

  deletePreviewProfile: async (id) => {
    await api.deletePreviewProfile(id);
    set((state) => ({
      previewProfiles: state.previewProfiles.filter((p) => p.id !== id),
      activePreviewProfileId:
        state.activePreviewProfileId === id ? null : state.activePreviewProfileId,
      toast: "Profil de preview supprimé.",
    }));
  },

  simulatePreviewProfile: async (id, mode) => {
    const saved = await api.simulatePreviewProfile(id, mode);
    set((state) => ({
      previewProfiles: state.previewProfiles.map((p) => (p.id === saved.id ? saved : p)),
      toast: `Simulation : ${mode}`,
    }));
    return saved;
  },

  clearPreviewCookies: async (id) => {
    const saved = await api.clearPreviewCookies(id);
    set((state) => ({
      previewProfiles: state.previewProfiles.map((p) => (p.id === saved.id ? saved : p)),
      toast: "Session du profil effacée.",
    }));
    return saved;
  },

  createDecision: async (decision) => {
    const saved = await api.createDecision(decision);
    await get().refreshGraph();
    set({ toast: `Décision ${saved.code} enregistrée.` });
    return saved;
  },

  updateDecision: async (decision) => {
    const saved = await api.updateDecision(decision);
    await get().refreshGraph();
    set({ toast: `Décision ${saved.code} mise à jour.` });
    return saved;
  },

  deleteDecision: async (id) => {
    await api.deleteDecision(id);
    if (get().selectedId === id) {
      set({ selectedId: null, inspectorOpen: false });
    }
    await get().refreshGraph();
    set({ toast: "Décision supprimée." });
  },

  simulateBlastRadius: async (decisionId) => {
    const report = await api.simulateBlastRadius(decisionId);
    set({
      blastRadius: report,
      toast: `Impact simulé : ${report.total} élément(s) à réconcilier.`,
    });
  },

  clearBlastRadius: () => set({ blastRadius: null }),

  supersedeDecision: async (decisionId, payload) => {
    const res = await api.supersedeDecision(decisionId, payload);
    set({ blastRadius: null, selectedId: res.replacement.id });
    await get().refreshGraph();
    set({ toast: `Décision remplacée par ${res.replacement.code}.` });
  },

  acceptProposal: async (proposalId) => {
    await api.acceptProposal(proposalId);
    await Promise.all([get().refreshProposals(), get().refreshGraph()]);
    set({ toast: "Proposition acceptée et intégrée." });
  },

  acceptAllPersonaDrafts: async () => {
    const personaDrafts = get().proposals.filter(
      (p) => p.state === "pending" && p.kind === "persona_draft",
    );
    if (personaDrafts.length === 0) {
      return 0;
    }
    let accepted = 0;
    const errors: string[] = [];
    for (const draft of personaDrafts) {
      try {
        await api.acceptProposal(draft.id);
        accepted += 1;
      } catch (err) {
        errors.push(
          `${draft.title}: ${err instanceof Error ? err.message : "échec d'acceptation"}`,
        );
      }
    }
    await Promise.all([get().refreshProposals(), get().refreshGraph()]);
    if (errors.length > 0) {
      set({
        error: `Certains rôles n'ont pas pu être acceptés (${errors.length}) : ${errors[0]}`,
        toast:
          accepted > 0
            ? `${accepted} rôle(s) accepté(s), ${errors.length} erreur(s).`
            : null,
      });
    } else {
      set({
        toast: `${accepted} rôle${accepted > 1 ? "s" : ""} détecté${accepted > 1 ? "s" : ""} accepté${accepted > 1 ? "s" : ""}.`,
        error: null,
      });
    }
    return accepted;
  },

  rejectProposal: async (proposalId, reason) => {
    await api.rejectProposal(proposalId, reason);
    await get().refreshProposals();
    set({ toast: "Proposition rejetée." });
  },

  stageProposal: async (proposalId) => {
    await api.stageProposal(proposalId);
    await get().refreshProposals();
    set({ toast: "Proposition promue pour revue PR." });
  },

  copyContextPack: async (targetId) => {
    const target = targetId ?? get().selectedId;
    try {
      const pack = target
        ? await api.fetchFocusedPack(target, 3000)
        : await api.fetchMacroPack();
      const text = JSON.stringify(pack, null, 2);
      if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(text);
      }
      const level = target ? "N2" : "N1";
      set({ toast: `Pack ${level} copié (${pack.estimated_tokens} tokens).` });
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Échec de copie du Pack" });
    }
  },
}));
