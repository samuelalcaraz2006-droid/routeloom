import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ArtDirectionWizard } from "../components/da/ArtDirectionWizard";
import { LiveVariantRemix } from "../components/da/LiveVariantRemix";
import { RegistryRadarPanel } from "../components/da/RegistryRadarPanel";
import {
  buildSandboxHtml,
  contrastRatio,
  CURATED_PALETTES,
  escapeHtml,
  extractProjectPalette,
  wcagGrade,
} from "../components/da/sandboxHtmlBuilder";
import type { DesignContract, DomainObject, Surface } from "../generated";
import { useStudioStore } from "../store/useStudioStore";

const XSS_SURFACE: Surface = {
  id: "surf_01j90000000000000000000101",
  title: 'Devis <script>alert("xss")</script> Terrain',
  summary: "Résumé avec 'quotes' & <img src=x onerror=alert(1)>",
  kind: "page",
  zone: "devis",
  external_entry: false,
  status: "existing",
  fidelity: "shipped",
  states: {
    normal: "covered",
    empty: "missing",
    loading: "covered",
    error: "covered",
    unauthorized: "na",
  },
  code_binding: {
    route_pattern: "/devis/[id]",
    entry_file: "app/devis/[id]/page.tsx",
    fingerprint: "abc12345",
    origin: "manual",
    confidence: "manual",
  },
  object_refs: ["obj_01j90000000000000000000201"],
  direct_object_refs: [],
  edges: [
    {
      target_id: "surf_01j90000000000000000000102",
      kind: "navigation",
      trigger: 'Valider <b>"devis"</b>',
    },
  ],
  signals: [],
  dom_probe_findings: [],
  wireframe: {
    blocks: [
      {
        block_type: "summary_header",
        label: "Bloc P1 Critique",
        intent: "Afficher le montant total",
        priority: "P1",
        graph_refs: [],
        hidden_for_personas: [],
      },
      {
        block_type: "line_items",
        label: "Bloc P2 Lignes",
        intent: "Lister les prestations",
        priority: "P2",
        graph_refs: [],
        hidden_for_personas: [],
      },
      {
        block_type: "audit_panel",
        label: "Bloc P3 Journal",
        intent: "Historique de validation",
        priority: "P3",
        graph_refs: [],
        hidden_for_personas: [],
      },
    ],
  },
  validated_refs: {},
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
};

const SECOND_SURFACE: Surface = {
  ...XSS_SURFACE,
  id: "surf_01j90000000000000000000102",
  title: "Factures Client",
  summary: "Suivi des encaissements",
  code_binding: {
    route_pattern: "/factures",
    entry_file: "app/factures/page.tsx",
    fingerprint: "def67890",
    origin: "manual",
    confidence: "manual",
  },
  edges: [],
  wireframe: undefined,
};

const SAMPLE_OBJECT: DomainObject = {
  id: "obj_01j90000000000000000000201",
  name: "Devis<Pro>",
  description: "Objet métier de test",
  created_at: "2026-12-24T10:00:00Z",
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
  endpoints: [],
  fields: [
    { name: "montant_ht", field_type: "number", required: true, notes: "" },
    { name: "client_nom", field_type: "string", required: true, notes: "" },
  ],
  raw_policies: [],
  endpoint_audits: [],
  rls_matrix: {},
  validated_refs: {},
};

const SAMPLE_DESIGN: DesignContract = {
  theme_summary: "Style éditorial",
  source_files: ["app/globals.css"],
  canonical_glossary: [],
  anti_patterns: [],
  updated_at: "2026-12-24T10:00:00Z",
  rev_hash: "00000001",
  tokens: [
    { name: "--brand-core", value: "#14294a", category: "color", source_file: "app/globals.css" },
    { name: "--primary", value: "var(--brand-core)", category: "color", source_file: "app/globals.css" },
    { name: "--background", value: "#faf7f2", category: "color", source_file: "app/globals.css" },
    { name: "--foreground", value: "#1c1917", category: "color", source_file: "app/globals.css" },
    { name: "--keep-me", value: "16px", category: "spacing", source_file: "app/globals.css" },
  ],
  components: [],
  approved_registries: [],
  expressiveness_by_zone: {},
  motion_profile: {
    style: "tactile",
    duration_ms_min: 120,
    duration_ms_max: 220,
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
    layer_layout: "split_editorial",
    layer_palette: "project",
    layer_motion: "spring_220",
  },
};

