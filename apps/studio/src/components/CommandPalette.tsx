import { useEffect, useMemo, useRef, useState } from "react";
import { useStudioStore } from "../store/useStudioStore";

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
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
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
    ];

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
    const all = [...actions, ...surfaceItems, ...decisionItems];
    if (!q) {
      return all;
    }
    return all.filter(
      (i) => i.label.toLowerCase().includes(q) || i.meta.toLowerCase().includes(q),
    );
  }, [surfaces, decisions, query, runScan, copyContextPack, setActiveTab, selectEntity]);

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
      <div className="p-4">
        <h1 id="command-palette-title" className="visually-hidden">
          Palette de commandes
        </h1>
        <label htmlFor="command-search" className="visually-hidden">
          Rechercher une commande, Surface ou Décision
        </label>
        <input
          id="command-search"
          type="search"
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Rechercher une Surface, Décision ou action..."
          className="w-full rounded-lg border px-3 py-2 text-sm"
          style={{
            backgroundColor: "var(--bg-canvas)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-primary)",
          }}
        />
        <ul className="mt-3 max-h-72 space-y-1 overflow-y-auto">
          {items.length === 0 ? (
            <li className="px-3 py-2 text-xs" style={{ color: "var(--text-secondary)" }}>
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
                  className="flex w-full items-center justify-between rounded-md px-3 py-2 text-left text-xs hover:opacity-90"
                  style={{ backgroundColor: "transparent" }}
                >
                  <span className="truncate font-medium">{item.label}</span>
                  <span
                    className="font-mono-code shrink-0 text-[10px]"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    {item.meta}
                  </span>
                </button>
              </li>
            ))
          )}
        </ul>
      </div>
    </dialog>
  );
}
