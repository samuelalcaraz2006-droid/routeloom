import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { CanvasView } from "../components/CanvasView";
import { CockpitView } from "../components/CockpitView";
import { SpecsExportView } from "../components/SpecsExportView";
import { WelcomeView } from "../components/WelcomeView";
import type {
  CanvasLayout,
  CanvasNote,
  CompiledBundle,
  FeatureReadinessSummary,
  Surface,
} from "../generated";
import { useStudioStore } from "../store/useStudioStore";

function makeSurface(id: string, title: string, zone?: string): Surface {
  return {
    id,
    title,
    summary: `Intention pour ${title}`,
    kind: "page",
    fidelity: "intention",
    status: "ghost",
    zone,
    external_entry: false,
    object_refs: [],
    direct_object_refs: [],
    states: {
      normal: "covered",
      empty: "missing",
      loading: "covered",
      error: "missing",
      unauthorized: "na",
    },
    edges: [],
    signals: [],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T09:00:00Z",
    updated_at: "2026-12-24T09:00:00Z",
    rev_hash: "abcd1234",
  };
}

const SAMPLE_READINESS: FeatureReadinessSummary[] = [
  {
    zone: "facturation",
    surface_count: 3,
    intent_covered: 3,
    states_covered_pct: 90,
    wireframe_count: 2,
    rls_protected_objects: 2,
    total_objects: 2,
    readiness_score: 88,
    is_sandbox: false,
    sandbox_count: 0,
    product_uncertainty: 12,
    blast_radius_score: 40,
    risk_tier: "low",
  },
  {
    zone: "clients",
    surface_count: 2,
    intent_covered: 1,
    states_covered_pct: 50,
    wireframe_count: 1,
    rls_protected_objects: 1,
    total_objects: 2,
    readiness_score: 52,
    is_sandbox: false,
    sandbox_count: 0,
    product_uncertainty: 48,
    blast_radius_score: 55,
    risk_tier: "medium",
  },
  {
    zone: "admin",
    surface_count: 1,
    intent_covered: 0,
    states_covered_pct: 20,
    wireframe_count: 0,
    rls_protected_objects: 0,
    total_objects: 1,
    readiness_score: 20,
    is_sandbox: false,
    sandbox_count: 0,
    product_uncertainty: 80,
    blast_radius_score: 75,
    risk_tier: "high",
  },
];

const SAMPLE_BUNDLE: CompiledBundle = {
  project_name: "Demo Studio",
  generated_at: "2026-12-24T09:00:00Z",
  spec_markdown: "# Demo Spec",
  roadmap_markdown: "# Roadmap",
  tickets: [],
  diagnostic_summary: {
    items: [],
    error_count: 0,
    warning_count: 0,
  },
};

