import { create } from "zustand";
import type {
  BlastRadiusReport,
  CanvasLayout,
  DaemonEvent,
  Decision,
  DiagnosticReport,
  Persona,
  Scenario,
  StaleStatus,
  Surface,
} from "../generated";
import { api, type ProposalListItem, type ScanResponse, type SupersedePayload } from "../api/client";

export type ActiveTab = "canvas" | "decisions" | "matrix" | "wireframe" | "scenarios";

export interface StudioState {
  decisions: Decision[];
  surfaces: Surface[];
  personas: Persona[];
  scenarios: Scenario[];
  statuses: Record<string, StaleStatus>;
  missingRefs: string[];
  layout: CanvasLayout;
  proposals: ProposalListItem[];
  diagnostics: DiagnosticReport | null;
  activeTab: ActiveTab;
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
  refreshGraph: () => Promise<void>;
  refreshProposals: () => Promise<void>;
  handleSseEvent: (event: DaemonEvent) => void;
  setActiveTab: (tab: ActiveTab) => void;
  openWireframeForSurface: (surfaceId: string) => void;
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

  runScan: () => Promise<ScanResponse | null>;
  updateNodePosition: (id: string, x: number, y: number) => Promise<void>;
  createSurface: (surface: Surface) => Promise<Surface>;
  updateSurface: (surface: Surface) => Promise<Surface>;
  reconcileSurface: (id: string) => Promise<void>;
  createPersona: (persona: Persona) => Promise<Persona>;
  updatePersona: (persona: Persona) => Promise<Persona>;
  deletePersona: (id: string) => Promise<void>;
  createScenario: (scenario: Scenario) => Promise<Scenario>;
  updateScenario: (scenario: Scenario) => Promise<Scenario>;
  deleteScenario: (id: string) => Promise<void>;
  createDecision: (decision: Decision) => Promise<Decision>;
  updateDecision: (decision: Decision) => Promise<Decision>;
  simulateBlastRadius: (decisionId: string) => Promise<void>;
  clearBlastRadius: () => void;
  supersedeDecision: (decisionId: string, payload: SupersedePayload) => Promise<void>;
  acceptProposal: (proposalId: string) => Promise<void>;
  rejectProposal: (proposalId: string, reason?: string) => Promise<void>;
  stageProposal: (proposalId: string) => Promise<void>;
  copyContextPack: (targetId?: string | null) => Promise<void>;
}

const CROCKFORD = "0123456789abcdefghjkmnpqrstvwxyz";

export function generateUlidId(prefix: "dec" | "surf" | "prop" | "pers" | "scen"): string {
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
  statuses: {},
  missingRefs: [],
  layout: { nodes: {} },
  proposals: [],
  diagnostics: null,
  activeTab: "canvas",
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
      const [graph, proposals, diagnostics] = await Promise.all([
        api.fetchGraph(),
        api.fetchProposals(),
        api.fetchCheck("all"),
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
        statuses,
        missingRefs: graph.missing_refs,
        layout: graph.layout,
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

  refreshGraph: async () => {
    try {
      const [graph, diagnostics] = await Promise.all([
        api.fetchGraph(),
        api.fetchCheck("all"),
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
        statuses,
        missingRefs: graph.missing_refs,
        layout: graph.layout,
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
  openWireframeForSurface: (surfaceId) =>
    set({ selectedId: surfaceId, activeTab: "wireframe", inspectorOpen: false }),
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

  runScan: async () => {
    try {
      const res = await api.runScan();
      set({
        lastScanResult: res,
        toast: `Scan terminé : ${res.scan.surfaces.length} route(s) détectée(s).`,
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
    };
    set({ layout: nextLayout });
    try {
      await api.saveLayout(nextLayout);
    } catch (err) {
      set({ error: err instanceof Error ? err.message : "Impossible d'enregistrer le layout" });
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
