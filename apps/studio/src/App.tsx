import { useEffect } from "react";
import { AlertTriangle } from "lucide-react";
import { api } from "./api/client";
import { AuditView } from "./components/AuditView";
import { CanvasView } from "./components/CanvasView";
import { CockpitView } from "./components/CockpitView";
import { CommandPalette } from "./components/CommandPalette";
import { DecisionsView } from "./components/DecisionsView";
import { DesignSystemView } from "./components/DesignSystemView";
import { InspectorDrawer } from "./components/InspectorDrawer";
import { IntegrationsView } from "./components/IntegrationsView";
import { MatrixView } from "./components/MatrixView";
import { ProposalsDrawer } from "./components/ProposalsDrawer";
import { RulesRlsView } from "./components/RulesRlsView";
import { ScanDiffModal } from "./components/ScanDiffModal";
import { ScenariosView } from "./components/ScenariosView";
import { SidebarNav } from "./components/SidebarNav";
import { SpecsExportView } from "./components/SpecsExportView";
import { TopBar } from "./components/TopBar";
import { InfoNote } from "./components/ui";
import { WelcomeView } from "./components/WelcomeView";
import { WireframeStudioView } from "./components/WireframeStudioView";
import { useTheme } from "./hooks/useTheme";
import { useStudioStore } from "./store/useStudioStore";

export function App() {
  useTheme();

  const loadAll = useStudioStore((s) => s.loadAll);
  const handleSseEvent = useStudioStore((s) => s.handleSseEvent);
  const activeTab = useStudioStore((s) => s.activeTab);
  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const personas = useStudioStore((s) => s.personas);
  const scenarios = useStudioStore((s) => s.scenarios);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const walkthroughScenarioId = useStudioStore((s) => s.walkthroughScenarioId);
  const startWalkthrough = useStudioStore((s) => s.startWalkthrough);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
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
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) {
        return;
      }
      const target = e.target;
      const inEditable =
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        target instanceof HTMLSelectElement ||
        (target instanceof HTMLElement && target.isContentEditable) ||
        (target instanceof Element && Boolean(target.closest("dialog[open]")));
      if (!inEditable && e.key.toLowerCase() === "w" && !walkthroughScenarioId) {
        const firstWithSteps = scenarios.find((sc) => sc.steps.length > 0);
        if (firstWithSteps) {
          e.preventDefault();
          startWalkthrough(firstWithSteps.id);
        } else {
          setActiveTab("scenarios");
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    commandPaletteOpen,
    setCommandPaletteOpen,
    walkthroughScenarioId,
    scenarios,
    startWalkthrough,
    setActiveTab,
  ]);

  useEffect(() => {
    if (!toast) {
      return;
    }
    const id = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(id);
  }, [toast, setToast]);

  const isEmpty =
    !loading &&
    surfaces.length === 0 &&
    decisions.length === 0 &&
    personas.length === 0 &&
    scenarios.length === 0 &&
    rules.length === 0 &&
    objects.length === 0;

  return (
    <div className="flex h-full flex-col" style={{ backgroundColor: "var(--surface-s1)" }}>
      <TopBar />

      {error && (
        <div className="border-b px-4 py-2" style={{ borderColor: "var(--outline-med)" }}>
          <InfoNote
            tone="danger"
            role="alert"
            icon={<AlertTriangle className="h-3.5 w-3.5" />}
            title={error}
            className="rounded-[10px] py-2"
          />
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        {!isEmpty && <SidebarNav />}
        <main className="min-w-0 flex-1 overflow-auto">
          {isEmpty ? (
            <WelcomeView />
          ) : activeTab === "cockpit" ? (
            <CockpitView />
          ) : activeTab === "audit" ? (
            <AuditView />
          ) : activeTab === "integrations" ? (
            <IntegrationsView />
          ) : activeTab === "canvas" ? (
            <CanvasView />
          ) : activeTab === "matrix" ? (
            <MatrixView />
          ) : activeTab === "wireframe" ? (
            <WireframeStudioView />
          ) : activeTab === "scenarios" ? (
            <ScenariosView />
          ) : activeTab === "rules" ? (
            <RulesRlsView />
          ) : activeTab === "specs" ? (
            <SpecsExportView />
          ) : activeTab === "design" ? (
            <DesignSystemView />
          ) : (
            <DecisionsView />
          )}
        </main>

        <InspectorDrawer />
        <ProposalsDrawer />
      </div>

      <CommandPalette />
      <ScanDiffModal />

      <div
        aria-live="polite"
        aria-atomic="true"
        className="pointer-events-none fixed bottom-4 right-4 z-50"
      >
        {toast && (
          <div
            className="flex items-center gap-2 rounded-[12px] border px-3.5 py-2.5 text-xs font-medium"
            style={{
              backgroundColor: "var(--surface-s0)",
              borderColor: "var(--outline-med)",
              color: "var(--text-high)",
              boxShadow: "var(--shadow-dialog)",
            }}
          >
            <span
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: "var(--p-brand-500)" }}
              aria-hidden="true"
            />
            <span>{toast}</span>
          </div>
        )}
      </div>
    </div>
  );
}
