import { useEffect, useRef } from "react";
import {
  Activity,
  BookOpen,
  Compass,
  GitBranch,
  Grid3x3,
  LayoutGrid,
  Map,
  Palette,
  PanelLeftClose,
  PanelLeftOpen,
  Plug,
  Route,
  Scale,
  ShieldCheck,
} from "lucide-react";
import { useStudioStore, type ActiveTab } from "../store/useStudioStore";

interface NavItem {
  id: ActiveTab;
  label: string;
  icon: typeof Compass;
  badge?: number;
  warning?: boolean;
}

interface NavGroup {
  title: string;
  items: NavItem[];
}

export const ACTIVE_TAB_LABELS: Record<ActiveTab, string> = {
  cockpit: "Cockpit",
  audit: "Audit & Santé",
  integrations: "Intégrations",
  canvas: "Canvas",
  wireframe: "Atelier Page",
  decisions: "Décisions",
  scenarios: "Parcours",
  matrix: "Matrice des états",
  rules: "Règles & RLS",
  design: "Design System",
  specs: "Specs & Linear",
};

export function SidebarNav() {
  const activeTab = useStudioStore((s) => s.activeTab);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const sidebarCollapsed = useStudioStore((s) => s.sidebarCollapsed);
  const toggleSidebar = useStudioStore((s) => s.toggleSidebar);
  const navRef = useRef<HTMLElement>(null);

  useEffect(() => {
    const activeEl = document.activeElement;
    if (
      activeEl instanceof HTMLButtonElement &&
      navRef.current?.contains(activeEl) &&
      activeEl.dataset.navTab !== activeTab
    ) {
      activeEl.blur();
    }
  }, [activeTab]);

  const surfaces = useStudioStore((s) => s.surfaces);
  const decisions = useStudioStore((s) => s.decisions);
  const scenarios = useStudioStore((s) => s.scenarios);
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const design = useStudioStore((s) => s.design);
  const auditReport = useStudioStore((s) => s.auditReport);
  const diagnostics = useStudioStore((s) => s.diagnostics);
  const proposals = useStudioStore((s) => s.proposals);

  const pendingProposals = proposals.filter((p) => p.state === "pending").length;
  const missingCount = surfaces.reduce((acc, s) => {
    const st = s.states;
    return (
      acc +
      (st.normal === "missing" ? 1 : 0) +
      (st.empty === "missing" ? 1 : 0) +
      (st.loading === "missing" ? 1 : 0) +
      (st.error === "missing" ? 1 : 0) +
      (st.unauthorized === "missing" ? 1 : 0)
    );
  }, 0);
  const scenarioWarningCount =
    diagnostics?.items.filter((i) => i.code.startsWith("scenario_") && i.severity === "warning")
      .length ?? 0;
  const securityWarningCount =
    diagnostics?.items.filter(
      (i) =>
        i.code === "rls_ui_asymmetry" ||
        i.code === "object_missing_rls" ||
        i.code === "rule_unbound",
    ).length ?? 0;
  const staleTicketCount =
    diagnostics?.items.filter((i) => i.code === "stale_tracker_ticket").length ?? 0;

  const groups: NavGroup[] = [
    {
      title: "Pilotage",
      items: [
        {
          id: "cockpit",
          label: "Cockpit",
          icon: Compass,
          badge: pendingProposals > 0 ? pendingProposals : undefined,
          warning: pendingProposals > 0,
        },
        {
          id: "audit",
          label: "Audit & Santé",
          icon: Activity,
          badge: auditReport ? auditReport.global_score : undefined,
          warning: auditReport ? auditReport.global_score < 60 : false,
        },
        {
          id: "integrations",
          label: "Intégrations",
          icon: Plug,
        },
      ],
    },
    {
      title: "Espace visuel",
      items: [
        {
          id: "canvas",
          label: "Canvas",
          icon: Map,
          badge: surfaces.length > 0 ? surfaces.length : undefined,
        },
        {
          id: "wireframe",
          label: "Atelier Page",
          icon: LayoutGrid,
        },
      ],
    },
    {
      title: "Référentiel",
      items: [
        {
          id: "decisions",
          label: "Décisions",
          icon: Scale,
          badge: decisions.length > 0 ? decisions.length : undefined,
        },
        {
          id: "scenarios",
          label: "Parcours",
          icon: Route,
          badge: scenarios.length > 0 ? scenarios.length : undefined,
          warning: scenarioWarningCount > 0,
        },
        {
          id: "matrix",
          label: "Matrice",
          icon: Grid3x3,
          badge: missingCount > 0 ? missingCount : undefined,
          warning: missingCount > 0,
        },
        {
          id: "rules",
          label: "Règles & RLS",
          icon: ShieldCheck,
          badge: rules.length + objects.length > 0 ? rules.length + objects.length : undefined,
          warning: securityWarningCount > 0,
        },
        {
          id: "design",
          label: "Design",
          icon: Palette,
          badge: (design?.tokens.length ?? 0) > 0 ? design?.tokens.length : undefined,
        },
        {
          id: "specs",
          label: "Specs & Linear",
          icon: BookOpen,
          badge: staleTicketCount > 0 ? staleTicketCount : undefined,
          warning: staleTicketCount > 0,
        },
      ],
    },
  ];

  return (
    <aside
      aria-label="Navigation principale"
      className={`flex h-full shrink-0 flex-col border-r transition-[width] duration-150 ${
        sidebarCollapsed ? "w-14" : "w-52"
      }`}
      style={{
        backgroundColor: "var(--surface-s0)",
        borderColor: "var(--outline-med)",
      }}
    >
      <nav
        ref={navRef}
        aria-label="Vues principales"
        className="flex-1 space-y-4 overflow-y-auto px-2 py-3"
      >
        {groups.map((group) => (
          <div key={group.title} className="space-y-1">
            {!sidebarCollapsed && (
              <p
                className="px-2.5 pb-0.5 text-[10px] font-semibold uppercase tracking-[0.07em]"
                style={{ color: "var(--text-low)" }}
              >
                {group.title}
              </p>
            )}
            <ul className="space-y-0.5">
              {group.items.map((item) => {
                const Icon = item.icon;
                const active = activeTab === item.id;
                return (
                  <li key={item.id}>
                    <button
                      type="button"
                      data-nav-tab={item.id}
                      onClick={(e) => {
                        setActiveTab(item.id);
                        e.currentTarget.blur();
                      }}
                      aria-current={active ? "page" : undefined}
                      aria-pressed={active}
                      aria-label={sidebarCollapsed ? item.label : undefined}
                      title={sidebarCollapsed ? item.label : undefined}
                      className={`relative flex w-full cursor-pointer items-center rounded-[10px] border text-xs transition-colors ${
                        active ? "font-semibold" : "font-medium"
                      } ${
                        sidebarCollapsed
                          ? "justify-center px-0 py-2"
                          : "justify-between gap-2 px-2.5 py-2"
                      }`}
                      style={{
                        backgroundColor: active ? "var(--brand-tint)" : "transparent",
                        borderColor: active ? "var(--brand-border)" : "transparent",
                        color: active ? "var(--brand-text)" : "var(--text-med)",
                      }}
                    >
                      {active && !sidebarCollapsed && (
                        <span
                          aria-hidden="true"
                          className="absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-full"
                          style={{ backgroundColor: "var(--p-brand-500)" }}
                        />
                      )}
                      <span className="flex min-w-0 items-center gap-2.5">
                        <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
                        {!sidebarCollapsed && <span className="truncate">{item.label}</span>}
                      </span>
                      {!sidebarCollapsed && typeof item.badge === "number" && (
                        <span
                          className="tabular-nums font-mono-code shrink-0 rounded-[5px] px-1.5 py-0.5 text-[10px] leading-none"
                          style={{
                            backgroundColor: item.warning
                              ? "var(--warning-tint)"
                              : active
                                ? "var(--surface-s0)"
                                : "var(--surface-s2)",
                            color: item.warning ? "var(--warning-text)" : "var(--text-med)",
                          }}
                        >
                          {item.badge}
                        </span>
                      )}
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>
        ))}
      </nav>

      <div
        className="flex items-center justify-between border-t px-2 py-2"
        style={{ borderColor: "var(--outline-low)" }}
      >
        {!sidebarCollapsed && (
          <span
            className="flex items-center gap-1.5 px-1.5 text-[10px]"
            style={{ color: "var(--text-low)" }}
          >
            <GitBranch className="h-3 w-3" aria-hidden="true" />
            <span>Local · Git</span>
          </span>
        )}
        <button
          type="button"
          onClick={toggleSidebar}
          aria-label={sidebarCollapsed ? "Déplier le menu" : "Replier le menu"}
          title={sidebarCollapsed ? "Déplier le menu" : "Replier le menu"}
          className="inline-flex h-8 w-8 cursor-pointer items-center justify-center rounded-[8px] transition-colors hover:bg-[var(--surface-s2)] max-sm:h-11 max-sm:w-11"
          style={{ color: "var(--text-med)" }}
        >
          {sidebarCollapsed ? (
            <PanelLeftOpen className="h-4 w-4" aria-hidden="true" />
          ) : (
            <PanelLeftClose className="h-4 w-4" aria-hidden="true" />
          )}
        </button>
      </div>
    </aside>
  );
}