describe("Daily-ready Wave 2 integration", () => {
  beforeEach(() => {
    vi.restoreAllMocks();
    useStudioStore.setState({
      decisions: [],
      surfaces: [
        makeSurface("surf_01j9srf0000000000000000101", "Factures", "facturation"),
        makeSurface("surf_01j9srf0000000000000000102", "Clients", "clients"),
        makeSurface("surf_01j9srf0000000000000000103", "Paramètres", "admin"),
      ],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      design: null,
      parityReports: [],
      featureReadiness: SAMPLE_READINESS,
      trackerLinks: [],
      previewProfiles: [],
      compiledBundle: SAMPLE_BUNDLE,
      compileOnlyGaps: false,
      activePreviewProfileId: null,
      focusedRuleId: null,
      statuses: {},
      missingRefs: [],
      layout: { nodes: {}, notes: [] },
      proposals: [],
      diagnostics: null,
      activeTab: "canvas",
      canvasZoneFilter: "all",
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

  it("persists CanvasNote CRUD actions and preserves notes on updateNodePosition", async () => {
    const saveLayoutSpy = vi
      .spyOn(api, "saveLayout")
      .mockImplementation(async (layout: CanvasLayout) => layout);

    const note: CanvasNote = {
      id: "note_01j9nte0000000000000000001",
      x: 100,
      y: 200,
      text: "Vérifier l'état vide",
      color: "amber",
      zone: "facturation",
      created_at: "2026-12-24T09:00:00Z",
    };

    await useStudioStore.getState().addCanvasNote(note);
    expect(useStudioStore.getState().layout.notes).toEqual([note]);
    expect(saveLayoutSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ notes: [note] }),
    );

    await useStudioStore.getState().updateCanvasNote(note.id, {
      text: "État vide validé",
      color: "green",
      x: 240,
    });
    expect(useStudioStore.getState().layout.notes[0]).toMatchObject({
      id: note.id,
      text: "État vide validé",
      color: "green",
      x: 240,
      y: 200,
    });

    await useStudioStore
      .getState()
      .updateNodePosition("surf_01j9srf0000000000000000101", 320, 180);
    expect(useStudioStore.getState().layout.notes).toHaveLength(1);
    expect(saveLayoutSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({
        nodes: expect.objectContaining({
          surf_01j9srf0000000000000000101: expect.objectContaining({ x: 320, y: 180 }),
        }),
        notes: [expect.objectContaining({ id: note.id, text: "État vide validé" })],
      }),
    );

    await useStudioStore.getState().deleteCanvasNote(note.id);
    expect(useStudioStore.getState().layout.notes).toEqual([]);
    expect(saveLayoutSpy).toHaveBeenCalledTimes(4);
  });

  it("wires + Note button and renders zone-filtered CanvasNoteNode in CanvasView", async () => {
    const saveLayoutSpy = vi
      .spyOn(api, "saveLayout")
      .mockImplementation(async (layout: CanvasLayout) => layout);

    useStudioStore.setState({
      canvasZoneFilter: "facturation",
      layout: {
        nodes: {},
        notes: [
          {
            id: "note_01j9nte0000000000000000010",
            x: 80,
            y: 80,
            text: "Note facturation",
            color: "blue",
            zone: "facturation",
            created_at: "2026-12-24T09:00:00Z",
          },
          {
            id: "note_01j9nte0000000000000000011",
            x: 260,
            y: 80,
            text: "Note clients cachée",
            color: "rose",
            zone: "clients",
            created_at: "2026-12-24T09:00:00Z",
          },
        ],
      },
    });

    render(<CanvasView />);

    expect(screen.getByDisplayValue("Note facturation")).toBeInTheDocument();
    expect(screen.queryByDisplayValue("Note clients cachée")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /\+ Note/i }));
    await waitFor(() => {
      expect(useStudioStore.getState().layout.notes).toHaveLength(3);
    });
    expect(useStudioStore.getState().layout.notes[2].zone).toBe("facturation");
    expect(saveLayoutSpy).toHaveBeenCalled();

    fireEvent.change(screen.getByDisplayValue("Note facturation"), {
      target: { value: "Note facturation modifiée" },
    });
    await waitFor(() => {
      expect(useStudioStore.getState().layout.notes[0].text).toBe(
        "Note facturation modifiée",
      );
    });

    const colorBtn = screen.getAllByLabelText("Couleur Vert")[0];
    fireEvent.click(colorBtn);
    await waitFor(() => {
      expect(useStudioStore.getState().layout.notes[0].color).toBe("green");
    });

    const deleteBtn = screen.getAllByLabelText("Supprimer la note")[0];
    fireEvent.click(deleteBtn);
    await waitFor(() => {
      expect(useStudioStore.getState().layout.notes).toHaveLength(2);
    });
  });

  it("displays readiness badges with tones and copies feature contract without navigating in CockpitView", async () => {
    const openCanvasZone = vi
      .spyOn(useStudioStore.getState(), "openCanvasZone")
      .mockImplementation(() => {});
    const copyFeatureContract = vi
      .spyOn(useStudioStore.getState(), "copyFeatureContract")
      .mockResolvedValue(undefined);

    render(<CockpitView />);

    expect(screen.getByText(/Prêt à coder · 88%/i)).toBeInTheDocument();
    expect(screen.getByText(/Prêt à coder · 52%/i)).toBeInTheDocument();
    expect(screen.getByText(/Prêt à coder · 20%/i)).toBeInTheDocument();

    const facturationBadge = screen.getByText(/Prêt à coder · 88%/i).closest("span");
    const clientsBadge = screen.getByText(/Prêt à coder · 52%/i).closest("span");
    const adminBadge = screen.getByText(/Prêt à coder · 20%/i).closest("span");
    expect(facturationBadge?.getAttribute("style")).toContain("var(--success-tint)");
    expect(clientsBadge?.getAttribute("style")).toContain("var(--warning-tint)");
    expect(adminBadge?.getAttribute("style")).toContain("var(--danger-tint)");

    const facturationCard = screen.getByText("facturation").closest('[role="button"]');
    expect(facturationCard).not.toBeNull();

    const copyBtn = within(facturationCard as HTMLElement).getByRole("button", {
      name: /Contrat Feature/i,
    });
    fireEvent.click(copyBtn);

    await waitFor(() => {
      expect(copyFeatureContract).toHaveBeenCalledWith("facturation");
    });
    expect(openCanvasZone).not.toHaveBeenCalled();

    fireEvent.click(facturationCard as HTMLElement);
    expect(openCanvasZone).toHaveBeenCalledWith("facturation");
  });

  it("renders Contrats de Feature par zone and copies Markdown contract in SpecsExportView", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    vi.spyOn(api, "fetchCompiledSpec").mockResolvedValue(SAMPLE_BUNDLE);
    const fetchContractSpy = vi.spyOn(api, "fetchFeatureContract").mockResolvedValue({
      zone: "facturation",
      surface_count: 3,
      markdown: "# Feature Contract: facturation",
      estimated_tokens: 420,
      contract_hash: "0123456789abcdef",
      task_tier: "tier2_multi_layer",
    });

    render(<SpecsExportView />);

    const section = screen.getByRole("region", { name: /Contrats de Feature par zone/i });
    expect(within(section).getByText("facturation")).toBeInTheDocument();
    expect(within(section).getByText("88%")).toBeInTheDocument();
    expect(within(section).getByText(/3 surfaces/i)).toBeInTheDocument();
    expect(within(section).getByText(/3\/3 intentions/i)).toBeInTheDocument();
    expect(within(section).getByText(/90% états/i)).toBeInTheDocument();
    expect(within(section).getByText(/2 wireframes/i)).toBeInTheDocument();

    const copyButtons = within(section).getAllByRole("button", {
      name: /Copier Contrat Feature/i,
    });
    fireEvent.click(copyButtons[0]);

    await waitFor(() => {
      expect(fetchContractSpy).toHaveBeenCalledWith("facturation");
      expect(writeText).toHaveBeenCalledWith("# Feature Contract: facturation");
    });
    expect(useStudioStore.getState().toast).toContain("420");
  });

  it("generates Day-0 starter flow (DEC-001 + Persona + 3 connected ghost Surfaces left-to-right)", async () => {
    const createDecision = vi
      .spyOn(useStudioStore.getState(), "createDecision")
      .mockImplementation(async (d) => d);
    const createPersona = vi
      .spyOn(useStudioStore.getState(), "createPersona")
      .mockImplementation(async (p) => p);
    const createSurface = vi
      .spyOn(useStudioStore.getState(), "createSurface")
      .mockImplementation(async (s) => s);
    const updateNodePosition = vi
      .spyOn(useStudioStore.getState(), "updateNodePosition")
      .mockResolvedValue(undefined);
    const setActiveTab = vi
      .spyOn(useStudioStore.getState(), "setActiveTab")
      .mockImplementation(() => {});

    render(<WelcomeView />);

    fireEvent.click(
      screen.getByRole("button", {
        name: /Générer un parcours initial \(3 écrans reliés\)/i,
      }),
    );

    await waitFor(() => {
      expect(createDecision).toHaveBeenCalledTimes(1);
      expect(createPersona).toHaveBeenCalledTimes(1);
      expect(createSurface).toHaveBeenCalledTimes(3);
      expect(updateNodePosition).toHaveBeenCalledTimes(3);
      expect(setActiveTab).toHaveBeenCalledWith("canvas");
    });

    expect(createDecision.mock.calls[0][0].code).toBe("DEC-001");

    const createdSurfaces = createSurface.mock.calls.map((call) => call[0] as Surface);
    const entry = createdSurfaces.find((s) => s.title === "Entrée");
    const list = createdSurfaces.find((s) => s.title === "Liste");
    const detail = createdSurfaces.find((s) => s.title === "Détail");
    expect(entry).toBeDefined();
    expect(list).toBeDefined();
    expect(detail).toBeDefined();
    expect(entry?.status).toBe("ghost");
    expect(list?.status).toBe("ghost");
    expect(detail?.status).toBe("ghost");
    expect(entry?.edges[0]?.target_id).toBe(list?.id);
    expect(list?.edges[0]?.target_id).toBe(detail?.id);

    const posById = new Map(
      updateNodePosition.mock.calls.map(([id, x, y]) => [id as string, { x: x as number, y: y as number }]),
    );
    expect(posById.get(entry!.id)!.x).toBeLessThan(posById.get(list!.id)!.x);
    expect(posById.get(list!.id)!.x).toBeLessThan(posById.get(detail!.id)!.x);
  });
});
