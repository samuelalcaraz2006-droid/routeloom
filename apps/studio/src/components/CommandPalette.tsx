import { useEffect, useMemo, useRef, useState } from "react";
import { Search } from "lucide-react";
import { useStudioStore } from "../store/useStudioStore";
import { Chip, Kbd } from "./ui";

interface PaletteItem {
  id: string;
  label: string;
  meta: string;
  action: () => void;
}

export function CommandPalette() {
  const open = useStudioStore((s) => s.commandPaletteOpen);
  const setOpen = useStudioStore((s) => s.setCommandPaletteOpen);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const personas = useStudioStore((s) => s.personas);
  const scenarios = useStudioStore((s) => s.scenarios);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const setActivePersonaId = useStudioStore((s) => s.setActivePersonaId);
  const startWalkthrough = useStudioStore((s) => s.startWalkthrough);
  const openRule = useStudioStore((s) => s.openRule);
  const selectEntity = useStudioStore((s) => s.selectEntity);
  const copyContextPack = useStudioStore((s) => s.copyContextPack);
  const runScan = useStudioStore((s) => s.runScan);

  const dialogRef = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Progressive enhancement fallback for light dismiss where `closedby` is unsupported.
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog || "closedBy" in HTMLDialogElement.prototype) {
      return;
    }
    const outside = (e: PointerEvent) => {
      const r = dialog.getBoundingClientRect();
      return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom;
    };
    let pressedOutside = false;
    const onDown = (e: PointerEvent) => {
      pressedOutside = outside(e);
    };
    const onUp = (e: PointerEvent) => {
      if (pressedOutside && outside(e)) {
        dialog.close();
      }
    };
    dialog.addEventListener("pointerdown", onDown);
    dialog.addEventListener("pointerup", onUp);
    return () => {
      dialog.removeEventListener("pointerdown", onDown);
      dialog.removeEventListener("pointerup", onUp);
    };
  }, []);

  const items: PaletteItem[] = useMemo(() => {
    const actions: PaletteItem[] = [
      {
        id: "action:scan",
        label: "Scanner le projet Next.js (lecture seule)",
        meta: "Action",
        action: () => void runScan(),
      },
      {
        id: "action:pack-macro",
        label: "Copier Pack macro (N1)",
        meta: "Action",
        action: () => void copyContextPack(null),
      },
      {
        id: "action:tab-audit",
        label: "Aller à Audit & Santé",
        meta: "Vue",
        action: () => setActiveTab("audit"),
      },
      {
        id: "action:tab-integrations",
        label: "Aller à Intégrations & Outils",
        meta: "Vue",
        action: () => setActiveTab("integrations"),
      },
      {
        id: "action:tab-canvas",
        label: "Aller au Canvas",
        meta: "Vue",
        action: () => setActiveTab("canvas"),
      },
      {
        id: "action:tab-decisions",
        label: "Aller aux Décisions",
        meta: "Vue",
        action: () => setActiveTab("decisions"),
      },
      {
        id: "action:tab-matrix",
        label: "Aller à la Matrice des trous",
        meta: "Vue",
        action: () => setActiveTab("matrix"),
      },
      {
        id: "action:tab-wireframe",
        label: "Ouvrir l'atelier Wireframe",
        meta: "Vue",
        action: () => setActiveTab("wireframe"),
      },
      {
        id: "action:tab-scenarios",
        label: "Aller aux Parcours (Personas & Scénarios)",
        meta: "Vue",
        action: () => setActiveTab("scenarios"),
      },
      {
        id: "action:tab-rules",
        label: "Aller aux Règles & RLS",
        meta: "Vue",
        action: () => setActiveTab("rules"),
      },
      {
        id: "action:tab-specs",
        label: "Aller aux Specs & Export",
        meta: "Vue",
        action: () => setActiveTab("specs"),
      },
    ];

    const ruleItems: PaletteItem[] = rules.map((r) => ({
      id: `rm:${r.id}`,
      label: `${r.code} — ${r.title}`,
      meta: `Règle · ${r.severity.toUpperCase()}`,
      action: () => openRule(r.id),
    }));

    const objectItems: PaletteItem[] = objects.map((o) => ({
      id: `obj:${o.id}`,
      label: o.name,
      meta: `Objet · ${o.fields.length} champ(s)`,
      action: () => openRule(o.id),
    }));

    const personaItems: PaletteItem[] = personas.map((p) => ({
      id: `pers:${p.id}`,
      label: `Lentille Persona : ${p.name}`,
      meta: `${p.role}${p.plan ? ` · ${p.plan}` : ""}`,
      action: () => {
        setActiveTab("canvas");
        setActivePersonaId(p.id);
      },
    }));

    const scenarioItems: PaletteItem[] = scenarios.map((sc) => ({
      id: `scen:${sc.id}`,
      label: `Walkthrough : ${sc.code} — ${sc.title}`,
      meta: `${sc.steps.length} étape(s)`,
      action: () => startWalkthrough(sc.id),
    }));

    const surfaceItems: PaletteItem[] = surfaces.map((s) => ({
      id: `surf:${s.id}`,
      label: s.title,
      meta: s.code_binding?.route_pattern ?? "Surface",
      action: () => {
        setActiveTab("canvas");
        selectEntity(s.id, true);
      },
    }));

    const decisionItems: PaletteItem[] = decisions.map((d) => ({
      id: `dec:${d.id}`,
      label: `${d.code} — ${d.title}`,
      meta: "Décision",
      action: () => {
        setActiveTab("decisions");
        selectEntity(d.id, true);
      },
    }));

    const q = query.trim().toLowerCase();
    const all = [
      ...actions,
      ...scenarioItems,
      ...personaItems,
      ...ruleItems,
      ...objectItems,
      ...surfaceItems,
      ...decisionItems,
    ];
    if (!q) {
      return all;
    }
    return all.filter(
      (i) => i.label.toLowerCase().includes(q) || i.meta.toLowerCase().includes(q),
    );
  }, [
    surfaces,
    decisions,
    personas,
    scenarios,
    rules,
    objects,
    query,
    runScan,
    copyContextPack,
    setActiveTab,
    setActivePersonaId,
    startWalkthrough,
    openRule,
    selectEntity,
  ]);

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="command-palette-title"
      {...({ closedby: "any" } as Record<string, string>)}
      onClose={() => {
        setQuery("");
        setOpen(false);
      }}
    >
      <div className="flex flex-col">
        <h1 id="command-palette-title" className="visually-hidden">
          Palette de commandes
        </h1>
        <label htmlFor="command-search" className="visually-hidden">
          Rechercher une commande, Surface ou Décision
        </label>
        <div
          className="flex items-center gap-2.5 border-b px-4 py-3"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <Search
            className="h-4 w-4 shrink-0"
            style={{ color: "var(--text-low)" }}
            aria-hidden="true"
          />
          <input
            id="command-search"
            type="search"
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Rechercher une Surface, Décision ou action..."
            className="w-full bg-transparent text-sm outline-none"
            style={{ color: "var(--text-high)" }}
          />
          <Kbd>ESC</Kbd>
        </div>

        <ul className="max-h-80 space-y-0.5 overflow-y-auto p-2">
          {items.length === 0 ? (
            <li className="px-3 py-6 text-center text-xs" style={{ color: "var(--text-med)" }}>
              Aucun résultat.
            </li>
          ) : (
            items.map((item) => (
              <li key={item.id}>
                <button
                  type="button"
                  onClick={() => {
                    item.action();
                    dialogRef.current?.close();
                  }}
                  className="flex w-full items-center justify-between gap-3 rounded-[9px] px-3 py-2 text-left text-xs transition-colors hover:bg-[var(--surface-s2)]"
                >
                  <span className="truncate font-medium" style={{ color: "var(--text-high)" }}>
                    {item.label}
                  </span>
                  <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
                    {item.meta}
                  </Chip>
                </button>
              </li>
            ))
          )}
        </ul>
      </div>
    </dialog>
  );
}
