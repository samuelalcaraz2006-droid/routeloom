import { ReactFlowProvider } from "@xyflow/react";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { InspectorDrawer } from "../components/InspectorDrawer";
import { ScenariosView } from "../components/ScenariosView";
import { SurfaceNode } from "../components/SurfaceNode";
import type { Persona, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const BASE_SURFACE: Surface = {
  id: "surf_01j90000000000000000000061",
  title: "Intervention terrain",
  summary: "Fiche d'intervention mobile",
  kind: "page",
  zone: "field",
  external_entry: false,
  status: "existing",
  fidelity: "wireframe",
  states: {
    normal: "covered",
    empty: "covered",
    loading: "draft",
    error: "missing",
    unauthorized: "na",
  },
  code_binding: {
    route_pattern: "/field/jobs",
    entry_file: "app/field/jobs/page.tsx",
    fingerprint: "abc12345",
    origin: "manual",
    confidence: "manual",
  },
  object_refs: [],
  direct_object_refs: [],
  edges: [],
  signals: [
    {
      id: "sig_01",
      source: "support",
      severity: "high",
      summary: "Bouton valider trop petit avec des gants",
      count: 7,
    },
    {
      id: "sig_02",
      source: "analytics",
      severity: "medium",
      summary: "Taux d'abandon élevé en 3G",
      count: 14,
    },
  ],
  dom_probe_findings: [
    {
      viewport: "390x844",
      kind: "touch_target",
      selector: "button.submit-job",
      severity: "warning",
      message: "Hauteur de cible tactile 32px < 44px",
    },
  ],
  validated_refs: {},
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
};

const EMPTY_SURFACE: Surface = {
  ...BASE_SURFACE,
  id: "surf_01j90000000000000000000062",
  title: "Accueil bureau",
  signals: [],
  dom_probe_findings: [],
};

const BASE_PERSONA: Persona = {
  id: "pers_01j90000000000000000000061",
  name: "Technicien terrain",
  role: "technician",
  plan: "pro",
  context: "Travaille en extérieur",
  frequency: "daily",
  tech_comfort: "medium",
  error_cost: "high",
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
  surface_access: {},
  validated_refs: {},
};

function renderSurfaceNode(surface: Surface) {
  return render(
    <ReactFlowProvider>
      <SurfaceNode
        id={surface.id}
        type="surface"
        selected={false}
        dragging={false}
        zIndex={1}
        selectable
        deletable
        draggable
        isConnectable
        positionAbsoluteX={0}
        positionAbsoluteY={0}
        data={{
          surface,
          isStale: false,
          isImpacted: false,
          isExpanded: false,
          onToggleExpand: vi.fn(),
          onSelect: vi.fn(),
        }}
      />
    </ReactFlowProvider>,
  );
}

describe("v0.6 Terrain Réel UI", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      guidanceProfile: "standard",
      surfaces: [BASE_SURFACE, EMPTY_SURFACE],
      decisions: [],
      scenarios: [],
      rules: [],
      objects: [],
      personas: [BASE_PERSONA],
      proposals: [],
      parityReports: [],
      trackerLinks: [],
      statuses: {},
      diagnostics: null,
      selectedId: BASE_SURFACE.id,
      inspectorOpen: true,
      refreshGraph: vi.fn().mockResolvedValue(undefined),
      setToast: vi.fn(),
    });
  });

  it("edits and persists FieldConstraints inside ScenariosView PersonaEditor", async () => {
    const updatePersona = vi.fn().mockImplementation(async (p: Persona) => p);
    useStudioStore.setState({ updatePersona });

    render(<ScenariosView />);

    expect(screen.getByText("Contraintes terrain")).toBeInTheDocument();

    fireEvent.change(screen.getByLabelText("Appareil principal"), {
      target: { value: "mobile" },
    });
    fireEvent.change(screen.getByLabelText("Environnement"), {
      target: { value: "extérieur plein soleil" },
    });
    fireEvent.change(screen.getByLabelText("Réseau"), {
      target: { value: "3G instable" },
    });
    fireEvent.change(screen.getByLabelText("Pression temporelle"), {
      target: { value: "high" },
    });
    fireEvent.change(screen.getByLabelText("Cible tactile min. (px)"), {
      target: { value: "52" },
    });
    fireEvent.click(screen.getByLabelText(/Contraste AAA requis/i));
    fireEvent.click(screen.getByLabelText(/Retry hors-ligne \/ 3G requis/i));

    fireEvent.click(screen.getByRole("button", { name: "Enregistrer" }));

    await waitFor(() => {
      expect(updatePersona).toHaveBeenCalledTimes(1);
    });

    const saved = updatePersona.mock.calls[0][0] as Persona;
    expect(saved.field_constraints).toEqual({
      device: "mobile",
      environment: "extérieur plein soleil",
      network: "3G instable",
      time_pressure: "high",
      min_touch_target_px: 52,
      require_aaa_contrast: true,
      offline_retry_required: true,
    });
  });

  it("shows compact signals and DOM probe badges on SurfaceNode only when present", () => {
    const { rerender } = renderSurfaceNode(BASE_SURFACE);

    expect(screen.getByText("2 signaux")).toBeInTheDocument();
    expect(screen.getByText("1 DOM")).toBeInTheDocument();
    expect(screen.getByLabelText("2 signaux utilisateurs")).toBeInTheDocument();
    expect(screen.getByLabelText("1 constat sonde DOM")).toBeInTheDocument();

    rerender(
      <ReactFlowProvider>
        <SurfaceNode
          id={EMPTY_SURFACE.id}
          type="surface"
          selected={false}
          dragging={false}
          zIndex={1}
          selectable
          deletable
          draggable
          isConnectable
          positionAbsoluteX={0}
          positionAbsoluteY={0}
          data={{
            surface: EMPTY_SURFACE,
            isStale: false,
            isImpacted: false,
            isExpanded: false,
            onToggleExpand: vi.fn(),
            onSelect: vi.fn(),
          }}
        />
      </ReactFlowProvider>,
    );

    expect(screen.queryByText(/signal/i)).not.toBeInTheDocument();
    expect(screen.queryByText(/DOM/)).not.toBeInTheDocument();
  });

  it("renders InspectorDrawer signals & DOM probe panels and submits a new signal", async () => {
    const addSignalSpy = vi
      .spyOn(api, "addSurfaceSignal")
      .mockResolvedValue(BASE_SURFACE);
    const refreshGraph = vi.fn().mockResolvedValue(undefined);
    const setToast = vi.fn();
    useStudioStore.setState({ refreshGraph, setToast });

    render(<InspectorDrawer />);

    expect(screen.getByText(/Signaux utilisateurs \(2\)/i)).toBeInTheDocument();
    expect(screen.getByText("Bouton valider trop petit avec des gants")).toBeInTheDocument();
    expect(screen.getByText("×7")).toBeInTheDocument();
    expect(screen.getByText(/Sonde DOM \(1\)/i)).toBeInTheDocument();
    expect(screen.getByText("390x844")).toBeInTheDocument();
    expect(screen.getByText("touch_target")).toBeInTheDocument();
    expect(screen.getByText("button.submit-job")).toBeInTheDocument();
    expect(screen.getByText(/routeloom probe import <file\.json>/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Ajouter un signal" }));
    fireEvent.change(screen.getByLabelText("Source"), {
      target: { value: "feedback" },
    });
    fireEvent.change(screen.getByLabelText("Sévérité"), {
      target: { value: "critical" },
    });
    fireEvent.change(screen.getByLabelText("Occurrences"), {
      target: { value: "3" },
    });
    fireEvent.change(screen.getByLabelText("Résumé terrain"), {
      target: { value: "Perte de saisie lors d'une coupure 3G" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Enregistrer le signal" }));

    await waitFor(() => {
      expect(addSignalSpy).toHaveBeenCalledTimes(1);
      expect(refreshGraph).toHaveBeenCalledTimes(1);
    });

    const [surfaceId, signalPayload] = addSignalSpy.mock.calls[0];
    expect(surfaceId).toBe(BASE_SURFACE.id);
    expect(signalPayload).toMatchObject({
      source: "feedback",
      severity: "critical",
      summary: "Perte de saisie lors d'une coupure 3G",
      count: 3,
    });
    expect(signalPayload.id).toMatch(/^sig_/);
  });

  it("runs a live DOM probe from InspectorDrawer and reports count & duration", async () => {
    const probeSpy = vi.spyOn(api, "runLiveDomProbe").mockResolvedValue({
      url: "http://127.0.0.1:3000/field/jobs",
      viewport_mobile_overflow_px: 12,
      viewport_desktop_overflow_px: 0,
      findings: [
        {
          viewport: "375x812",
          kind: "horizontal_overflow",
          selector: "main > table",
          severity: "high",
          message: "Element causes 12px horizontal overflow on mobile (375x812)",
        },
      ],
      duration_ms: 842,
    });
    const refreshGraph = vi.fn().mockResolvedValue(undefined);
    const setToast = vi.fn();
    useStudioStore.setState({ refreshGraph, setToast });

    render(<InspectorDrawer />);

    const urlInput = screen.getByLabelText("URL loopback locale") as HTMLInputElement;
    expect(urlInput.value).toBe("http://127.0.0.1:3000/field/jobs");

    fireEvent.click(screen.getByRole("button", { name: "Lancer sonde DOM live" }));

    await waitFor(() => {
      expect(probeSpy).toHaveBeenCalledWith(
        BASE_SURFACE.id,
        "http://127.0.0.1:3000/field/jobs",
      );
      expect(refreshGraph).toHaveBeenCalledTimes(1);
      expect(setToast).toHaveBeenCalledWith(
        "Sonde DOM terminée : 1 constat(s) (842 ms).",
      );
    });
  });
});
