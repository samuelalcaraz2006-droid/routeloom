import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DesignSystemView } from "../components/DesignSystemView";
import { ArtDirectionWizard } from "../components/da/ArtDirectionWizard";
import { LiveVariantRemix } from "../components/da/LiveVariantRemix";
import { RegistryRadarPanel } from "../components/da/RegistryRadarPanel";
import type { DesignContract, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const SAMPLE_DESIGN: DesignContract = {
  theme_summary: "Style éditorial calme",
  source_files: ["app/globals.css"],
  canonical_glossary: ["Surface"],
  anti_patterns: ["Popup intrusif"],
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
  tokens: [
    {
      name: "--brand-500",
      value: "#6f61ff",
      category: "color",
      source_file: "app/globals.css",
    },
  ],
  components: [],
  approved_registries: [],
  expressiveness_by_zone: { billing: "surgical" },
  motion_profile: {
    style: "tactile",
    duration_ms_min: 120,
    duration_ms_max: 240,
    prefers_reduced_motion_fallback: true,
    allow_3d_depth: false,
  },
  art_direction: {
    door: "guided",
    selected_direction: "terrain_tactile",
    rejected_directions: [],
    calm_to_spectacular: 46,
    warm_to_surgical: 42,
    editorial_to_app: 72,
    reference_urls: [],
    layer_layout: "C",
    layer_palette: "C",
    layer_motion: "B",
  },
};

const SAMPLE_SURFACES: Surface[] = [
  {
    id: "surf_01j90000000000000000000021",
    title: "Devis Terrain",
    summary: "Création de devis mobile",
    kind: "page",
    zone: "devis",
    external_entry: false,
    status: "existing",
    fidelity: "shipped",
    states: {
      normal: "covered",
      empty: "covered",
      loading: "covered",
      error: "covered",
      unauthorized: "na",
    },
    code_binding: {
      route_pattern: "/devis",
      entry_file: "app/devis/page.tsx",
      fingerprint: "abc12345",
      origin: "manual",
      confidence: "manual",
    },
    object_refs: [],
    direct_object_refs: [],
    edges: [],
    signals: [],
    dom_probe_findings: [],
    validated_refs: {},
    created_at: "2026-12-24T10:00:00Z",
    updated_at: "2026-12-24T10:00:00Z",
    rev_hash: "00000001",
  },
];

describe("v0.6 Atelier DA Vivant", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    vi.stubGlobal(
      "fetch",
      vi.fn().mockRejectedValue(new Error("offline in unit test")),
    );
    useStudioStore.setState({
      design: SAMPLE_DESIGN,
      surfaces: SAMPLE_SURFACES,
      auditReport: {
        project_name: "Demo",
        generated_at: "2026-12-24T10:00:00Z",
        global_score: 82,
        axes: [],
        action_items: [],
        contrast_checks: [
          {
            fg_token: "--text-high",
            fg_value: "#0a0c11",
            bg_token: "--surface-s0",
            bg_value: "#ffffff",
            ratio_x100: 1920,
            aa_normal: true,
            aa_large: true,
            aaa_normal: true,
          },
        ],
        api_endpoints: [],
        e2e_covered_surfaces: 1,
        e2e_target_surfaces: 1,
        untested_surface_ids: [],
        migration_lints: [],
        external_findings: [],
        external_tools_used: [],
        markdown_brief: "# Audit",
      },
      setToast: vi.fn(),
    });
  });

  it("supports the 3 DA doors, active rejection, 3 human sliders, and saving art_direction", async () => {
    const saveDesignContract = vi.fn().mockImplementation(async (d: DesignContract) => {
      useStudioStore.setState({ design: d });
      return d;
    });
    const onJumpToTab = vi.fn();
    useStudioStore.setState({ saveDesignContract });

    render(<ArtDirectionWizard onJumpToTab={onJumpToTab} />);

    expect(screen.getByRole("button", { name: /Aiguille-moi/i })).toHaveAttribute(
      "aria-pressed",
      "true",
    );

    // Active rejection of currently selected direction clears selection
    fireEvent.click(screen.getByRole("button", { name: "Je déteste Terrain Tactile" }));
    expect(screen.getByText(/1 rejet\(s\) actif\(s\)/i)).toBeInTheDocument();

    // Move all 3 human sliders
    fireEvent.change(screen.getByLabelText("Calme ↔ Spectaculaire"), {
      target: { value: "80" },
    });
    fireEvent.change(screen.getByLabelText("Chaleureux ↔ Chirurgical"), {
      target: { value: "25" },
    });
    fireEvent.change(screen.getByLabelText("Éditorial ↔ Applicatif"), {
      target: { value: "35" },
    });

    // Switch to refs door, add & extract pattern
    fireEvent.click(screen.getByRole("button", { name: /J'ai des refs/i }));
    fireEvent.change(screen.getByLabelText("Ajouter une référence"), {
      target: { value: "https://linear.app" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter" }));
    expect(screen.getByText("https://linear.app")).toBeInTheDocument();
    expect(screen.getByText(/Console dense & contrastes nets/i)).toBeInTheDocument();

    // Save persists art_direction
    fireEvent.click(screen.getByRole("button", { name: /Enregistrer la DA/i }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(1));
    const saved = saveDesignContract.mock.calls[0][0] as DesignContract;
    expect(saved.art_direction).toMatchObject({
      door: "refs",
      selected_direction: "",
      rejected_directions: ["terrain_tactile"],
      calm_to_spectacular: 80,
      warm_to_surgical: 25,
      editorial_to_app: 35,
      reference_urls: ["https://linear.app"],
    });

    // Switch to free door and jump
    fireEvent.click(screen.getByRole("button", { name: /Studio libre/i }));
    fireEvent.click(screen.getByRole("button", { name: /Ouvrir Radar Librairies/i }));
    expect(onJumpToTab).toHaveBeenCalledWith("radar");
  });

  it("remixes layout/palette/motion layers live with reduced-motion toggle and saves", async () => {
    const saveDesignContract = vi.fn().mockImplementation(async (d: DesignContract) => d);
    useStudioStore.setState({ saveDesignContract });

    render(<LiveVariantRemix />);

    const card = screen.getByTestId("remix-preview-card");
    expect(card).toHaveAttribute("data-layout", "split_editorial");
    expect(card).toHaveAttribute("data-palette", "project");
    expect(card).toHaveAttribute("data-motion", "spring_220");

    // Change each layer independently
    const layoutGroup = screen.getByRole("group", { name: "Couche Layout" });
    fireEvent.click(layoutGroup.querySelectorAll("button")[1]); // bento_dense
    fireEvent.change(screen.getByLabelText("Couche Palette"), {
      target: { value: "obsidian_cobalt" },
    });
    const motionGroup = screen.getByRole("group", { name: "Couche Motion" });
    fireEvent.click(motionGroup.querySelectorAll("button")[2]); // kinetic_380

    expect(card).toHaveAttribute("data-layout", "bento_dense");
    expect(card).toHaveAttribute("data-palette", "obsidian_cobalt");
    expect(card).toHaveAttribute("data-motion", "kinetic_380");

    // Toggle reduced motion off -> verify live state changes
    const reducedBtn = screen.getByRole("button", { name: /prefers-reduced-motion/i });
    expect(card).toHaveAttribute("data-reduced-motion", "true");
    fireEvent.click(reducedBtn);
    expect(card).toHaveAttribute("data-reduced-motion", "false");

    // Save remix
    fireEvent.click(screen.getByRole("button", { name: /Appliquer au Contrat Design/i }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(1));
    const saved = saveDesignContract.mock.calls[0][0] as DesignContract;
    expect(saved.art_direction).toMatchObject({
      layer_layout: "bento_dense",
      layer_palette: "obsidian_cobalt",
      layer_motion: "kinetic_380",
    });
  });

  it("renders RegistryRadarPanel fallback catalog, approves registries, edits expressiveness/glossary/motion", async () => {
    const saveDesignContract = vi.fn().mockImplementation(async (d: DesignContract) => {
      useStudioStore.setState({ design: d });
      return d;
    });
    useStudioStore.setState({ saveDesignContract });

    render(<RegistryRadarPanel />);

    // Fallback catalog cards appear cleanly
    await waitFor(() => expect(screen.getByText("catalogue local")).toBeInTheDocument());
    expect(screen.getByText("shadcn/ui")).toBeInTheDocument();
    expect(screen.getByText("Magic UI")).toBeInTheDocument();
    expect(screen.getByText("Spline")).toBeInTheDocument();

    // 1-click approve saves immediately
    fireEvent.click(screen.getByRole("button", { name: "Approuver Magic UI" }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(1));
    expect((saveDesignContract.mock.calls[0][0] as DesignContract).approved_registries.map((r) => r.name)).toContain(
      "Magic UI",
    );

    // Expressiveness budget for detected zone "devis"
    const devisGroup = screen.getByRole("group", { name: "Expressivité devis" });
    fireEvent.click(devisGroup.querySelectorAll("button")[0]); // Expressive

    // Add canonical glossary & anti-pattern
    fireEvent.change(screen.getByLabelText("Ajouter un terme au glossaire"), {
      target: { value: "Chantier" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter à Glossaire canonique" }));
    fireEvent.change(screen.getByLabelText("Ajouter un anti-pattern"), {
      target: { value: "Néon gratuit" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Ajouter à Anti-patterns interdits" }));

    // Toggle allow_3d_depth and adjust duration_ms_max
    fireEvent.click(screen.getByLabelText(/Autoriser la profondeur 3D/i));
    fireEvent.change(screen.getByLabelText("duration_ms_max"), { target: { value: "320" } });

    fireEvent.click(screen.getByRole("button", { name: /Enregistrer règles & motion/i }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(2));
    const saved = saveDesignContract.mock.calls[1][0] as DesignContract;
    expect(saved.expressiveness_by_zone.devis).toBe("expressive");
    expect(saved.canonical_glossary).toContain("Chantier");
    expect(saved.anti_patterns).toContain("Néon gratuit");
    expect(saved.motion_profile?.allow_3d_depth).toBe(true);
    expect(saved.motion_profile?.duration_ms_max).toBe(320);
  });

  it("integrates all 4 tabs inside DesignSystemView without breaking Tokens & WCAG", async () => {
    render(<DesignSystemView />);

    expect(screen.getByRole("tab", { name: "Tokens & WCAG" })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getByTestId("wcag-section")).toBeInTheDocument();
    expect(screen.getAllByText("--brand-500").length).toBeGreaterThan(0);

    fireEvent.click(screen.getByRole("tab", { name: "Atelier DA (3 portes)" }));
    expect(screen.getByTestId("art-direction-wizard")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("tab", { name: "Variantes Live" }));
    expect(screen.getByTestId("live-variant-remix")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("tab", { name: "Radar Librairies & Expressivité" }));
    await waitFor(() => expect(screen.getByTestId("registry-radar-panel")).toBeInTheDocument());
  });
});