function mockJsonResponse(body: unknown, ok = true, status = 200) {
  return Promise.resolve({
    ok,
    status,
    json: () => Promise.resolve(body),
  } as Response);
}

describe("Pillar B2 — Sandboxed DA Studio, BYO-AI & Live Registry Radar", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  beforeEach(() => {
    useStudioStore.setState({
      design: SAMPLE_DESIGN,
      surfaces: [XSS_SURFACE, SECOND_SURFACE],
      objects: [SAMPLE_OBJECT],
      setToast: vi.fn(),
    });
  });

  it("sandboxHtmlBuilder escapes XSS strictly and renders real surface, P1/P2/P3 blocks, objects, edges, states & WCAG", () => {
    expect(escapeHtml(`<script>"a"&'b'</script>`)).toBe(
      "&lt;script&gt;&quot;a&quot;&amp;&#39;b&#39;&lt;/script&gt;",
    );
    expect(extractProjectPalette(SAMPLE_DESIGN).accent).toBe("#14294a");
    expect(wcagGrade(contrastRatio("#1c1917", "#faf7f2"))).toBe("AAA");

    const html = buildSandboxHtml({
      surface: XSS_SURFACE,
      objects: [SAMPLE_OBJECT],
      layout: "bento_dense",
      palette: CURATED_PALETTES[1],
      fontPairing: "technical_mono",
      motion: "kinetic_380",
      state: "normal",
      viewport: "mobile",
      reducedMotion: true,
    });

    expect(html).not.toContain('<script>alert("xss")</script>');
    expect(html).not.toContain("<img src=x onerror=alert(1)>");
    expect(html).not.toContain("Devis<Pro>");
    expect(html).toContain("&lt;script&gt;alert(&quot;xss&quot;)&lt;/script&gt;");
    expect(html).toContain("/devis/[id]");
    expect(html).toContain("Bloc P1 Critique");
    expect(html).toContain("badge-p1");
    expect(html).toContain("Bloc P2 Lignes");
    expect(html).toContain("Bloc P3 Journal");
    expect(html).toContain("badge-p3");
    expect(html).toContain("montant_ht");
    expect(html).toContain("client_nom");
    expect(html).toContain("Devis&lt;Pro&gt;");
    expect(html).toContain("Valider &lt;b&gt;&quot;devis&quot;&lt;/b&gt;");
    expect(html).toContain('data-viewport="mobile"');
    expect(html).toContain("prefers-reduced-motion: reduce");

    const errHtml = buildSandboxHtml({
      surface: SECOND_SURFACE,
      objects: [],
      layout: "app_sidebar",
      palette: CURATED_PALETTES[0],
      fontPairing: "editorial",
      motion: "reduced",
      state: "error",
      viewport: "desktop",
      reducedMotion: false,
    });
    expect(errHtml).toContain('data-state="error"');
    expect(errHtml).toContain("Réessayer");
  });

  it("LiveVariantRemix switches real surfaces/states/layers inside sandboxed iframe and applies real DesignToken[]", async () => {
    const saveDesignContract = vi.fn().mockImplementation(async (d: DesignContract) => d);
    useStudioStore.setState({ saveDesignContract });

    render(<LiveVariantRemix />);

    const iframe = screen.getByTitle(/Aperçu sandboxé/i) as HTMLIFrameElement;
    expect(iframe).toHaveAttribute("sandbox", "allow-scripts");
    expect(iframe.getAttribute("srcdoc")).toContain("/devis/[id]");

    // Switch real surface
    fireEvent.change(screen.getByLabelText("Choisir une surface"), {
      target: { value: SECOND_SURFACE.id },
    });
    expect(iframe.getAttribute("srcdoc")).toContain("Factures Client");
    expect(iframe.getAttribute("srcdoc")).toContain("/factures");

    // Switch state & viewport
    fireEvent.click(screen.getByRole("button", { name: "Chargement" }));
    expect(iframe.getAttribute("srcdoc")).toContain('data-state="loading"');
    fireEvent.click(screen.getByRole("button", { name: "Mobile 375" }));
    expect(iframe.style.width).toBe("375px");

    // Switch all 4 layers
    fireEvent.click(screen.getByRole("button", { name: "Bento dense" }));
    fireEvent.change(screen.getByLabelText("Couche Palette"), {
      target: { value: "obsidian_cobalt" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Tech Mono" }));
    fireEvent.click(screen.getByRole("button", { name: "Cinétique (380ms)" }));

    const card = screen.getByTestId("remix-preview-card");
    expect(card).toHaveAttribute("data-layout", "bento_dense");
    expect(card).toHaveAttribute("data-palette", "obsidian_cobalt");
    expect(card).toHaveAttribute("data-typo", "technical_mono");
    expect(card).toHaveAttribute("data-motion", "kinetic_380");

    // Apply writes real resolved DesignToken[] while preserving unrelated tokens
    fireEvent.click(screen.getByRole("button", { name: /Appliquer au Contrat Design/i }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(1));
    const saved = saveDesignContract.mock.calls[0][0] as DesignContract;
    const tokenMap = new Map(saved.tokens.map((t) => [t.name, t.value]));
    expect(tokenMap.get("--background")).toBe("#0f172a");
    expect(tokenMap.get("--foreground")).toBe("#f8fafc");
    expect(tokenMap.get("--card")).toBe("#1e293b");
    expect(tokenMap.get("--border")).toBe("#334155");
    expect(tokenMap.get("--muted-foreground")).toBe("#94a3b8");
    expect(tokenMap.get("--primary")).toBe("#38bdf8");
    expect(tokenMap.get("--primary-foreground")).toBe("#082f49");
    expect(tokenMap.get("--keep-me")).toBe("16px");
    expect(saved.motion_profile?.duration_ms_max).toBe(380);
  });

  it("ArtDirectionWizard triggers live Rebond du DA on reject, applies direction tokens, and manages BYO-AI config", async () => {
    const saveDesignContract = vi.fn().mockImplementation(async (d: DesignContract) => d);
    useStudioStore.setState({ saveDesignContract });

    const fetchMock = vi.fn((url: string, init?: RequestInit) => {
      if (url === "/api/ai/art-direction") {
        return mockJsonResponse({
          source: "maieutic-local",
          summary: "Rebond généré",
          rebound_note: "Nous avons écarté l'approche trop tactile pour un rythme éditorial net.",
          directions: [
            {
              id: "encre_calme",
              name: "Encre Calme",
              tagline: "Sobre et lisible",
              layout: "split_editorial",
              palette: {
                bg: "#fcfaf6",
                card: "#ffffff",
                border: "#e5dfd3",
                ink: "#171717",
                muted: "#525252",
                accent: "#0f766e",
                accent_ink: "#ffffff",
              },
              font_pairing: "editorial",
              motion_ms: 120,
              rationale: "Contraste élevé sans bruit",
              fixes_rejected: "Évite la surcharge visuelle rejetée",
            },
          ],
        });
      }
      if (url === "/api/ai/config" && (!init?.method || init.method === "GET")) {
        return mockJsonResponse({
          provider_kind: "openai_compatible",
          base_url: "https://openrouter.ai/api/v1",
          model: "anthropic/claude-3.5-sonnet",
          api_key_env: "OPENROUTER_API_KEY",
          cli_binary: "",
          cli_args: [],
          api_key_present: true,
          offline: false,
          no_ai: false,
        });
      }
      if (url === "/api/ai/config" && init?.method === "PUT") {
        return mockJsonResponse({
          ...JSON.parse(String(init.body)),
          api_key_present: true,
          offline: false,
          no_ai: false,
        });
      }
      if (url === "/api/ai/test") {
        return mockJsonResponse({
          ok: true,
          provider: "OpenRouter",
          latency_ms: 142,
          message: "Connexion vérifiée",
        });
      }
      return mockJsonResponse({ error: "unexpected" }, false, 404);
    });
    vi.stubGlobal("fetch", fetchMock);

    render(<ArtDirectionWizard />);

    // Reject triggers rebound
    fireEvent.click(screen.getByRole("button", { name: "Je déteste Terrain Tactile" }));
    await waitFor(() => expect(screen.getByTestId("da-rebound-panel")).toBeInTheDocument());
    expect(screen.getByText("Maïeutique locale")).toBeInTheDocument();
    expect(screen.getByText(/Évite la surcharge visuelle rejetée/i)).toBeInTheDocument();

    // 1-click Apply writes real palette tokens
    fireEvent.click(screen.getByRole("button", { name: "Appliquer Encre Calme" }));
    await waitFor(() => expect(saveDesignContract).toHaveBeenCalledTimes(1));
    const applied = saveDesignContract.mock.calls[0][0] as DesignContract;
    expect(applied.tokens.find((t) => t.name === "--primary")?.value).toBe("#0f766e");

    // Open collapsible BYO-AI drawer, save & test
    fireEvent.click(screen.getByRole("button", { name: /Configuration BYO-AI/i }));
    await waitFor(() => expect(screen.getByText("Clé détectée")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "Enregistrer config IA" }));
    await waitFor(() =>
      expect(fetchMock).toHaveBeenCalledWith(
        "/api/ai/config",
        expect.objectContaining({ method: "PUT" }),
      ),
    );
    fireEvent.click(screen.getByRole("button", { name: "Tester le fournisseur" }));
    await waitFor(() => expect(screen.getByText("Connexion vérifiée")).toBeInTheDocument());
  });

  it("RegistryRadarPanel shows Déjà installé badges, filters installed items, and runs live registry search", async () => {
    const fetchMock = vi.fn((url: string) => {
      if (url === "/api/design/registries") {
        return mockJsonResponse([
          {
            name: "Lucide",
            url: "https://lucide.dev",
            category: "icons",
            install_cmd: "npm install lucide-react",
            js_weight_note: "Léger",
            when_to_use: "Icônes UI",
            when_to_avoid: "Illustrations complexes",
            installed: true,
            installed_version: "0.487.0",
          },
          {
            name: "GSAP",
            url: "https://gsap.com",
            category: "motion_engine",
            install_cmd: "npm install gsap",
            js_weight_note: "Moyen",
            when_to_use: "Timelines",
            when_to_avoid: "Écrans denses",
            installed: false,
            installed_version: null,
          },
        ]);
      }
      if (url.startsWith("/api/design/registries/live?q=")) {
        return mockJsonResponse({
          source: "live",
          items: [
            {
              name: "data-table",
              type: "registry:ui",
              description: "Tableau triable accessible",
              install_cmd: "npx shadcn@latest add data-table",
            },
          ],
        });
      }
      return mockJsonResponse({ error: "unexpected" }, false, 404);
    });
    vi.stubGlobal("fetch", fetchMock);

    render(<RegistryRadarPanel />);

    await waitFor(() =>
      expect(screen.getByText("Déjà installé (v0.487.0)")).toBeInTheDocument(),
    );
    expect(screen.getByText("GSAP")).toBeInTheDocument();

    // Filter to installed only
    fireEvent.click(screen.getByRole("button", { name: /Installés dans le projet/i }));
    expect(screen.getByText("Lucide")).toBeInTheDocument();
    expect(screen.queryByText("GSAP")).not.toBeInTheDocument();

    // Live registry search
    fireEvent.change(screen.getByLabelText("Rechercher dans le registre live"), {
      target: { value: "table" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Chercher en live" }));
    await waitFor(() => expect(screen.getByText("source: live")).toBeInTheDocument());
    expect(screen.getByText("data-table")).toBeInTheDocument();
    expect(screen.getByText("npx shadcn@latest add data-table")).toBeInTheDocument();
  });
});
