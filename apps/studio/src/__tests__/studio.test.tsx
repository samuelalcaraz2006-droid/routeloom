import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { ReactFlowProvider } from "@xyflow/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CanvasView } from "../components/CanvasView";
import { CommandPalette } from "../components/CommandPalette";
import { InspectorDrawer } from "../components/InspectorDrawer";
import { MatrixView } from "../components/MatrixView";
import { ProposalsDrawer } from "../components/ProposalsDrawer";
import { RulesRlsView } from "../components/RulesRlsView";
import { ScenariosView } from "../components/ScenariosView";
import { SpecsExportView } from "../components/SpecsExportView";
import { parseMarkdownSections, SpecReadableView } from "../components/SpecReadableView";
import { SurfaceNode } from "../components/SurfaceNode";
import { ThemeToggle } from "../components/ui";
import { WelcomeView } from "../components/WelcomeView";
import { WireframeStudioView } from "../components/WireframeStudioView";
import type { PreviewProfile } from "../api/client";
import type {
  BusinessRule,
  CompiledBundle,
  Decision,
  DomainObject,
  PageIaBlueprint,
  Persona,
  Scenario,
  Surface,
  TrackerLink,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SAMPLE_SURFACE: Surface = {
  id: "surf_01j9srf0000000000000000001",
  title: "Liste des devis",
  summary: "Vue principale des devis",
  kind: "page",
  fidelity: "live_mockup",
  status: "existing",
  external_entry: false,
  object_refs: [],
  direct_object_refs: [],
  code_binding: {
    route_pattern: "/quotes",
    entry_file: "src/app/(app)/quotes/page.tsx",
    fingerprint: "abcd1234",
    origin: "scanner-nextjs",
    confidence: "exact",
  },
  states: {
    normal: "covered",
    empty: "missing",
    loading: "covered",
    error: "covered",
    unauthorized: "missing",
  },
  edges: [],
  signals: [],
  dom_probe_findings: [],
  validated_refs: {},
  created_at: "2026-12-23T12:00:00Z",
  updated_at: "2026-12-23T12:00:00Z",
  rev_hash: "1234abcd",
};

describe("RouteLoom Studio components", () => {
  beforeEach(() => {
    useStudioStore.setState({
      decisions: [],
      surfaces: [SAMPLE_SURFACE],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      trackerLinks: [],
      previewProfiles: [],
      compiledBundle: null,
      compileOnlyGaps: false,
      activePreviewProfileId: null,
      focusedRuleId: null,
      statuses: {},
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
    });
  });

  it("renders WelcomeView deterministic 5-card Grill and triggers scan", async () => {
    const createDecision = vi.fn().mockResolvedValue({
      id: "dec_01j9dec0000000000000000001",
      code: "DEC-001",
      title: "Facturation calme",
      status: "active",
      statement: "Tiroir latéral pour éditer",
      rationale: "",
      alternatives_rejected: [],
      depends_on: [],
      origin: "human",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "abcd1234",
      validated_refs: {},
    });
    const createSurface = vi.fn().mockResolvedValue(SAMPLE_SURFACE);
    const runScan = vi.fn().mockResolvedValue(null);

    useStudioStore.setState({ createDecision, createSurface, runScan });

    render(<WelcomeView />);

    fireEvent.click(screen.getByRole("button", { name: /Lancer le scan/i }));
    expect(runScan).toHaveBeenCalledTimes(1);

    for (let i = 0; i < 4; i += 1) {
      fireEvent.click(screen.getByRole("button", { name: /Carte suivante/i }));
    }
    fireEvent.click(screen.getByRole("button", { name: /Créer DEC-001 et la Surface/i }));

    await waitFor(() => {
      expect(createDecision).toHaveBeenCalledTimes(1);
      expect(createSurface).toHaveBeenCalledTimes(1);
    });
  });

  it("keeps all 5 state handles mounted on SurfaceNode and shows stale amber badge", () => {
    const { container } = render(
      <ReactFlowProvider>
        <SurfaceNode
          id={SAMPLE_SURFACE.id}
          type="surface"
          data={{
            surface: SAMPLE_SURFACE,
            isStale: true,
            isImpacted: false,
            isExpanded: false,
            onToggleExpand: vi.fn(),
            onSelect: vi.fn(),
          }}
          selected={false}
          dragging={false}
          zIndex={1}
          selectable
          deletable
          draggable
          isConnectable
          positionAbsoluteX={0}
          positionAbsoluteY={0}
        />
      </ReactFlowProvider>,
    );

    expect(screen.getByText("Liste des devis")).toBeInTheDocument();
    expect(screen.getByText("À réconcilier")).toBeInTheDocument();
    for (const key of ["normal", "empty", "loading", "error", "unauthorized"]) {
      expect(container.querySelector(`[data-handleid="state:${key}"]`)).not.toBeNull();
    }
  });

  it("supports keyboard triage (A accept, R reject) and stage in ProposalsDrawer", () => {
    const acceptProposal = vi.fn().mockResolvedValue(undefined);
    const rejectProposal = vi.fn().mockResolvedValue(undefined);
    const stageProposal = vi.fn().mockResolvedValue(undefined);

    useStudioStore.setState({
      proposalsOpen: true,
      acceptProposal,
      rejectProposal,
      stageProposal,
      proposals: [
        {
          id: "prop_01j9prp0000000000000000001",
          author: "mcp:agent",
          lens: "ergonomics",
          kind: "finding",
          title: "Ajouter état vide guidé",
          rationale: "Aide l'utilisateur à créer le premier devis.",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: { surface_id: SAMPLE_SURFACE.id },
          patch: { op: "add_finding", message: "Ajouter un CTA." },
          origin: "local",
          relative_path: "local/proposals/prop_01j9prp0000000000000000001.toml",
        },
      ],
    });

    render(<ProposalsDrawer />);
    expect(screen.getByText("Ajouter état vide guidé")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "a" });
    expect(acceptProposal).toHaveBeenCalledWith("prop_01j9prp0000000000000000001");

    fireEvent.keyDown(window, { key: "r" });
    expect(rejectProposal).toHaveBeenCalledWith("prop_01j9prp0000000000000000001");

    fireEvent.click(screen.getByRole("button", { name: /Promouvoir PR/i }));
    expect(stageProposal).toHaveBeenCalledWith("prop_01j9prp0000000000000000001");
  });

  it("filters items in native CommandPalette dialog", () => {
    const selectEntity = vi.fn();
    useStudioStore.setState({ commandPaletteOpen: true, selectEntity });

    render(<CommandPalette />);
    const input = screen.getByPlaceholderText(/Rechercher une Surface/i);
    fireEvent.change(input, { target: { value: "devis" } });

    const btn = screen.getByRole("button", { name: /Liste des devis/i });
    fireEvent.click(btn);
    expect(selectEntity).toHaveBeenCalledWith(SAMPLE_SURFACE.id, true);
  });

  it("cycles ThemeToggle between auto, light and dark on document root", () => {
    window.localStorage.removeItem("routeloom-theme");
    delete document.documentElement.dataset.theme;

    render(<ThemeToggle />);
    const toggle = screen.getByTestId("theme-toggle");
    expect(document.documentElement.dataset.theme).toBeUndefined();

    fireEvent.click(toggle);
    expect(document.documentElement.dataset.theme).toBe("light");

    fireEvent.click(toggle);
    expect(document.documentElement.dataset.theme).toBe("dark");

    fireEvent.click(toggle);
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it("links an active Decision to a Surface and renders inline code in InspectorDrawer", async () => {
    const decision: Decision = {
      id: "dec_01j9dec0000000000000000009",
      code: "DEC-009",
      title: "Devis en tiroir",
      status: "active",
      statement: "Ouvrir le détail dans un tiroir latéral.",
      rationale: "",
      alternatives_rejected: [],
      depends_on: [],
      origin: "human",
      reviewed_by: "human",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "feedface",
      validated_refs: {},
    };
    const surfaceWithBackticks: Surface = {
      ...SAMPLE_SURFACE,
      summary: "Discovered route `/quotes`",
      validated_refs: {},
    };
    const updateSurface = vi.fn().mockResolvedValue(surfaceWithBackticks);

    useStudioStore.setState({
      decisions: [decision],
      surfaces: [surfaceWithBackticks],
      selectedId: surfaceWithBackticks.id,
      inspectorOpen: true,
      updateSurface,
    });

    const { container } = render(<InspectorDrawer />);
    const inlineCode = Array.from(container.querySelectorAll("p code")).find(
      (el) => el.textContent === "/quotes",
    );
    expect(inlineCode).toBeDefined();

    fireEvent.click(screen.getByRole("button", { name: /^Lier$/i }));
    await waitFor(() => {
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          validated_refs: { [decision.id]: decision.rev_hash },
        }),
      );
    });
  });

  it("filters gaps and cycles state coverage in MatrixView", async () => {
    const completeSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000002",
      title: "Page couverte",
      states: {
        normal: "covered",
        empty: "covered",
        loading: "covered",
        error: "covered",
        unauthorized: "na",
      },
    };
    const updateSurface = vi.fn().mockResolvedValue(SAMPLE_SURFACE);

    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE, completeSurface],
      updateSurface,
    });

    render(<MatrixView />);
    expect(screen.getByText("Liste des devis")).toBeInTheDocument();
    expect(screen.getByText("Page couverte")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Trous uniquement/i }));
    expect(screen.getByText("Liste des devis")).toBeInTheDocument();
    expect(screen.queryByText("Page couverte")).not.toBeInTheDocument();

    fireEvent.click(
      screen.getByRole("button", { name: /Liste des devis — Vide : missing/i }),
    );
    await waitFor(() => {
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          id: SAMPLE_SURFACE.id,
          states: expect.objectContaining({ empty: "draft" }),
        }),
      );
    });
  });

  it("prefills, edits, saves wireframe blocks and blocks non-loopback preview origins", async () => {
    const intentionSurface: Surface = {
      ...SAMPLE_SURFACE,
      fidelity: "intention",
      archetype: "bulk_list",
      wireframe: undefined,
    };
    const updateSurface = vi.fn().mockResolvedValue(intentionSurface);

    useStudioStore.setState({
      surfaces: [intentionSurface],
      selectedId: intentionSurface.id,
      updateSurface,
    });

    const { container } = render(<WireframeStudioView />);

    fireEvent.click(
      screen.getByRole("button", { name: /Pré-remplir selon l'archétype/i }),
    );
    fireEvent.click(screen.getByRole("button", { name: /Tiroir latéral/i }));
    fireEvent.click(
      screen.getByRole("button", { name: /Enregistrer le Wireframe/i }),
    );

    await waitFor(() => {
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          fidelity: "wireframe",
          wireframe: expect.objectContaining({
            blocks: expect.arrayContaining([
              expect.objectContaining({ block_type: "drawer" }),
            ]),
          }),
        }),
      );
    });
    const savedCall = updateSurface.mock.calls[0][0] as Surface;
    expect(savedCall.wireframe?.blocks).toHaveLength(6);

    const originInput = screen.getByPlaceholderText("http://127.0.0.1:3000");
    fireEvent.change(originInput, { target: { value: "https://evil.example" } });
    fireEvent.click(screen.getByRole("button", { name: /^Appliquer$/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/http:\/\/ local/i);
    expect(container.querySelector("iframe")).toBeNull();

    fireEvent.change(originInput, { target: { value: "http://evil.example" } });
    fireEvent.click(screen.getByRole("button", { name: /^Appliquer$/i }));

    expect(screen.getByRole("alert")).toHaveTextContent(/loopback local/i);
    expect(container.querySelector("iframe")).toBeNull();
  });

  it("renders Persona Lens badges and Walkthrough step badge on SurfaceNode", () => {
    const { container } = render(
      <ReactFlowProvider>
        <SurfaceNode
          id={SAMPLE_SURFACE.id}
          type="surface"
          data={{
            surface: SAMPLE_SURFACE,
            isStale: false,
            isImpacted: false,
            isExpanded: false,
            personaAccess: "blocked",
            walkthroughState: "active",
            walkthroughStepLabel: "Étape 2/3",
            onToggleExpand: vi.fn(),
            onSelect: vi.fn(),
          }}
          selected={false}
          dragging={false}
          zIndex={1}
          selectable
          deletable
          draggable
          isConnectable
          positionAbsoluteX={0}
          positionAbsoluteY={0}
        />
      </ReactFlowProvider>,
    );

    expect(screen.getByText("Bloqué")).toBeInTheDocument();
    expect(screen.getByText("Étape 2/3")).toBeInTheDocument();
    const card = container.querySelector(`[data-surface-id="${SAMPLE_SURFACE.id}"]`);
    expect(card?.getAttribute("data-persona-access")).toBe("blocked");
    expect(card?.getAttribute("data-walkthrough-state")).toBe("active");
  });

  it("shows petgraph linter warnings and updates persona access in ScenariosView", async () => {
    const billingSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000003",
      title: "Facturation",
      code_binding: {
        route_pattern: "/settings/billing",
        entry_file: "src/app/(app)/settings/billing/page.tsx",
        fingerprint: "ef123456",
        origin: "scanner-nextjs",
        confidence: "exact",
      },
    };
    const persona: Persona = {
      id: "pers_01j9prs0000000000000000001",
      name: "Invité",
      role: "guest",
      plan: "free",
      context: "",
      frequency: "occasional",
      tech_comfort: "low",
      error_cost: "low",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "1111aaaa",
      surface_access: { [billingSurface.id]: "blocked" },
      validated_refs: {},
    };
    const scenario: Scenario = {
      id: "scen_01j9scn0000000000000000001",
      code: "SC-001",
      title: "Test accès facturation",
      goal: "Vérifier le blocage invité",
      persona_id: persona.id,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "2222bbbb",
      steps: [
        {
          surface_id: SAMPLE_SURFACE.id,
          state: "normal",
          action: "Ouvrir devis",
          expected_outcome: "Voir devis",
        },
        {
          surface_id: billingSurface.id,
          state: "normal",
          action: "Ouvrir facturation",
          expected_outcome: "Bloqué",
        },
      ],
      validated_refs: {},
    };

    const updatePersona = vi.fn().mockResolvedValue(persona);
    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE, billingSurface],
      personas: [persona],
      scenarios: [scenario],
      diagnostics: {
        error_count: 0,
        warning_count: 1,
        items: [
          {
            code: "scenario_blocked_step",
            severity: "warning",
            entity_id: scenario.id,
            message: "SC-001 étape 2: Surface `Facturation` bloquée pour le persona `Invité`",
          },
        ],
      },
      updatePersona,
    });

    render(<ScenariosView />);
    expect(screen.getByText(/Linter d'ergonomie \(1\)/i)).toBeInTheDocument();
    expect(screen.getByText(/scenario_blocked_step/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Invité/i }));
    const quotesGroup = screen.getByRole("group", { name: /Accès Liste des devis/i });
    const paidButton = Array.from(quotesGroup.querySelectorAll("button")).find(
      (b) => b.textContent === "Payant",
    );
    expect(paidButton).toBeDefined();
    fireEvent.click(paidButton!);

    await waitFor(() => {
      expect(updatePersona).toHaveBeenCalledWith(
        expect.objectContaining({
          surface_access: expect.objectContaining({
            [SAMPLE_SURFACE.id]: "paid",
            [billingSurface.id]: "blocked",
          }),
        }),
      );
    });
  });

  it("steps through Walkthrough HUD at human pace with keyboard controls in CanvasView", () => {
    const secondSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000004",
      title: "Détail devis",
    };
    const scenario: Scenario = {
      id: "scen_01j9scn0000000000000000002",
      code: "SC-002",
      title: "Parcours devis",
      goal: "Tester la navigation",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "3333cccc",
      steps: [
        {
          surface_id: SAMPLE_SURFACE.id,
          state: "normal",
          action: "Choisir un devis",
          expected_outcome: "Tiroir prêt",
        },
        {
          surface_id: secondSurface.id,
          state: "empty",
          action: "Ouvrir le détail",
          expected_outcome: "Voir les lignes",
        },
      ],
      validated_refs: {},
    };

    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE, secondSurface],
      scenarios: [scenario],
      walkthroughScenarioId: scenario.id,
      walkthroughStepIndex: 0,
    });

    render(<CanvasView />);
    expect(screen.getByText("SC-002 · 1/2")).toBeInTheDocument();
    expect(screen.getByText("Choisir un devis")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowRight" });
    expect(screen.getByText("SC-002 · 2/2")).toBeInTheDocument();
    expect(screen.getByText("Ouvrir le détail")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "ArrowLeft" });
    expect(screen.getByText("SC-002 · 1/2")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "Escape" });
    expect(useStudioStore.getState().walkthroughScenarioId).toBeNull();
  });

  it("adds a step in ScenarioEditor and preserves unsaved draft across identical store refreshes", () => {
    const scenario: Scenario = {
      id: "scen_01j9scn0000000000000000009",
      code: "SC-009",
      title: "Draft survival",
      goal: "Survive SSE refresh",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "4444dddd",
      steps: [],
      validated_refs: {},
    };

    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE],
      personas: [],
      scenarios: [scenario],
      diagnostics: { error_count: 0, warning_count: 0, items: [] },
    });

    const { rerender } = render(<ScenariosView />);
    expect(screen.getByText("Étapes du parcours (0)")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Ajouter une étape/i }));
    expect(screen.getByText("Étapes du parcours (1)")).toBeInTheDocument();

    // Simulate a background SSE refresh returning a fresh identical scenario object.
    useStudioStore.setState({ scenarios: [{ ...scenario }] });
    rerender(<ScenariosView />);
    expect(screen.getByText("Étapes du parcours (1)")).toBeInTheDocument();
  });

  it("displays rls_ui_asymmetry warning and updates RLS permission checkbox in RulesRlsView", async () => {
    const persona: Persona = {
      id: "pers_01j9prs0000000000000000002",
      name: "Admin",
      role: "admin",
      plan: "pro",
      context: "",
      frequency: "daily",
      tech_comfort: "high",
      error_cost: "high",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "aaaa1111",
      surface_access: {},
      validated_refs: {},
    };
    const domainObj: DomainObject = {
      id: "obj_01j9obj0000000000000000001",
      name: "Devis",
      description: "Devis client isolé par organisation.",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "bbbb2222",
      endpoints: ["GET /api/quotes"],
      endpoint_audits: [],
      fields: [
        { name: "total_cents", field_type: "integer", required: true, notes: "Montant HT" },
      ],
      raw_policies: [],
      rls_matrix: {
        [persona.id]: { read: true, create: true, update: false, delete: false },
      },
      validated_refs: {},
    };
    const updateObject = vi.fn().mockResolvedValue(domainObj);

    useStudioStore.setState({
      personas: [persona],
      rules: [],
      objects: [domainObj],
      diagnostics: {
        error_count: 0,
        warning_count: 1,
        items: [
          {
            code: "rls_ui_asymmetry",
            severity: "warning",
            entity_id: domainObj.id,
            message: "UI autorise `Admin` sur `Devis` mais RLS refuse la suppression.",
          },
        ],
      },
      updateObject,
    });

    const { rerender } = render(<RulesRlsView />);
    expect(screen.getByText(/Passe Sécurité Fonctionnelle \(1 alerte\)/i)).toBeInTheDocument();
    expect(screen.getAllByText(/rls_ui_asymmetry/i).length).toBeGreaterThanOrEqual(1);

    const deleteCheckbox = screen.getByRole("checkbox", { name: /Admin — Suppression/i });
    expect(deleteCheckbox).not.toBeChecked();
    fireEvent.click(deleteCheckbox);
    expect(deleteCheckbox).toBeChecked();

    // Background SSE refresh must not overwrite unsaved local edit.
    useStudioStore.setState({ objects: [{ ...domainObj }] });
    rerender(<RulesRlsView />);
    expect(screen.getByRole("checkbox", { name: /Admin — Suppression/i })).toBeChecked();

    fireEvent.click(screen.getByRole("button", { name: /^Enregistrer$/i }));
    await waitFor(() => {
      expect(updateObject).toHaveBeenCalledWith(
        expect.objectContaining({
          id: domainObj.id,
          rls_matrix: {
            [persona.id]: { read: true, create: true, update: false, delete: true },
          },
        }),
      );
    });
  });

  it("displays compiled SPEC.md, tickets, and stale tracker badge in SpecsExportView", async () => {
    const bundle: CompiledBundle = {
      project_name: "Demo SaaS",
      generated_at: "2026-12-23T14:00:00Z",
      spec_markdown: "# Demo SaaS — SPEC\n\n## Surfaces\n- Liste des devis",
      roadmap_markdown: "# Roadmap\n\n- ENG-101",
      tickets: [
        {
          code: "TCK-001",
          title: "Compléter l'état vide des devis",
          description: "Ajouter un CTA guidé.",
          layer: "front",
          priority: "P1",
          entity_ids: [SAMPLE_SURFACE.id],
          labels: ["ux"],
        },
      ],
      diagnostic_summary: { error_count: 0, warning_count: 1, items: [] },
    };
    const trackerLink: TrackerLink = {
      id: "trk_01j9trk0000000000000000001",
      entity_id: SAMPLE_SURFACE.id,
      provider: "linear",
      ticket_key: "ENG-142",
      title: "Refonte écran devis",
      layer: "front",
      status: "in_progress",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
    };
    const fetchCompiledSpec = vi.fn().mockResolvedValue(bundle);
    const fetchIngestionPack = vi.fn().mockResolvedValue({
      zones: ["app"],
      objects: [],
      personas: [],
      surfaces_without_intent: [],
      instructions: "Annoter les surfaces",
      estimated_tokens: 420,
    });

    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE],
      compiledBundle: bundle,
      compileOnlyGaps: false,
      trackerLinks: [trackerLink],
      statuses: {
        [SAMPLE_SURFACE.id]: {
          state: "stale",
          reasons: [
            {
              target_id: "dec_01j9dec0000000000000000001",
              reason: "hash_mismatch",
              validated_rev: "11111111",
              current_rev: "22222222",
            },
          ],
        },
      },
      fetchCompiledSpec,
      fetchIngestionPack,
    });

    render(<SpecsExportView />);
    await waitFor(() => {
      expect(fetchCompiledSpec).toHaveBeenCalledWith(false);
    });
    expect(screen.getByTestId("spec-readable-view")).toBeInTheDocument();
    expect(screen.getByText(/Surfaces & Couverture d'états/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Markdown brut/i }));
    expect(screen.getByText(/# Demo SaaS — SPEC/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("switch", { name: /Delta uniquement/i }));
    await waitFor(() => {
      expect(fetchCompiledSpec).toHaveBeenCalledWith(true);
    });

    fireEvent.click(
      screen.getByRole("button", { name: /Copier Pack d'ingestion/i }),
    );
    await waitFor(() => {
      expect(fetchIngestionPack).toHaveBeenCalledTimes(1);
    });

    fireEvent.click(screen.getByRole("button", { name: /Roadmap & Backlog/i }));
    expect(screen.getByText("TCK-001")).toBeInTheDocument();
    expect(screen.getByText(/Compléter l'état vide des devis/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Traçabilité Linear/i }));
    expect(screen.getByText("ENG-142")).toBeInTheDocument();
    expect(screen.getByText(/Ticket d'évolution suggéré/i)).toBeInTheDocument();
  });

  it("selects a PreviewProfile, builds *.localhost iframe src and triggers simulatePreviewProfile", async () => {
    const profile: PreviewProfile = {
      id: "admin-pro",
      name: "Admin Pro",
      persona_id: null,
      upstream_origin: "http://127.0.0.1:3000",
      simulation_mode: "normal",
      cookie_count: 2,
      updated_at: "2026-12-23T12:00:00Z",
    };
    const simulatePreviewProfile = vi.fn().mockResolvedValue({
      ...profile,
      simulation_mode: "error_500",
    });

    useStudioStore.setState({
      surfaces: [SAMPLE_SURFACE],
      selectedId: SAMPLE_SURFACE.id,
      previewProfiles: [profile],
      activePreviewProfileId: null,
      simulatePreviewProfile,
    });

    const { container } = render(<WireframeStudioView />);
    const profileSelect = screen.getByRole("combobox", { name: /Profil de preview/i });
    fireEvent.change(profileSelect, { target: { value: "admin-pro" } });

    const iframe = container.querySelector("iframe");
    expect(iframe).not.toBeNull();
    const expectedPort = window.location.port || "4747";
    expect(iframe?.getAttribute("src")).toBe(
      `http://admin-pro.localhost:${expectedPort}/quotes`,
    );

    fireEvent.click(screen.getByRole("button", { name: /Erreur 500/i }));
    await waitFor(() => {
      expect(simulatePreviewProfile).toHaveBeenCalledWith("admin-pro", "error_500");
    });
  });

  it("renders zone, external entry, and email chips on SurfaceNode", () => {
    const emailSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000099",
      title: "Confirmation commande",
      kind: "off_app",
      channel: "email",
      zone: "off-app/email",
      external_entry: true,
    };

    render(
      <ReactFlowProvider>
        <SurfaceNode
          id={emailSurface.id}
          type="surface"
          data={{
            surface: emailSurface,
            isStale: false,
            isImpacted: false,
            isExpanded: false,
            onToggleExpand: vi.fn(),
            onSelect: vi.fn(),
          }}
          selected={false}
          dragging={false}
          zIndex={1}
          selectable
          deletable
          draggable
          isConnectable
          positionAbsoluteX={0}
          positionAbsoluteY={0}
        />
      </ReactFlowProvider>,
    );

    expect(screen.getByText("off-app/email")).toBeInTheDocument();
    expect(screen.getByText("Entrée externe")).toBeInTheDocument();
    expect(screen.getByText("Email")).toBeInTheDocument();
  });

  it("filters CanvasView by zone pills and defaults chrome edge toggle ON above 25 edges", () => {
    const appSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000010",
      title: "Tableau de bord",
      zone: "app",
      edges: Array.from({ length: 26 }, (_, i) => ({
        target_id: "surf_01j9srf0000000000000000011",
        kind: "navigation_chrome" as const,
        trigger: `nav-${i}`,
      })),
    };
    const siteSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000011",
      title: "Tarifs",
      zone: "site",
      edges: [],
    };
    const unclassifiedSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000012",
      title: "Page libre",
      zone: undefined,
      edges: [],
    };

    useStudioStore.setState({
      surfaces: [appSurface, siteSurface, unclassifiedSurface],
      layout: { nodes: {}, notes: [] },
    });

    render(<CanvasView />);

    const chromeToggle = screen.getByRole("button", { name: /Masquer nav globale/i });
    expect(chromeToggle).toHaveAttribute("aria-pressed", "true");
    expect(chromeToggle).toHaveTextContent("26 masqués");

    fireEvent.click(chromeToggle);
    expect(chromeToggle).toHaveAttribute("aria-pressed", "false");

    const sitePill = screen.getByRole("button", { name: /^site\s*1$/i });
    fireEvent.click(sitePill);
    expect(sitePill).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("1/3 surfaces")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /non-classé\s*1/i })).toBeInTheDocument();
  });

  it("renders SQL table metadata, RLS status badges, and pending persona_draft banner in RulesRlsView", () => {
    const setProposalsOpen = vi.fn();
    const sqlObject: DomainObject = {
      id: "obj_01j9obj0000000000000000010",
      name: "Commandes",
      description: "Orders table",
      table_name: "public.orders",
      rls_enabled: true,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "12345678",
      endpoints: ["GET /api/orders"],
      endpoint_audits: [],
      fields: [],
      raw_policies: [
        {
          name: "orders_read_member",
          sql_roles: ["authenticated"],
          app_roles: ["member"],
          commands: { read: true, create: false, update: false, delete: false },
        },
        {
          name: "orders_write_admin",
          sql_roles: ["authenticated"],
          app_roles: ["admin"],
          commands: { read: true, create: true, update: true, delete: true },
        },
      ],
      rls_matrix: {},
      validated_refs: {},
    };
    const unprotectedObject: DomainObject = {
      ...sqlObject,
      id: "obj_01j9obj0000000000000000011",
      name: "Factures",
      table_name: "public.invoices",
      rls_enabled: false,
      raw_policies: [],
    };

    useStudioStore.setState({
      objects: [sqlObject, unprotectedObject],
      setProposalsOpen,
      proposals: [
        {
          id: "prop_01j9prp0000000000000000010",
          author: "scanner-sql",
          lens: "security",
          kind: "persona_draft",
          title: "Rôle détecté : admin",
          rationale: "Issu des policies SQL",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: {},
          patch: {
            op: "create_persona",
            name: "Admin",
            role: "admin",
            plan: "",
            context: "Détecté via SQL",
          },
          origin: "local",
          relative_path: "local/proposals/prop_10.toml",
        },
      ],
    });

    render(<RulesRlsView />);

    expect(screen.getAllByText("public.orders").length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText("RLS Postgres activée").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("RLS désactivée")).toBeInTheDocument();
    expect(screen.getAllByText(/2 policies SQL/i).length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("orders_read_member")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Ouvrir les propositions/i }));
    expect(setProposalsOpen).toHaveBeenCalledWith(true);
  });

  it("renders persona_draft, rule_draft, scenario_draft patches and bulk accept button in ProposalsDrawer", async () => {
    const acceptAllPersonaDrafts = vi.fn().mockResolvedValue(2);

    useStudioStore.setState({
      proposalsOpen: true,
      acceptAllPersonaDrafts,
      proposals: [
        {
          id: "prop_01j9prp0000000000000000101",
          author: "scanner-sql",
          lens: "security",
          kind: "persona_draft",
          title: "Rôle Admin",
          rationale: "Détecté dans les migrations",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: {},
          patch: {
            op: "create_persona",
            name: "Admin",
            role: "admin",
            plan: "pro",
            context: "Accès complet",
          },
          origin: "local",
          relative_path: "local/proposals/p1.toml",
        },
        {
          id: "prop_01j9prp0000000000000000102",
          author: "scanner-sql",
          lens: "security",
          kind: "persona_draft",
          title: "Rôle Membre",
          rationale: "Détecté dans les migrations",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: {},
          patch: {
            op: "create_persona",
            name: "Membre",
            role: "member",
            plan: "team",
            context: "Lecture et édition",
          },
          origin: "local",
          relative_path: "local/proposals/p2.toml",
        },
        {
          id: "prop_01j9prp0000000000000000103",
          author: "mcp:agent",
          lens: "security",
          kind: "rule_draft",
          title: "Règle suppression",
          rationale: "Invariant de sécurité",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: {},
          patch: {
            op: "create_business_rule",
            code: "RM-042",
            title: "Suppression réservée admin",
            statement: "Seul admin peut supprimer une commande.",
            severity: "must",
            surface_ids: [SAMPLE_SURFACE.id],
          },
          origin: "local",
          relative_path: "local/proposals/p3.toml",
        },
        {
          id: "prop_01j9prp0000000000000000104",
          author: "mcp:agent",
          lens: "ergonomics",
          kind: "scenario_draft",
          title: "Parcours commande",
          rationale: "Couvrir le flux principal",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: {},
          patch: {
            op: "create_scenario",
            code: "SC-010",
            title: "Création de commande",
            goal: "Valider le tunnel",
            steps: [
              {
                surface_id: SAMPLE_SURFACE.id,
                state: "normal",
                action: "Ouvrir la liste",
                expected_outcome: "Voir les commandes",
              },
            ],
          },
          origin: "local",
          relative_path: "local/proposals/p4.toml",
        },
      ],
    });

    render(<ProposalsDrawer />);

    expect(screen.getByText("RM-042")).toBeInTheDocument();
    expect(screen.getByText("SC-010")).toBeInTheDocument();
    expect(screen.getAllByText("Nouveau persona", { exact: true })).toHaveLength(2);

    const bulkBtn = screen.getByRole("button", { name: /Tout accepter \(rôles détectés/i });
    fireEvent.click(bulkBtn);
    await waitFor(() => {
      expect(acceptAllPersonaDrafts).toHaveBeenCalledTimes(1);
    });
  });

  it("shows zone, external_entry badge, and clickable linked DomainObjects in InspectorDrawer", () => {
    const openObject = vi.fn();
    const orderObj: DomainObject = {
      id: "obj_01j9obj0000000000000000020",
      name: "Commandes",
      description: "Orders",
      table_name: "public.orders",
      rls_enabled: true,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "abcd1234",
      endpoints: [],
      fields: [],
      raw_policies: [],
      endpoint_audits: [],
      rls_matrix: {},
      validated_refs: {},
    };
    const surf: Surface = {
      ...SAMPLE_SURFACE,
      zone: "public",
      external_entry: true,
      object_refs: [orderObj.id],
    };

    useStudioStore.setState({
      surfaces: [surf],
      objects: [orderObj],
      selectedId: surf.id,
      inspectorOpen: true,
      openObject,
    });

    render(<InspectorDrawer />);
    expect(screen.getByText(/Zone : public/i)).toBeInTheDocument();
    expect(screen.getByText("Entrée externe")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Commandes/i }));
    expect(openObject).toHaveBeenCalledWith(orderObj.id);
  });

  it("parses SPEC.md sections cleanly without unsafe HTML", () => {
    const parsed = parseMarkdownSections(
      "# Demo — SPEC\n\n## Surfaces\n- `GET /orders` **active**\n\n## Diagnostics\n- Aucune erreur",
    );
    expect(parsed.docTitle).toBe("Demo — SPEC");
    expect(parsed.sections).toHaveLength(2);
    expect(parsed.sections[0].title).toBe("Surfaces");
    expect(parsed.sections[1].title).toBe("Diagnostics");
  });

  it("filters objects by search and RLS- toggle in RulesRlsView", () => {
    const mkObj = (id: string, name: string, table: string, rls: boolean): DomainObject => ({
      id,
      name,
      description: "",
      table_name: table,
      rls_enabled: rls,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "abcd1234",
      endpoints: [],
      endpoint_audits: [],
      fields: [],
      raw_policies: [],
      rls_matrix: {},
      validated_refs: {},
    });

    useStudioStore.setState({
      rules: [],
      objects: [
        mkObj("obj_01j9obj0000000000000000021", "Orders", "public.orders", true),
        mkObj("obj_01j9obj0000000000000000022", "AuditLog", "public.audit_log", false),
      ],
      personas: [],
      proposals: [],
    });

    render(<RulesRlsView />);
    const sidebar = screen.getByRole("complementary");
    expect(within(sidebar).getByText("2/2")).toBeInTheDocument();

    fireEvent.click(within(sidebar).getByRole("button", { name: /RLS− \(1\)/i }));
    expect(within(sidebar).getByText("1/2")).toBeInTheDocument();
    expect(within(sidebar).getByText("public.audit_log")).toBeInTheDocument();
    expect(within(sidebar).queryByText("public.orders")).not.toBeInTheDocument();

    fireEvent.change(within(sidebar).getByLabelText("Rechercher un objet métier"), {
      target: { value: "missing" },
    });
    expect(within(sidebar).getByText("Aucun objet ne correspond au filtre.")).toBeInTheDocument();
  });

  it("paginates and filters large tables in SpecReadableView", () => {
    const objects: DomainObject[] = Array.from({ length: 30 }, (_, i) => ({
      id: `obj_01j9obj0000000000000000${String(i).padStart(3, "0")}`,
      name: `Table ${i + 1}`,
      description: "",
      table_name: `public.table_${i + 1}`,
      rls_enabled: i < 2 ? false : true,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "abcd1234",
      endpoints: [],
      endpoint_audits: [],
      fields: [],
      raw_policies: [],
      rls_matrix: {},
      validated_refs: {},
    }));
    const bundle: CompiledBundle = {
      project_name: "Demo",
      generated_at: "2026-12-23T12:00:00Z",
      spec_markdown: "# Demo — SPEC",
      roadmap_markdown: "# Demo — ROADMAP",
      tickets: [],
      diagnostic_summary: { items: [], error_count: 0, warning_count: 0 },
    };

    render(
      <SpecReadableView
        bundle={bundle}
        personas={[]}
        objects={objects}
        rules={[]}
        decisions={[]}
        surfaces={[]}
        scenarios={[]}
        onlyGaps={false}
      />,
    );

    expect(screen.getByText("Affichage de 25 sur 30")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Afficher tout (30)" }));
    expect(screen.getByText("Affichage de 30 sur 30")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /RLS− \(2\)/i }));
    expect(screen.getByText("public.table_1")).toBeInTheDocument();
    expect(screen.queryByText("public.table_10")).not.toBeInTheDocument();
  });

  it("paginates sidebar objects to 30 and caps/filters RuleEditor surfaces to 20 in RulesRlsView", () => {
    const manyObjects: DomainObject[] = Array.from({ length: 35 }, (_, i) => ({
      id: `obj_01j9obj000000000000001${String(i).padStart(3, "0")}`,
      name: `Objet ${i + 1}`,
      description: "",
      table_name: `public.obj_${i + 1}`,
      rls_enabled: true,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "abcd1234",
      endpoints: [],
      endpoint_audits: [],
      fields: [],
      raw_policies: [],
      rls_matrix: {},
      validated_refs: {},
    }));
    const manySurfaces: Surface[] = Array.from({ length: 26 }, (_, i) => ({
      ...SAMPLE_SURFACE,
      id: `surf_01j9srf000000000000001${String(i).padStart(3, "0")}`,
      title: `Surface ${i + 1}`,
      code_binding: {
        ...SAMPLE_SURFACE.code_binding!,
        route_pattern: `/route-${i + 1}`,
      },
    }));
    // Rule links the 25th surface so it MUST stay visible even when capped to 20.
    const rule: BusinessRule = {
      id: "rm_01j9rm0000000000000000001",
      code: "RM-001",
      title: "Règle test perf",
      statement: "Toujours afficher les surfaces déjà cochées.",
      severity: "must",
      surface_ids: [manySurfaces[24].id],
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "11112222",
      validated_refs: {},
    };

    useStudioStore.setState({
      rules: [rule],
      objects: manyObjects,
      surfaces: manySurfaces,
      personas: [],
      proposals: [],
    });

    render(<RulesRlsView />);

    const sidebar = screen.getByRole("complementary");
    expect(within(sidebar).getByText("public.obj_1")).toBeInTheDocument();
    expect(within(sidebar).getByText("public.obj_30")).toBeInTheDocument();
    expect(within(sidebar).queryByText("public.obj_31")).not.toBeInTheDocument();

    fireEvent.click(within(sidebar).getByRole("button", { name: "Afficher tout (35)" }));
    expect(within(sidebar).getByText("public.obj_35")).toBeInTheDocument();
    fireEvent.click(within(sidebar).getByRole("button", { name: "Réduire (30)" }));
    expect(within(sidebar).queryByText("public.obj_31")).not.toBeInTheDocument();

    // RuleEditor surfaces cap (20) with already-checked Surface 25 preserved.
    expect(screen.getByText("Affichage de 20 sur 26 surfaces")).toBeInTheDocument();
    expect(screen.getByText("Surface 25")).toBeInTheDocument();
    expect(screen.queryByText("Surface 26")).not.toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Rechercher une surface liée"), {
      target: { value: "/route-26" },
    });
    expect(screen.getByText("Surface 26")).toBeInTheDocument();
    expect(screen.queryByText("Surface 1")).not.toBeInTheDocument();
  });

  it("loads Page IA blueprint, composes P1/P2/P3 without auto-save, applies persona lens, and renders ranked objects & grill-me panel", async () => {
    const targetSurface: Surface = {
      ...SAMPLE_SURFACE,
      id: "surf_01j9srf0000000000000000088",
      title: "Créer facture",
      code_binding: {
        ...SAMPLE_SURFACE.code_binding!,
        route_pattern: "/invoices/new",
      },
    };
    const surfaceNoArchetype: Surface = {
      ...SAMPLE_SURFACE,
      archetype: undefined,
      fidelity: "intention",
      wireframe: undefined,
    };
    const adminPersona: Persona = {
      id: "pers_01j9prs0000000000000000090",
      name: "Admin",
      role: "admin",
      plan: "pro",
      context: "",
      frequency: "daily",
      tech_comfort: "high",
      error_cost: "high",
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "aaaa0001",
      surface_access: {},
      validated_refs: {},
    };
    const viewerPersona: Persona = {
      ...adminPersona,
      id: "pers_01j9prs0000000000000000091",
      name: "Lecteur",
      role: "viewer",
    };
    const quoteObj: DomainObject = {
      id: "obj_01j9obj0000000000000000090",
      name: "Devis",
      description: "",
      table_name: "public.quotes",
      rls_enabled: true,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "bbbb0001",
      endpoints: [],
      endpoint_audits: [],
      fields: [],
      raw_policies: [],
      rls_matrix: {
        [adminPersona.id]: { read: true, create: true, update: true, delete: true },
        [viewerPersona.id]: { read: true, create: false, update: false, delete: false },
      },
      validated_refs: {},
    };
    const auditObj: DomainObject = {
      ...quoteObj,
      id: "obj_01j9obj0000000000000000091",
      name: "AuditLogs",
      table_name: "public.audit_logs",
      rls_matrix: {
        [adminPersona.id]: { read: true, create: false, update: false, delete: false },
        [viewerPersona.id]: { read: false, create: false, update: false, delete: false },
      },
    };
    const rule: BusinessRule = {
      id: "rm_01j9rm0000000000000000090",
      code: "RM-090",
      title: "Garde-fou montant",
      statement: "Valider le plafond avant émission.",
      severity: "must",
      surface_ids: [surfaceNoArchetype.id],
      object_id: quoteObj.id,
      created_at: "2026-12-23T12:00:00Z",
      updated_at: "2026-12-23T12:00:00Z",
      rev_hash: "cccc0001",
      validated_refs: {},
    };
    const blueprint: PageIaBlueprint = {
      surface_id: surfaceNoArchetype.id,
      surface_title: surfaceNoArchetype.title,
      route_pattern: "/quotes",
      inferred_archetype: "bulk_list",
      incoming_context: ["Tableau de bord"],
      outgoing_targets: ["Créer facture (/invoices/new)"],
      ranked_objects: Array.from({ length: 18 }, (_, i) => ({
        object_id: `obj_01j9obj000000000000009${String(i).padStart(3, "0")}`,
        name: i === 0 ? "Devis" : i === 1 ? "AuditLogs" : `Objet ${i + 1}`,
        table_name: `public.t_${i + 1}`,
        role: i === 0 ? "pivot" : i === 1 ? "technical" : "satellite",
        field_count: 5,
        rls_enabled: true,
        is_direct: true,
        score: i === 0 ? 180 : i === 1 ? -50 : 20,
        reason: i === 0 ? "Lié à RM-090" : i === 1 ? "Table technique" : "Objet satellite",
      })),
      cognitive_budget: {
        score: 68,
        level: "dense",
        p1_blocks: 2,
        p1_max: 3,
        primary_ctas: 1,
        object_count: 18,
        outgoing_business_edges: 1,
        divergent_personas: 1,
        warnings: ["Beaucoup d'objets liés."],
      },
      proposed_blocks: [
        {
          block_type: "header",
          label: "En-tête Devis",
          intent: "Afficher l'objet pivot",
          priority: "P1",
          placement: "main",
          target_surface_id: targetSurface.id,
          graph_refs: [quoteObj.id, rule.id],
          hidden_for_personas: [],
        },
        {
          block_type: "data_table",
          label: "Liste Devis",
          intent: "Parcourir les devis",
          priority: "P2",
          placement: "tabs",
          graph_refs: [quoteObj.id],
          hidden_for_personas: [],
        },
        {
          block_type: "drawer",
          label: "Journal d'audit",
          intent: "Consulter les événements techniques",
          priority: "P3",
          placement: "drawer",
          graph_refs: [auditObj.id],
          hidden_for_personas: [],
        },
      ],
      persona_previews: [],
      grill_questions: [
        {
          id: "q1",
          category: "densité",
          question: "Quels 3 champs méritent le P1 ?",
          context: "18 objets sont liés à cette page.",
        },
      ],
      unrepresented_rules: ["RM-091"],
      unrepresented_outgoing: ["/invoices/new"],
    };

    const fetchPageIa = vi.fn().mockResolvedValue(blueprint);
    const fetchPageIaPack = vi.fn().mockResolvedValue({ estimated_tokens: 850, surface_id: surfaceNoArchetype.id });
    const updateSurface = vi.fn().mockResolvedValue(surfaceNoArchetype);

    useStudioStore.setState({
      surfaces: [surfaceNoArchetype, targetSurface],
      personas: [adminPersona, viewerPersona],
      objects: [quoteObj, auditObj],
      rules: [rule],
      selectedId: surfaceNoArchetype.id,
      fetchPageIa,
      fetchPageIaPack,
      updateSurface,
    });

    render(<WireframeStudioView />);

    await waitFor(() => {
      expect(fetchPageIa).toHaveBeenCalledWith(surfaceNoArchetype.id);
      expect(screen.getByTestId("page-ia-banner")).toBeInTheDocument();
    });

    expect(screen.getByText("Budget : Dense")).toBeInTheDocument();
    expect(screen.getByText("P1 2/3")).toBeInTheDocument();
    expect(screen.getByText("Objets 18")).toBeInTheDocument();
    expect(screen.getByText("Divergences rôles 1")).toBeInTheDocument();

    // Compose from graph must NOT auto-save silently.
    fireEvent.click(screen.getByRole("button", { name: /Composer depuis le graphe \(P1\/P2\/P3\)/i }));
    expect(updateSurface).not.toHaveBeenCalled();
    expect(screen.getByText("Non enregistré")).toBeInTheDocument();
    expect(screen.getByText("P1 — Décision immédiate")).toBeInTheDocument();
    expect(screen.getByText("P2 — Corps & Onglets")).toBeInTheDocument();
    expect(screen.getByText("P3 — Drawer & Secondaire")).toBeInTheDocument();
    expect(screen.getByText("RM-090")).toBeInTheDocument();
    expect(screen.getByText("→ /invoices/new")).toBeInTheDocument();

    // Persona lens: Lecteur has read-only on Devis and no access on AuditLogs (client fallback).
    fireEvent.change(screen.getByLabelText("Lentille Persona"), {
      target: { value: viewerPersona.id },
    });
    expect(screen.getByText("Masqué pour Lecteur")).toBeInTheDocument();
    expect(screen.getAllByText("Lecture seule").length).toBeGreaterThanOrEqual(1);

    // Save commits inferred archetype and composed blocks.
    fireEvent.click(screen.getByRole("button", { name: /Enregistrer le Wireframe/i }));
    await waitFor(() => {
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          archetype: "bulk_list",
          fidelity: "wireframe",
          wireframe: expect.objectContaining({
            blocks: expect.arrayContaining([
              expect.objectContaining({ label: "En-tête Devis", priority: "P1" }),
            ]),
          }),
        }),
      );
    });

    // Copy Page IA pack.
    fireEvent.click(screen.getByRole("button", { name: /Copier Pack Page IA/i }));
    await waitFor(() => {
      expect(fetchPageIaPack).toHaveBeenCalledWith(surfaceNoArchetype.id);
    });

    // Collapsible ranked objects & grill-me panel.
    const panelBtn = screen.getByRole("button", {
      name: /Objets classés & Grill-me de cette page/i,
    });
    expect(panelBtn).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(panelBtn);
    expect(panelBtn).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("Pivot")).toBeInTheDocument();
    expect(screen.getByText("Technique")).toBeInTheDocument();
    expect(screen.getByText("Quels 3 champs méritent le P1 ?")).toBeInTheDocument();
    expect(screen.getByText("RM-091")).toBeInTheDocument();
    expect(screen.queryByText("Objet 18")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Afficher tout (18)" }));
    expect(screen.getByText("Objet 18")).toBeInTheDocument();
  });

  it("renders wireframe_proposal / update_wireframe preview in ProposalsDrawer", () => {
    useStudioStore.setState({
      proposalsOpen: true,
      surfaces: [SAMPLE_SURFACE],
      proposals: [
        {
          id: "prop_01j9prp0000000000000000201",
          author: "mcp:agent",
          lens: "ergonomics",
          kind: "wireframe_proposal",
          title: "Composer Liste des devis",
          rationale: "Hiérarchie P1/P2/P3 dérivée du graphe",
          state: "pending",
          created_at: "2026-12-23T12:00:00Z",
          target_ref: { surface_id: SAMPLE_SURFACE.id },
          patch: {
            op: "update_wireframe",
            surface_id: SAMPLE_SURFACE.id,
            archetype: "bulk_list",
            blocks: [
              {
                block_type: "header",
                label: "En-tête principal",
                intent: "Titre",
                priority: "P1",
                graph_refs: [],
                hidden_for_personas: [],
              },
              {
                block_type: "data_table",
                label: "Tableau devis",
                intent: "Liste",
                priority: "P2",
                graph_refs: [],
                hidden_for_personas: [],
              },
              {
                block_type: "drawer",
                label: "Tiroir logs",
                intent: "Détails",
                priority: "P3",
                graph_refs: [],
                hidden_for_personas: [],
              },
            ],
          },
          origin: "local",
          relative_path: "local/proposals/p_wf.toml",
        },
      ],
    });

    render(<ProposalsDrawer />);
    expect(screen.getByText("Wireframe IA")).toBeInTheDocument();
    expect(screen.getByText("Liste en masse")).toBeInTheDocument();
    expect(screen.getByText("P1 1")).toBeInTheDocument();
    expect(screen.getByText("P2 1")).toBeInTheDocument();
    expect(screen.getByText("P3 1")).toBeInTheDocument();
    expect(screen.getByText("En-tête principal")).toBeInTheDocument();
    expect(screen.getByText("Tableau devis")).toBeInTheDocument();
    expect(screen.getByText("Tiroir logs")).toBeInTheDocument();
  });
});
