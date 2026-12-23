import { useEffect } from "react";
import { api } from "./api/client";
import { CanvasView } from "./components/CanvasView";
import { CommandPalette } from "./components/CommandPalette";
import { DecisionsView } from "./components/DecisionsView";
import { InspectorDrawer } from "./components/InspectorDrawer";
import { ProposalsDrawer } from "./components/ProposalsDrawer";
import { TopBar } from "./components/TopBar";
import { WelcomeView } from "./components/WelcomeView";
import { useStudioStore } from "./store/useStudioStore";

export function App() {
  const loadAll = useStudioStore((s) => s.loadAll);
  const handleSseEvent = useStudioStore((s) => s.handleSseEvent);
  const activeTab = useStudioStore((s) => s.activeTab);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const loading = useStudioStore((s) => s.loading);
  const error = useStudioStore((s) => s.error);
  const toast = useStudioStore((s) => s.toast);
  const setToast = useStudioStore((s) => s.setToast);
  const commandPaletteOpen = useStudioStore((s) => s.commandPaletteOpen);
  const setCommandPaletteOpen = useStudioStore((s) => s.setCommandPaletteOpen);

  useEffect(() => {
    void loadAll();
    const unsubscribe = api.subscribeEvents(handleSseEvent);
    return unsubscribe;
  }, [loadAll, handleSseEvent]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen(!commandPaletteOpen);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [commandPaletteOpen, setCommandPaletteOpen]);

  useEffect(() => {
    if (!toast) {
      return;
    }
    const id = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(id);
  }, [toast, setToast]);

  const isEmpty = !loading && surfaces.length === 0 && decisions.length === 0;

  return (
    <div className="flex h-full flex-col">
      <TopBar />

      {error && (
        <div
          role="alert"
          className="border-b px-4 py-2 text-xs"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--accent-amber)",
            color: "var(--accent-amber)",
          }}
        >
          {error}
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        <main className="min-w-0 flex-1 overflow-auto">
          {isEmpty ? (
            <WelcomeView />
          ) : activeTab === "canvas" ? (
            <CanvasView />
          ) : (
            <DecisionsView />
          )}
        </main>

        <InspectorDrawer />
        <ProposalsDrawer />
      </div>

      <CommandPalette />

      <div
        aria-live="polite"
        aria-atomic="true"
        className="pointer-events-none fixed bottom-4 right-4 z-50"
      >
        {toast && (
          <div
            className="rounded-lg border px-3.5 py-2 text-xs font-medium"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-primary)",
            }}
          >
            {toast}
          </div>
        )}
      </div>
    </div>
  );
}
