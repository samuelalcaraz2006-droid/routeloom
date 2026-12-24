import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DesignSystemView } from "../components/DesignSystemView";
import { useStudioStore } from "../store/useStudioStore";

describe("v0.3.0-dev Studio features", () => {
  beforeEach(() => {
    useStudioStore.setState({
      design: {
        theme_summary: "Palette sobre orientée opérationnel.",
        source_files: ["src/app/globals.css", "DESIGN.md"],
        updated_at: "2026-12-24T08:00:00Z",
        rev_hash: "12345678",
        tokens: [
          {
            name: "--color-brand",
            value: "#0f766e",
            category: "color",
            source_file: "src/app/globals.css",
          },
          {
            name: "--font-sans",
            value: "Inter, sans-serif",
            category: "font",
            source_file: "src/app/globals.css",
          },
        ],
        components: [
          {
            name: "Button",
            source_file: "src/components/ui/button.tsx",
            kind: "primitive",
          },
        ],
        canonical_glossary: [],
        anti_patterns: [],
        approved_registries: [],
        expressiveness_by_zone: {},
      },
      toast: null,
      error: null,
    });
  });

  it("renders extracted design tokens, theme summary, filters, and UI primitives", async () => {
    render(<DesignSystemView />);

    expect(screen.getByText("Design System & Tokens")).toBeInTheDocument();
    expect(screen.getByText(/Palette sobre orientée opérationnel/)).toBeInTheDocument();
    expect(screen.getAllByText("--color-brand").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("--font-sans")).toBeInTheDocument();
    expect(screen.getByText("Button")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /Typo/i }));
    await waitFor(() => {
      expect(screen.getByText("--font-sans")).toBeInTheDocument();
      expect(screen.queryByText("--color-brand")).not.toBeInTheDocument();
    });
  });

  it("shows calm empty state when no design contract is loaded", () => {
    useStudioStore.setState({ design: null });
    render(<DesignSystemView />);
    expect(screen.getByText("Aucun Contrat Design System détecté")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Scanner le code/i })).toBeInTheDocument();
  });

  it("copies Page Implementation Contract via store action", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.assign(navigator, { clipboard: { writeText } });
    vi.stubGlobal(
      "fetch",
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({
          surface_id: "surf_01j90000000000000000000001",
          surface_title: "Invoices",
          route_pattern: "/invoices",
          markdown: "# Contrat de Page — Invoices\n",
          estimated_tokens: 12,
        }),
      }),
    );

    await useStudioStore.getState().copyPageContract("surf_01j90000000000000000000001");
    expect(writeText).toHaveBeenCalledWith("# Contrat de Page — Invoices\n");
    expect(useStudioStore.getState().toast).toContain("12 tokens");
    vi.unstubAllGlobals();
  });
});
