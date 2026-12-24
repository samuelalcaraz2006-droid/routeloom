import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api/client";
import { WireframeStudioView } from "../components/WireframeStudioView";
import type { Decision, PageIaBlueprint, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const BASE_SURFACE: Surface = {
  id: "surf_01j9srf0000000000000000501",
  title: "Gestion des commandes",
  summary: "Vue initiale",
  kind: "page",
  fidelity: "wireframe",
  status: "existing",
  archetype: "bulk_list",
  external_entry: false,
  object_refs: [],
  direct_object_refs: [],
  code_binding: {
    route_pattern: "/orders",
    entry_file: "src/app/(app)/orders/page.tsx",
    fingerprint: "11223344",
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
  wireframe: {
    blocks: [
      {
        block_type: "header",
        label: "En-tête Commandes",
        intent: "Situer l'utilisateur",
        priority: "P1",
        graph_refs: [],
        hidden_for_personas: [],
      },
      {
        block_type: "data_table",
        label: "Tableau Commandes",
        intent: "Parcourir les commandes",
        priority: "P2",
        graph_refs: [],
        hidden_for_personas: [],
      },
    ],
  },
  edges: [],
  signals: [],
  dom_probe_findings: [],
  validated_refs: {},
  created_at: "2026-12-24T08:00:00Z",
  updated_at: "2026-12-24T08:00:00Z",
  rev_hash: "aaaa1111",
};

const BASE_BLUEPRINT: PageIaBlueprint = {
  surface_id: BASE_SURFACE.id,
  surface_title: BASE_SURFACE.title,
  route_pattern: "/orders",
  inferred_archetype: "bulk_list",
  incoming_context: [],
  outgoing_targets: [],
  ranked_objects: [],
  cognitive_budget: {
    score: 24,
    level: "calm",
    p1_blocks: 1,
    p1_max: 3,
    primary_ctas: 1,
    object_count: 1,
    outgoing_business_edges: 0,
    divergent_personas: 0,
    warnings: [],
  },
  proposed_blocks: BASE_SURFACE.wireframe!.blocks,
  persona_previews: [],
  grill_questions: [
    {
      id: "gq_status",
      category: "flux",
      question: "Quel statut par défaut afficher ?",
      context: "Éviter une liste trop longue au chargement.",
    },
  ],
  unrepresented_rules: [],
  unrepresented_outgoing: [],
};

describe("Visual Wireframe Studio & Interactive Grill-me", () => {
  beforeEach(() => {
    useStudioStore.setState({
      decisions: [],
      surfaces: [BASE_SURFACE],
      personas: [],
      scenarios: [],
      rules: [],
      objects: [],
      selectedId: BASE_SURFACE.id,
      previewProfiles: [],
      activePreviewProfileId: null,
      fetchPageIa: vi.fn().mockResolvedValue(BASE_BLUEPRINT),
      updateSurface: vi.fn().mockResolvedValue(BASE_SURFACE),
    });
  });

  it("switches viewport (Desktop/Mobile) and simulated states", () => {
    render(<WireframeStudioView />);

    fireEvent.click(screen.getByRole("button", { name: /^Mobile$/i }));
    expect(screen.getByText("390px")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Chargement$/i }));
    expect(screen.getByLabelText("Aperçu état chargement")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Vide$/i }));
    expect(screen.getByLabelText("Aperçu état vide")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Erreur$/i }));
    expect(screen.getByLabelText("Aperçu état erreur")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Non autorisé$/i }));
    expect(screen.getByLabelText("Aperçu état non autorisé")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /^Normal$/i }));
    expect(screen.getByText("En-tête Commandes")).toBeInTheDocument();
  });

  it("opens BlockInspectorPanel on click, edits block, and reorders via drag-and-drop", () => {
    render(<WireframeStudioView />);

    const headerCard = screen.getByRole("button", { name: /Bloc 1 : En-tête Commandes/i });
    fireEvent.click(headerCard);

    expect(screen.getByLabelText("Inspecteur du bloc 1")).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Libellé du bloc 1"), {
      target: { value: "Nouveau titre Commandes" },
    });
    expect(screen.getByText("Nouveau titre Commandes")).toBeInTheDocument();
    expect(screen.getByText("Non enregistré")).toBeInTheDocument();

    // Drag block 1 onto block 2 to reorder and switch priority.
    const tableCard = screen.getByRole("button", { name: /Bloc 2 : Tableau Commandes/i });
    const dataTransfer = {
      effectAllowed: "move",
      dropEffect: "move",
      data: {} as Record<string, string>,
      setData(k: string, v: string) { this.data[k] = v; },
      getData(k: string) { return this.data[k] ?? ""; },
    };
    fireEvent.dragStart(screen.getByRole("button", { name: /Bloc 1 : Nouveau titre Commandes/i }), { dataTransfer });
    fireEvent.dragOver(tableCard, { dataTransfer });
    fireEvent.drop(tableCard, { dataTransfer });

    expect(screen.getByRole("button", { name: /Bloc 2 : Nouveau titre Commandes/i })).toBeInTheDocument();
  });

  it("executes all 4 InteractiveGrillPanel persistence actions with confirmation badges", async () => {
    const createdDecision: Decision = {
      id: "dec_01j9dec0000000000000000501",
      code: "DEC-001",
      title: "Quel statut par défaut afficher ?",
      status: "active",
      statement: "Filtrer sur En cours par défaut",
      rationale: "",
      alternatives_rejected: [],
      depends_on: [],
      origin: "human",
      reviewed_by: "human",
      created_at: "2026-12-24T08:00:00Z",
      updated_at: "2026-12-24T08:00:00Z",
      rev_hash: "feed1234",
      validated_refs: {},
    };
    const createDecision = vi.fn().mockResolvedValue(createdDecision);
    const createRule = vi.fn().mockResolvedValue({
      id: "rm_01j9rm0000000000000000501",
      code: "RM-001",
      title: "Quel statut par défaut afficher ?",
      statement: "Filtrer sur En cours par défaut",
      severity: "should",
      surface_ids: [BASE_SURFACE.id],
      created_at: "2026-12-24T08:00:00Z",
      updated_at: "2026-12-24T08:00:00Z",
      rev_hash: "beef5678",
      validated_refs: {},
    });
    const updateSurface = vi.fn().mockResolvedValue(BASE_SURFACE);

    useStudioStore.setState({ createDecision, createRule, updateSurface });

    render(<WireframeStudioView />);
    await waitFor(() => {
      expect(screen.getByTestId("page-ia-banner")).toBeInTheDocument();
    });

    fireEvent.click(screen.getByRole("button", { name: /Objets classés & Grill-me de cette page/i }));

    const decisionBtn = screen.getByRole("button", { name: /Enregistrer en Décision/i });
    const ruleBtn = screen.getByRole("button", { name: /Créer Règle métier/i });
    const intentBtn = screen.getByRole("button", { name: /Mettre à jour l'Intention/i });
    const addP2Btn = screen.getByRole("button", { name: /Ajouter bloc P2/i });

    expect(decisionBtn).toBeDisabled();
    expect(ruleBtn).toBeDisabled();
    expect(intentBtn).toBeDisabled();
    expect(addP2Btn).toBeDisabled();

    fireEvent.change(screen.getByLabelText(/Réponse à : Quel statut par défaut afficher/i), {
      target: { value: "Filtrer sur En cours par défaut" },
    });

    fireEvent.click(decisionBtn);
    await waitFor(() => {
      expect(createDecision).toHaveBeenCalledTimes(1);
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          validated_refs: { [createdDecision.id]: createdDecision.rev_hash },
        }),
      );
      expect(screen.getByText("Décision DEC-001 créée & liée")).toBeInTheDocument();
    });

    fireEvent.click(ruleBtn);
    await waitFor(() => {
      expect(createRule).toHaveBeenCalledWith(
        expect.objectContaining({
          code: "RM-001",
          severity: "should",
          surface_ids: [BASE_SURFACE.id],
          statement: "Filtrer sur En cours par défaut",
        }),
      );
      expect(screen.getByText("Règle RM-001 créée")).toBeInTheDocument();
    });

    fireEvent.click(intentBtn);
    await waitFor(() => {
      expect(updateSurface).toHaveBeenCalledWith(
        expect.objectContaining({
          summary: expect.stringContaining("Filtrer sur En cours par défaut"),
        }),
      );
      expect(screen.getByText("Intention mise à jour")).toBeInTheDocument();
    });

    fireEvent.click(addP2Btn);
    expect(screen.getByText("Bloc P2 ajouté (non enregistré)")).toBeInTheDocument();
    expect(screen.getByText("3 blocs")).toBeInTheDocument();
  });

  it("augments Grill-me questions via BYO-AI endpoint", async () => {
    const grillSpy = vi.spyOn(api, "runAiGrill").mockResolvedValue({
      surface_id: BASE_SURFACE.id,
      source: "ai",
      provider: "openai_compatible",
      questions: [
        {
          id: "ai_q1",
          category: "risk",
          question: "Que se passe-t-il si le réseau coupe pendant l'action ?",
          context: "Mode hors ligne",
        },
      ],
    });

    useStudioStore.setState({
      surfaces: [BASE_SURFACE],
      selectedId: BASE_SURFACE.id,
      decisions: [],
      rules: [],
      personas: [],
    });

    render(<WireframeStudioView />);
    fireEvent.click(await screen.findByRole("button", { name: /Objets classés & Grill-me de cette page/i }));
    fireEvent.click(await screen.findByRole("button", { name: /Approfondir \(BYO-AI\)/i }));

    await waitFor(() => expect(grillSpy).toHaveBeenCalledWith(BASE_SURFACE.id));
    expect(
      await screen.findByText(/Que se passe-t-il si le réseau coupe pendant l'action/i),
    ).toBeInTheDocument();
    expect(screen.getByText(/BYO-AI · openai_compatible/i)).toBeInTheDocument();
  });
});
