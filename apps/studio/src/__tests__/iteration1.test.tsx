import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CockpitView } from "../components/CockpitView";
import { InspectorDrawer } from "../components/InspectorDrawer";
import { SidebarNav } from "../components/SidebarNav";
import type { Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SURF_A: Surface = {
  id: "surf_01j9i10000000000000000001",
  title: "Affaires",
  summary: "Discovered route `/espace/affaires`",
  kind: "page",
  fidelity: "live_mockup",
  status: "existing",
  zone: "app",
  external_entry: false,
  object_refs: [],
  direct_object_refs: [],
  code_binding: {
    route_pattern: "/espace/affaires",
    entry_file: "src/app/affaires/page.tsx",
    fingerprint: "11111111",
    origin: "scanner-nextjs",
    confidence: "exact",
  },
  states: {
    normal: "covered",
    empty: "missing",
    loading: "covered",
    error: "covered",
    unauthorized: "na",
  },
  edges: [],
  signals: [],
  dom_probe_findings: [],
  validated_refs: {},
  created_at: "2026-12-24T08:00:00Z",
  updated_at: "2026-12-24T08:00:00Z",
  rev_hash: "11111111",
};

const SURF_B: Surface = {
  ...SURF_A,
  id: "surf_01j9i10000000000000000002",
  title: "Factures",
  summary: "Suivi des factures clients.",
  zone: "app/v2",
  code_binding: {
    route_pattern: "/espace/v2/factures",
    entry_file: "src/app/v2/factures/page.tsx",
    fingerprint: "22222222",
    origin: "scanner-nextjs",
    confidence: "exact",
  },
};

describe("Iteration 1 usability foundations", () => {
  beforeEach(() => {
    useStudioStore.setState({
      surfaces: [SURF_A, SURF_B],
      decisions: [],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      trackerLinks: [],
      proposals: [],
      parityReports: [
        {
          replacement_id: SURF_B.id,
          target_id: SURF_A.id,
          replacement_title: SURF_B.title,
          target_title: SURF_A.title,
          replacement_route: "/espace/v2/factures",
          target_route: "/espace/affaires",
          is_suggested: true,
          parity_score: 75,
          states_covered: 3,
          states_target_total: 4,
          missing_states_vs_target: ["empty"],
          missing_objects_vs_target: [],
          missing_rules_vs_target: [],
          missing_outgoing_vs_target: [],
        },
      ],
      design: null,
      statuses: {},
      selectedId: SURF_A.id,
      inspectorOpen: true,
      activeTab: "cockpit",
      sidebarCollapsed: false,
      canvasZoneFilter: "all",
      toast: null,
      error: null,
    });
  });

  it("renders 4-section SidebarNav and toggles collapse", () => {
    render(<SidebarNav />);
    expect(screen.getByText("Pilotage")).toBeInTheDocument();
    expect(screen.getByText("Espace visuel")).toBeInTheDocument();
    expect(screen.getByText("Référentiel")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cockpit" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Design" })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "Replier le menu" }));
    expect(useStudioStore.getState().sidebarCollapsed).toBe(true);
  });

  it("renders CockpitView KPIs, actions, and navigates to filtered Canvas zone", () => {
    render(<CockpitView />);
    expect(screen.getByText("Cockpit produit")).toBeInTheDocument();
    expect(screen.getByText("1/2 avec intention rédigée")).toBeInTheDocument();
    expect(screen.getByText("Suggestions de refonte V1 ↔ V2")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /app\/v2/i }));
    expect(useStudioStore.getState().activeTab).toBe("canvas");
    expect(useStudioStore.getState().canvasZoneFilter).toBe("app/v2");
  });

  it("allows editing title/summary, adding an outgoing transition, and deleting a Surface in InspectorDrawer", async () => {
    const updateSurface = vi.fn().mockResolvedValue(SURF_A);
    const deleteSurface = vi.fn().mockResolvedValue(undefined);
    useStudioStore.setState({ updateSurface, deleteSurface });

    render(<InspectorDrawer />);

    fireEvent.change(screen.getByLabelText("Titre"), { target: { value: "Affaires V2" } });
    fireEvent.change(screen.getByLabelText("Intention"), {
      target: { value: "Piloter les affaires actives." },
    });
    fireEvent.click(screen.getByRole("button", { name: /Enregistrer les modifications/i }));
    await waitFor(() =>
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          title: "Affaires V2",
          summary: "Piloter les affaires actives.",
        }),
      ),
    );

    fireEvent.change(screen.getByLabelText("Cible de la nouvelle transition"), {
      target: { value: SURF_B.id },
    });
    fireEvent.change(screen.getByLabelText("Déclencheur de la transition"), {
      target: { value: "Ouvrir factures" },
    });
    fireEvent.click(screen.getByRole("button", { name: /^Ajouter$/i }));
    await waitFor(() =>
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          edges: [
            expect.objectContaining({
              target_id: SURF_B.id,
              trigger: "Ouvrir factures",
              kind: "navigation",
            }),
          ],
        }),
      ),
    );

    fireEvent.click(screen.getByRole("button", { name: /Supprimer cette Surface/i }));
    fireEvent.click(screen.getByRole("button", { name: /Confirmer la suppression/i }));
    await waitFor(() => expect(deleteSurface).toHaveBeenCalledWith(SURF_A.id));
  });
});
