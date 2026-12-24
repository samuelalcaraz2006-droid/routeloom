import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  Database,
  GitBranch,
  Inbox,
  Plus,
  Save,
  Scale,
  Search,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import type {
  BusinessRule,
  DiagnosticItem,
  DomainObject,
  LifecycleTransition,
  ObjectField,
  ObjectLifecycle,
  Persona,
  RlsPermissions,
  RuleSeverity,
  Surface,
} from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, PedagogyTip, type Tone } from "./ui";

const SECURITY_CODES = new Set([
  "rls_ui_asymmetry",
  "object_missing_rls",
  "rule_unbound",
  "stale_tracker_ticket",
]);

const SEVERITY_OPTIONS: Array<{ value: RuleSeverity; label: string; tone: Tone }> = [
  { value: "must", label: "Obligatoire (MUST)", tone: "danger" },
  { value: "should", label: "Recommandée (SHOULD)", tone: "warning" },
  { value: "info", label: "Information (INFO)", tone: "info" },
];

const SIDEBAR_OBJECTS_LIMIT = 30;
const RULE_SURFACES_LIMIT = 20;

const EMPTY_PERMS: RlsPermissions = {
  read: false,
  create: false,
  update: false,
  delete: false,
};

type Selection =
  | { kind: "rule"; id: string }
  | { kind: "object"; id: string }
  | null;

export function RulesRlsView() {
  const rules = useStudioStore((s) => s.rules);
  const objects = useStudioStore((s) => s.objects);
  const personas = useStudioStore((s) => s.personas);
  const surfaces = useStudioStore((s) => s.surfaces);
  const diagnostics = useStudioStore((s) => s.diagnostics);
  const proposals = useStudioStore((s) => s.proposals);
  const setProposalsOpen = useStudioStore((s) => s.setProposalsOpen);
  const focusedRuleId = useStudioStore((s) => s.focusedRuleId);
  const clearFocusedRule = useStudioStore((s) => s.clearFocusedRule);
  const createRule = useStudioStore((s) => s.createRule);
  const updateRule = useStudioStore((s) => s.updateRule);
  const deleteRule = useStudioStore((s) => s.deleteRule);
  const createObject = useStudioStore((s) => s.createObject);
  const updateObject = useStudioStore((s) => s.updateObject);
  const deleteObject = useStudioStore((s) => s.deleteObject);

  const [selection, setSelection] = useState<Selection>(() => {
    if (focusedRuleId && rules.some((r) => r.id === focusedRuleId)) {
      return { kind: "rule", id: focusedRuleId };
    }
    if (rules[0]) {
      return { kind: "rule", id: rules[0].id };
    }
    if (objects[0]) {
      return { kind: "object", id: objects[0].id };
    }
    return null;
  });

  useEffect(() => {
    if (!focusedRuleId) {
      return;
    }
    if (rules.some((r) => r.id === focusedRuleId)) {
      setSelection({ kind: "rule", id: focusedRuleId });
    } else if (objects.some((o) => o.id === focusedRuleId)) {
      setSelection({ kind: "object", id: focusedRuleId });
    }
    clearFocusedRule();
  }, [focusedRuleId, rules, objects, clearFocusedRule]);

  const resolvedSelection: Selection = useMemo(() => {
    if (selection?.kind === "rule" && rules.some((r) => r.id === selection.id)) {
      return selection;
    }
    if (selection?.kind === "object" && objects.some((o) => o.id === selection.id)) {
      return selection;
    }
    if (rules[0]) {
      return { kind: "rule", id: rules[0].id };
    }
    if (objects[0]) {
      return { kind: "object", id: objects[0].id };
    }
    return null;
  }, [selection, rules, objects]);

  const ruleDialogRef = useRef<HTMLDialogElement>(null);
  const objectDialogRef = useRef<HTMLDialogElement>(null);

  const [newRuleCode, setNewRuleCode] = useState("");
  const [newRuleTitle, setNewRuleTitle] = useState("");
  const [newRuleStatement, setNewRuleStatement] = useState("");
  const [newRuleSeverity, setNewRuleSeverity] = useState<RuleSeverity>("must");

  const [newObjName, setNewObjName] = useState("");
  const [newObjDescription, setNewObjDescription] = useState("");
  const [searchObjects, setSearchObjects] = useState("");
  const [onlyRlsDisabled, setOnlyRlsDisabled] = useState(false);
  const [showAllObjects, setShowAllObjects] = useState(false);

  const filteredObjects = useMemo(() => {
    const q = searchObjects.trim().toLowerCase();
    return objects.filter((obj) => {
      if (onlyRlsDisabled && obj.rls_enabled !== false) {
        return false;
      }
      if (!q) {
        return true;
      }
      return (
        obj.name.toLowerCase().includes(q) ||
        (obj.table_name ?? "").toLowerCase().includes(q) ||
        obj.description.toLowerCase().includes(q)
      );
    });
  }, [objects, searchObjects, onlyRlsDisabled]);

  const visibleObjects = useMemo(
    () => (showAllObjects ? filteredObjects : filteredObjects.slice(0, SIDEBAR_OBJECTS_LIMIT)),
    [filteredObjects, showAllObjects],
  );

  const rlsDisabledCount = useMemo(
    () => objects.filter((o) => o.rls_enabled === false).length,
    [objects],
  );

  const securityDiagnostics = useMemo(
    () => (diagnostics?.items ?? []).filter((item) => SECURITY_CODES.has(item.code)),
    [diagnostics],
  );

  const pendingPersonaDraftCount = useMemo(
    () => proposals.filter((p) => p.state === "pending" && p.kind === "persona_draft").length,
    [proposals],
  );

  const warningsByEntityId = useMemo(() => {
    const map: Record<string, number> = {};
    for (const item of securityDiagnostics) {
      if (item.entity_id) {
        map[item.entity_id] = (map[item.entity_id] ?? 0) + 1;
      }
    }
    return map;
  }, [securityDiagnostics]);

  async function handleCreateRule(e: React.FormEvent) {
    e.preventDefault();
    if (!newRuleTitle.trim()) {
      return;
    }
    const now = new Date().toISOString();
    const autoCode = `RM-${String(rules.length + 1).padStart(3, "0")}`;
    const created = await createRule({
      id: generateUlidId("rm"),
      code: newRuleCode.trim() || autoCode,
      title: newRuleTitle.trim(),
      statement: newRuleStatement.trim(),
      severity: newRuleSeverity,
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
      surface_ids: [],
      validated_refs: {},
    });
    setSelection({ kind: "rule", id: created.id });
    setNewRuleCode("");
    setNewRuleTitle("");
    setNewRuleStatement("");
    setNewRuleSeverity("must");
    ruleDialogRef.current?.close();
  }

  async function handleCreateObject(e: React.FormEvent) {
    e.preventDefault();
    if (!newObjName.trim()) {
      return;
    }
    const now = new Date().toISOString();
    const created = await createObject({
      id: generateUlidId("obj"),
      name: newObjName.trim(),
      description: newObjDescription.trim(),
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
      endpoints: [],
      endpoint_audits: [],
      fields: [],
      raw_policies: [],
      rls_matrix: {},
      validated_refs: {},
    });
    setSelection({ kind: "object", id: created.id });
    setNewObjName("");
    setNewObjDescription("");
    objectDialogRef.current?.close();
  }

  const activeRule =
    resolvedSelection?.kind === "rule"
      ? rules.find((r) => r.id === resolvedSelection.id) ?? null
      : null;

  const activeObject =
    resolvedSelection?.kind === "object"
      ? objects.find((o) => o.id === resolvedSelection.id) ?? null
      : null;

  return (
    <div className="grid h-full grid-cols-1 md:grid-cols-[20rem_1fr]">
      <aside
        className="flex flex-col border-r"
        style={{
          backgroundColor: "var(--surface-s0)",
          borderColor: "var(--outline-med)",
        }}
      >
        <div
          className="flex h-13 shrink-0 items-center justify-between border-b px-4"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <div className="flex items-center gap-2">
            <Scale className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">Règles métier</h2>
          </div>
          <Button
            variant="primary"
            size="xs"
            onClick={() => {
              setNewRuleCode(`RM-${String(rules.length + 1).padStart(3, "0")}`);
              ruleDialogRef.current?.showModal();
            }}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Règle</span>
          </Button>
        </div>

        <ul className="space-y-1 border-b p-2.5" style={{ borderColor: "var(--outline-low)" }}>
          {rules.length === 0 ? (
            <li className="px-2 py-3 text-xs" style={{ color: "var(--text-med)" }}>
              Aucune règle métier (<code className="font-mono-code">RM-XXX</code>). Formalisez
              vos invariants et liez-les aux Objets &amp; Surfaces.
            </li>
          ) : (
            rules.map((rule) => {
              const isSelected =
                resolvedSelection?.kind === "rule" && resolvedSelection.id === rule.id;
              const warnCount = warningsByEntityId[rule.id] ?? 0;
              return (
                <li key={rule.id}>
                  <button
                    type="button"
                    onClick={() => setSelection({ kind: "rule", id: rule.id })}
                    className="flex w-full items-center justify-between gap-2 rounded-[10px] border px-3 py-2 text-left transition-colors"
                    style={{
                      backgroundColor: isSelected ? "var(--brand-tint)" : "transparent",
                      borderColor: isSelected ? "var(--brand-border)" : "transparent",
                    }}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span
                          className="font-mono-code text-[10px] font-semibold"
                          style={{ color: "var(--text-med)" }}
                        >
                          {rule.code}
                        </span>
                        <span
                          className="truncate text-xs font-semibold"
                          style={{ color: "var(--text-high)" }}
                        >
                          {rule.title}
                        </span>
                      </div>
                      <div className="tabular-nums mt-0.5 text-[11px]" style={{ color: "var(--text-med)" }}>
                        {rule.severity.toUpperCase()} · {rule.surface_ids.length} surface
                        {rule.surface_ids.length > 1 ? "s" : ""}
                      </div>
                    </div>
                    {warnCount > 0 && (
                      <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                        {warnCount}
                      </Chip>
                    )}
                  </button>
                </li>
              );
            })
          )}
        </ul>

        <div
          className="flex h-13 shrink-0 items-center justify-between border-b px-4"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <div className="flex items-center gap-2">
            <Database className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">Objets métier</h2>
            <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
              {filteredObjects.length}/{objects.length}
            </span>
          </div>
          <Button
            variant="secondary"
            size="xs"
            onClick={() => objectDialogRef.current?.showModal()}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Objet</span>
          </Button>
        </div>

        {objects.length > 0 && (
          <div
            className="shrink-0 space-y-2 border-b px-3 py-2"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <label className="relative flex items-center">
              <Search
                className="pointer-events-none absolute left-2.5 h-3.5 w-3.5"
                style={{ color: "var(--text-low)" }}
                aria-hidden="true"
              />
              <input
                type="search"
                value={searchObjects}
                onChange={(e) => setSearchObjects(e.target.value)}
                placeholder="Rechercher une table…"
                aria-label="Rechercher un objet métier"
                className="w-full rounded-[8px] border py-1.5 pl-8 pr-2.5 text-xs outline-none"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-high)",
                }}
              />
            </label>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => setOnlyRlsDisabled(false)}
                aria-pressed={!onlyRlsDisabled}
                className="rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors"
                style={{
                  backgroundColor: !onlyRlsDisabled ? "var(--brand-tint)" : "transparent",
                  borderColor: !onlyRlsDisabled ? "var(--brand-border)" : "var(--outline-low)",
                  color: !onlyRlsDisabled ? "var(--brand-text)" : "var(--text-med)",
                }}
              >
                Tous ({objects.length})
              </button>
              <button
                type="button"
                onClick={() => setOnlyRlsDisabled((prev) => !prev)}
                aria-pressed={onlyRlsDisabled}
                className="rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors"
                style={{
                  backgroundColor: onlyRlsDisabled ? "var(--danger-tint)" : "transparent",
                  borderColor: onlyRlsDisabled ? "var(--danger-border)" : "var(--outline-low)",
                  color: onlyRlsDisabled ? "var(--danger-text)" : "var(--text-med)",
                }}
              >
                RLS− ({rlsDisabledCount})
              </button>
            </div>
          </div>
        )}

        <ul className="flex-1 space-y-1 overflow-y-auto p-2.5">
          {objects.length === 0 ? (
            <li className="px-2 py-3 text-xs" style={{ color: "var(--text-med)" }}>
              Aucun objet métier défini. Déclarez vos entités (ex. Quote, Invoice) et leur matrice
              RLS par Persona.
            </li>
          ) : filteredObjects.length === 0 ? (
            <li className="px-2 py-3 text-xs" style={{ color: "var(--text-med)" }}>
              Aucun objet ne correspond au filtre.
            </li>
          ) : (
            visibleObjects.map((obj) => {
              const isSelected =
                resolvedSelection?.kind === "object" && resolvedSelection.id === obj.id;
              const warnCount = warningsByEntityId[obj.id] ?? 0;
              const rlsCount = Object.keys(obj.rls_matrix).length;
              const policyCount = obj.raw_policies?.length ?? 0;
              return (
                <li key={obj.id}>
                  <button
                    type="button"
                    onClick={() => setSelection({ kind: "object", id: obj.id })}
                    className="flex w-full items-start justify-between gap-2 rounded-[10px] border px-3 py-2 text-left transition-colors"
                    style={{
                      backgroundColor: isSelected ? "var(--brand-tint)" : "transparent",
                      borderColor: isSelected ? "var(--brand-border)" : "transparent",
                    }}
                  >
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span
                          className="truncate text-xs font-semibold"
                          style={{ color: "var(--text-high)" }}
                        >
                          {obj.name}
                        </span>
                        {obj.table_name && (
                          <code
                            className="font-mono-code truncate rounded-[4px] border px-1 py-0 text-[10px]"
                            style={{
                              backgroundColor: "var(--surface-s2)",
                              borderColor: "var(--outline-low)",
                              color: "var(--text-med)",
                            }}
                          >
                            {obj.table_name}
                          </code>
                        )}
                      </div>
                      <div className="tabular-nums text-[11px]" style={{ color: "var(--text-med)" }}>
                        {obj.fields.length} champ{obj.fields.length > 1 ? "s" : ""} · {rlsCount} RLS
                        {policyCount > 0 && (
                          <>
                            {" "}
                            · {policyCount} polic{policyCount > 1 ? "ies" : "y"} SQL
                          </>
                        )}
                      </div>
                      {obj.rls_enabled !== undefined && (
                        <div>
                          <Chip
                            tone={obj.rls_enabled ? "success" : "danger"}
                            dot
                            className="px-1.5 py-0 text-[10px]"
                          >
                            {obj.rls_enabled ? "RLS Postgres activée" : "RLS désactivée"}
                          </Chip>
                        </div>
                      )}
                    </div>
                    {warnCount > 0 && (
                      <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                        {warnCount}
                      </Chip>
                    )}
                  </button>
                </li>
              );
            })
          )}
          {filteredObjects.length > SIDEBAR_OBJECTS_LIMIT && (
            <li className="pt-1">
              <Button
                variant="secondary"
                size="xs"
                className="w-full justify-center"
                onClick={() => setShowAllObjects((prev) => !prev)}
              >
                {showAllObjects
                  ? `Réduire (${SIDEBAR_OBJECTS_LIMIT})`
                  : `Afficher tout (${filteredObjects.length})`}
              </Button>
            </li>
          )}
        </ul>
      </aside>

      <section className="space-y-6 overflow-y-auto p-6">
        {pendingPersonaDraftCount > 0 && (
          <InfoNote
            tone="info"
            icon={<Inbox className="h-4 w-4" />}
            title={
              <span className="tabular-nums">
                {pendingPersonaDraftCount} rôle{pendingPersonaDraftCount > 1 ? "s" : ""} détecté
                {pendingPersonaDraftCount > 1 ? "s" : ""} en attente de validation
              </span>
            }
            action={
              <Button variant="secondary" size="xs" onClick={() => setProposalsOpen(true)}>
                <span>Ouvrir les propositions</span>
              </Button>
            }
          >
            <p className="text-xs" style={{ color: "var(--text-med)" }}>
              Validez les Personas proposés pour compléter automatiquement la matrice RLS ci-dessous.
            </p>
          </InfoNote>
        )}

        <SecurityBanner items={securityDiagnostics} />

        {activeRule ? (
          <RuleEditor
            key={activeRule.id}
            rule={activeRule}
            objects={objects}
            surfaces={surfaces}
            onSave={updateRule}
            onDelete={async () => {
              await deleteRule(activeRule.id);
              setSelection(null);
            }}
          />
        ) : activeObject ? (
          <ObjectEditor
            key={activeObject.id}
            object={activeObject}
            personas={personas}
            onSave={updateObject}
            onDelete={async () => {
              await deleteObject(activeObject.id);
              setSelection(null);
            }}
          />
        ) : (
          <div className="mx-auto max-w-lg py-12 text-center">
            <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
              Gouvernance des règles métier &amp; sécurité RLS
            </h1>
            <p className="mt-2 text-sm" style={{ color: "var(--text-med)" }}>
              Formalisez vos règles normatives (<code className="font-mono-code">RM-XXX</code>),
              vos objets métier et leur matrice CRUD par Persona pour détecter les asymétries UI /
              RLS avant la mise en production.
            </p>
            <div className="mt-6 flex items-center justify-center gap-2">
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  setNewRuleCode(`RM-${String(rules.length + 1).padStart(3, "0")}`);
                  ruleDialogRef.current?.showModal();
                }}
              >
                <Plus className="h-4 w-4" aria-hidden="true" />
                <span>Créer une Règle</span>
              </Button>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => objectDialogRef.current?.showModal()}
              >
                <Plus className="h-4 w-4" aria-hidden="true" />
                <span>Créer un Objet</span>
              </Button>
            </div>
          </div>
        )}
      </section>

      <dialog ref={ruleDialogRef} aria-labelledby="new-rule-title">
        <form onSubmit={(e) => void handleCreateRule(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-rule-title" className="font-display text-lg font-semibold">
                Nouvelle règle métier
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Exigence normative reliée aux objets métier et aux Surfaces impactées.
              </p>
            </div>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => ruleDialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="space-y-4">
            <div className="grid grid-cols-[7.5rem_1fr] gap-3">
              <div>
                <label htmlFor="new-rule-code" className="block text-xs font-medium">
                  Code
                </label>
                <input
                  id="new-rule-code"
                  required
                  value={newRuleCode}
                  onChange={(e) => setNewRuleCode(e.target.value)}
                  className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
              <div>
                <label htmlFor="new-rule-title-input" className="block text-xs font-medium">
                  Titre
                </label>
                <input
                  id="new-rule-title-input"
                  autoFocus
                  required
                  value={newRuleTitle}
                  onChange={(e) => setNewRuleTitle(e.target.value)}
                  placeholder="ex. Seul un admin peut supprimer un devis"
                  className="at-input mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
            </div>

            <div>
              <label htmlFor="new-rule-severity" className="block text-xs font-medium">
                Sévérité normative
              </label>
              <select
                id="new-rule-severity"
                value={newRuleSeverity}
                onChange={(e) => setNewRuleSeverity(e.target.value as RuleSeverity)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              >
                {SEVERITY_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="new-rule-statement" className="block text-xs font-medium">
                Énoncé
              </label>
              <textarea
                id="new-rule-statement"
                rows={3}
                value={newRuleStatement}
                onChange={(e) => setNewRuleStatement(e.target.value)}
                placeholder="Décrivez précisément la règle et ses cas limites."
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button variant="secondary" size="sm" onClick={() => ruleDialogRef.current?.close()}>
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Créer
            </Button>
          </div>
        </form>
      </dialog>

      <dialog ref={objectDialogRef} aria-labelledby="new-object-title">
        <form onSubmit={(e) => void handleCreateObject(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-object-title" className="font-display text-lg font-semibold">
                Nouvel objet métier
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Entité de données canonique avec champs typés, endpoints et matrice RLS.
              </p>
            </div>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => objectDialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="space-y-4">
            <div>
              <label htmlFor="new-obj-name" className="block text-xs font-medium">
                Nom de l&apos;objet
              </label>
              <input
                id="new-obj-name"
                autoFocus
                required
                value={newObjName}
                onChange={(e) => setNewObjName(e.target.value)}
                placeholder="ex. Devis"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="new-obj-desc" className="block text-xs font-medium">
                Description
              </label>
              <textarea
                id="new-obj-desc"
                rows={2}
                value={newObjDescription}
                onChange={(e) => setNewObjDescription(e.target.value)}
                placeholder="Rôle métier et périmètre d'isolation."
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button variant="secondary" size="sm" onClick={() => objectDialogRef.current?.close()}>
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Créer
            </Button>
          </div>
        </form>
      </dialog>
    </div>
  );
}

function SecurityBanner({ items }: { items: DiagnosticItem[] }) {
  const [expanded, setExpanded] = useState(false);

  if (items.length === 0) {
    return (
      <InfoNote
        tone="success"
        icon={<ShieldCheck className="h-4 w-4" />}
        title="Passe Sécurité Fonctionnelle : aucune anomalie détectée"
      >
        <p className="text-xs" style={{ color: "var(--text-med)" }}>
          Aucune asymétrie UI / RLS, règle orpheline ou objet sans matrice de droits détectés.
        </p>
      </InfoNote>
    );
  }

  const limit = 10;
  const visible = expanded ? items : items.slice(0, limit);

  return (
    <InfoNote
      tone="warning"
      role="status"
      icon={<AlertTriangle className="h-4 w-4" />}
      title={
        <span className="tabular-nums">
          Passe Sécurité Fonctionnelle ({items.length} alerte{items.length > 1 ? "s" : ""})
        </span>
      }
      action={
        items.length > limit ? (
          <Button variant="secondary" size="xs" onClick={() => setExpanded((prev) => !prev)}>
            {expanded ? `Réduire (${limit})` : `Afficher tout (${items.length})`}
          </Button>
        ) : undefined
      }
    >
      <ul className="space-y-1.5">
        {visible.map((item, idx) => (
          <li key={`${item.code}-${item.entity_id ?? idx}`} className="flex flex-wrap items-center gap-2 text-xs">
            <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
              {item.code}
            </Chip>
            <span style={{ color: "var(--text-high)" }}>{item.message}</span>
          </li>
        ))}
      </ul>
      {!expanded && items.length > limit && (
        <p className="mt-2 tabular-nums text-[11px]" style={{ color: "var(--text-med)" }}>
          Affichage de {limit} sur {items.length} alertes.
        </p>
      )}
    </InfoNote>
  );
}

interface RuleEditorProps {
  rule: BusinessRule;
  objects: DomainObject[];
  surfaces: Surface[];
  onSave: (rule: BusinessRule) => Promise<BusinessRule>;
  onDelete: () => Promise<void>;
}

function RuleEditor({ rule, objects, surfaces, onSave, onDelete }: RuleEditorProps) {
  const [draft, setDraft] = useState<BusinessRule>(rule);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [surfaceSearch, setSurfaceSearch] = useState("");
  const [showAllSurfaces, setShowAllSurfaces] = useState(false);

  const filteredSurfaces = useMemo(() => {
    const q = surfaceSearch.trim().toLowerCase();
    if (!q) {
      return surfaces;
    }
    return surfaces.filter(
      (surf) =>
        surf.title.toLowerCase().includes(q) ||
        (surf.code_binding?.route_pattern ?? "").toLowerCase().includes(q),
    );
  }, [surfaces, surfaceSearch]);

  const visibleSurfaces = useMemo(() => {
    if (showAllSurfaces) {
      return filteredSurfaces;
    }
    const checkedSet = new Set(draft.surface_ids);
    const checked: Surface[] = [];
    const unchecked: Surface[] = [];
    for (const surf of filteredSurfaces) {
      if (checkedSet.has(surf.id)) {
        checked.push(surf);
      } else {
        unchecked.push(surf);
      }
    }
    const remaining = Math.max(0, RULE_SURFACES_LIMIT - checked.length);
    return [...checked, ...unchecked.slice(0, remaining)];
  }, [filteredSurfaces, draft.surface_ids, showAllSurfaces]);

  useEffect(() => {
    if (!dirty) {
      setDraft(rule);
    }
  }, [rule.id, rule.rev_hash, rule.updated_at, dirty, rule]);

  function editDraft(updater: (prev: BusinessRule) => BusinessRule) {
    setDraft(updater);
    setDirty(true);
  }

  async function handleSave() {
    setSaving(true);
    try {
      await onSave(draft);
      setDirty(false);
    } finally {
      setSaving(false);
    }
  }

  function toggleSurface(surfaceId: string) {
    editDraft((prev) => {
      const exists = prev.surface_ids.includes(surfaceId);
      return {
        ...prev,
        surface_ids: exists
          ? prev.surface_ids.filter((id) => id !== surfaceId)
          : [...prev.surface_ids, surfaceId],
      };
    });
  }

  const severityMeta = SEVERITY_OPTIONS.find((s) => s.value === draft.severity);

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <Chip tone="neutral" mono>
              {draft.code}
            </Chip>
            <h1 className="font-display text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {draft.title}
            </h1>
            {severityMeta && <Chip tone={severityMeta.tone}>{draft.severity.toUpperCase()}</Chip>}
            {dirty && (
              <Chip tone="warning" dot>
                Non enregistré
              </Chip>
            )}
          </div>
          <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
            Les modifications locales sont protégées contre les rafraîchissements SSE en arrière-plan.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            disabled={saving}
            onClick={() => void handleSave()}
          >
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{saving ? "Enregistrement..." : "Enregistrer"}</span>
          </Button>
          <Button
            variant="danger"
            size="sm"
            aria-label="Supprimer cette règle"
            onClick={() => void onDelete()}
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <div
        className="grid grid-cols-1 gap-4 rounded-[14px] border p-5 sm:grid-cols-2"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div>
          <label htmlFor="edit-rule-code" className="block text-xs font-medium">
            Code
          </label>
          <input
            id="edit-rule-code"
            value={draft.code}
            onChange={(e) => editDraft((prev) => ({ ...prev, code: e.target.value }))}
            className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-rule-severity" className="block text-xs font-medium">
            Sévérité
          </label>
          <select
            id="edit-rule-severity"
            value={draft.severity}
            onChange={(e) =>
              editDraft((prev) => ({ ...prev, severity: e.target.value as RuleSeverity }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            {SEVERITY_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-rule-title" className="block text-xs font-medium">
            Titre
          </label>
          <input
            id="edit-rule-title"
            value={draft.title}
            onChange={(e) => editDraft((prev) => ({ ...prev, title: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-rule-statement" className="block text-xs font-medium">
            Énoncé normatif
          </label>
          <textarea
            id="edit-rule-statement"
            rows={4}
            value={draft.statement}
            onChange={(e) => editDraft((prev) => ({ ...prev, statement: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-rule-object" className="block text-xs font-medium">
            Objet métier lié
          </label>
          <select
            id="edit-rule-object"
            value={draft.object_id ?? ""}
            onChange={(e) =>
              editDraft((prev) => ({
                ...prev,
                object_id: e.target.value || undefined,
              }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            <option value="">Aucun objet spécifique</option>
            {objects.map((obj) => (
              <option key={obj.id} value={obj.id}>
                {obj.name}
              </option>
            ))}
          </select>
        </div>
      </div>

      <div
        className="overflow-hidden rounded-[14px] border"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div
          className="flex flex-wrap items-center justify-between gap-2 border-b px-5 py-3.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <h2 className="font-display text-sm font-semibold tabular-nums">
            Surfaces liées ({draft.surface_ids.length} / {surfaces.length})
          </h2>
          {surfaces.length > 0 && (
            <label className="relative flex items-center">
              <Search
                className="pointer-events-none absolute left-2.5 h-3.5 w-3.5"
                style={{ color: "var(--text-low)" }}
                aria-hidden="true"
              />
              <input
                type="search"
                value={surfaceSearch}
                onChange={(e) => setSurfaceSearch(e.target.value)}
                placeholder="Rechercher une surface…"
                aria-label="Rechercher une surface liée"
                className="w-56 rounded-[8px] border py-1 pl-8 pr-2.5 text-xs outline-none"
                style={{
                  backgroundColor: "var(--surface-s1)",
                  borderColor: "var(--outline-low)",
                  color: "var(--text-high)",
                }}
              />
            </label>
          )}
        </div>

        {surfaces.length === 0 ? (
          <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
            Aucune Surface disponible.
          </p>
        ) : filteredSurfaces.length === 0 ? (
          <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
            Aucune Surface ne correspond à la recherche.
          </p>
        ) : (
          <>
            <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
              {visibleSurfaces.map((surf) => {
                const checked = draft.surface_ids.includes(surf.id);
                return (
                  <li key={surf.id}>
                    <label className="flex cursor-pointer items-center justify-between gap-3 px-5 py-2.5 text-xs hover:bg-[var(--surface-s1)]">
                      <span className="flex items-center gap-2.5">
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() => toggleSurface(surf.id)}
                        />
                        <span className="font-medium" style={{ color: "var(--text-high)" }}>
                          {surf.title}
                        </span>
                      </span>
                      {surf.code_binding?.route_pattern && (
                        <code
                          className="font-mono-code text-[11px]"
                          style={{ color: "var(--text-med)" }}
                        >
                          {surf.code_binding.route_pattern}
                        </code>
                      )}
                    </label>
                  </li>
                );
              })}
            </ul>
            {(filteredSurfaces.length > visibleSurfaces.length ||
              (showAllSurfaces && filteredSurfaces.length > RULE_SURFACES_LIMIT)) && (
              <div
                className="flex items-center justify-between border-t px-5 py-2.5 text-xs"
                style={{ borderColor: "var(--outline-low)" }}
              >
                <span className="tabular-nums text-[11px]" style={{ color: "var(--text-low)" }}>
                  Affichage de {visibleSurfaces.length} sur {filteredSurfaces.length} surfaces
                </span>
                <Button
                  variant="secondary"
                  size="xs"
                  onClick={() => setShowAllSurfaces((prev) => !prev)}
                >
                  {showAllSurfaces
                    ? `Réduire (${RULE_SURFACES_LIMIT})`
                    : `Afficher tout (${filteredSurfaces.length})`}
                </Button>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}

interface ObjectEditorProps {
  object: DomainObject;
  personas: Persona[];
  onSave: (object: DomainObject) => Promise<DomainObject>;
  onDelete: () => Promise<void>;
}

function parseCsvList(input: string): string[] {
  return input
    .split(",")
    .map((item) => item.trim())
    .filter(Boolean);
}

function ObjectEditor({ object, personas, onSave, onDelete }: ObjectEditorProps) {
  const [draft, setDraft] = useState<DomainObject>(object);
  const [endpointsText, setEndpointsText] = useState(() => object.endpoints.join("\n"));
  const [statesText, setStatesText] = useState(() => object.lifecycle?.states.join(", ") ?? "");
  const [terminalStatesText, setTerminalStatesText] = useState(
    () => object.lifecycle?.terminal_states.join(", ") ?? "",
  );
  const [newTrFrom, setNewTrFrom] = useState("");
  const [newTrTo, setNewTrTo] = useState("");
  const [newTrTrigger, setNewTrTrigger] = useState("");
  const [newTrRoles, setNewTrRoles] = useState("");
  const [newTrRuleCodes, setNewTrRuleCodes] = useState("");
  const [newTrSideEffects, setNewTrSideEffects] = useState("");
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!dirty) {
      setDraft(object);
      setEndpointsText(object.endpoints.join("\n"));
      setStatesText(object.lifecycle?.states.join(", ") ?? "");
      setTerminalStatesText(object.lifecycle?.terminal_states.join(", ") ?? "");
    }
  }, [object.id, object.rev_hash, object.updated_at, dirty, object]);

  function editDraft(updater: (prev: DomainObject) => DomainObject) {
    setDraft(updater);
    setDirty(true);
  }

  function ensureLifecycle(prev: DomainObject): ObjectLifecycle {
    return (
      prev.lifecycle ?? {
        initial_state: "draft",
        states: ["draft", "active"],
        terminal_states: [],
        transitions: [],
      }
    );
  }

  function handleInitLifecycle() {
    const initial: ObjectLifecycle = {
      initial_state: "draft",
      states: ["draft", "active"],
      terminal_states: [],
      transitions: [],
    };
    setStatesText(initial.states.join(", "));
    setTerminalStatesText("");
    editDraft((prev) => ({ ...prev, lifecycle: initial }));
  }

  function handleClearLifecycle() {
    setStatesText("");
    setTerminalStatesText("");
    editDraft((prev) => ({ ...prev, lifecycle: undefined }));
  }

  function handleAddTransition() {
    if (!newTrFrom.trim() || !newTrTo.trim() || !newTrTrigger.trim()) {
      return;
    }
    const transition: LifecycleTransition = {
      from: newTrFrom.trim(),
      to: newTrTo.trim(),
      trigger: newTrTrigger.trim(),
      allowed_roles: parseCsvList(newTrRoles),
      rule_codes: parseCsvList(newTrRuleCodes),
      side_effects: parseCsvList(newTrSideEffects),
    };
    editDraft((prev) => {
      const lc = ensureLifecycle(prev);
      return {
        ...prev,
        lifecycle: {
          ...lc,
          transitions: [...lc.transitions, transition],
        },
      };
    });
    setNewTrFrom("");
    setNewTrTo("");
    setNewTrTrigger("");
    setNewTrRoles("");
    setNewTrRuleCodes("");
    setNewTrSideEffects("");
  }

  function handleRemoveTransition(index: number) {
    editDraft((prev) => {
      if (!prev.lifecycle) return prev;
      return {
        ...prev,
        lifecycle: {
          ...prev.lifecycle,
          transitions: prev.lifecycle.transitions.filter((_, idx) => idx !== index),
        },
      };
    });
  }

  function handleEndpointsChange(value: string) {
    setEndpointsText(value);
    const endpoints = value
      .split(/[\n,]+/)
      .map((s) => s.trim())
      .filter(Boolean);
    editDraft((prev) => ({ ...prev, endpoints }));
  }

  function handleAddField() {
    editDraft((prev) => ({
      ...prev,
      fields: [
        ...prev.fields,
        { name: "", field_type: "string", required: false, notes: "" },
      ],
    }));
  }

  function handleUpdateField(index: number, patch: Partial<ObjectField>) {
    editDraft((prev) => ({
      ...prev,
      fields: prev.fields.map((f, idx) => (idx === index ? { ...f, ...patch } : f)),
    }));
  }

  function handleRemoveField(index: number) {
    editDraft((prev) => ({
      ...prev,
      fields: prev.fields.filter((_, idx) => idx !== index),
    }));
  }

  function toggleRls(personaId: string, perm: keyof RlsPermissions) {
    editDraft((prev) => {
      const current = prev.rls_matrix[personaId] ?? { ...EMPTY_PERMS };
      return {
        ...prev,
        rls_matrix: {
          ...prev.rls_matrix,
          [personaId]: {
            ...current,
            [perm]: !current[perm],
          },
        },
      };
    });
  }

  async function handleSave() {
    setSaving(true);
    try {
      await onSave(draft);
      setDirty(false);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <h1 className="font-display text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {draft.name}
            </h1>
            {draft.table_name && (
              <Chip tone="neutral" mono>
                {draft.table_name}
              </Chip>
            )}
            <Chip
              tone={
                draft.rls_enabled === true
                  ? "success"
                  : draft.rls_enabled === false
                    ? "danger"
                    : "neutral"
              }
              dot={draft.rls_enabled !== undefined}
            >
              {draft.rls_enabled === true
                ? "RLS Postgres activée"
                : draft.rls_enabled === false
                  ? "RLS désactivée"
                  : "RLS non renseignée"}
            </Chip>
            {(draft.raw_policies?.length ?? 0) > 0 && (
              <Chip tone="info" mono className="tabular-nums">
                {draft.raw_policies.length} polic{draft.raw_policies.length > 1 ? "ies" : "y"} SQL
              </Chip>
            )}
            <Chip tone="neutral" mono className="tabular-nums">
              {draft.fields.length} champ{draft.fields.length > 1 ? "s" : ""}
            </Chip>
            {dirty && (
              <Chip tone="warning" dot>
                Non enregistré
              </Chip>
            )}
          </div>
          <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
            Déclarez les attributs, endpoints et droits CRUD (Row-Level Security) par Persona.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="primary"
            size="sm"
            disabled={saving}
            onClick={() => void handleSave()}
          >
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{saving ? "Enregistrement..." : "Enregistrer"}</span>
          </Button>
          <Button
            variant="danger"
            size="sm"
            aria-label="Supprimer cet objet"
            onClick={() => void onDelete()}
          >
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <div
        className="grid grid-cols-1 gap-4 rounded-[14px] border p-5"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div>
          <label htmlFor="edit-obj-name" className="block text-xs font-medium">
            Nom
          </label>
          <input
            id="edit-obj-name"
            value={draft.name}
            onChange={(e) => editDraft((prev) => ({ ...prev, name: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-obj-desc" className="block text-xs font-medium">
            Description
          </label>
          <textarea
            id="edit-obj-desc"
            rows={2}
            value={draft.description}
            onChange={(e) => editDraft((prev) => ({ ...prev, description: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-obj-endpoints" className="block text-xs font-medium">
            Endpoints (un par ligne ou séparés par des virgules)
          </label>
          <textarea
            id="edit-obj-endpoints"
            rows={2}
            value={endpointsText}
            onChange={(e) => handleEndpointsChange(e.target.value)}
            placeholder={"GET /api/quotes\nPOST /api/quotes"}
            className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-xs"
          />
        </div>
      </div>

      {/* Typed Fields Builder */}
      <div
        className="overflow-hidden rounded-[14px] border"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-3.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <h2 className="font-display text-sm font-semibold tabular-nums">
            Champs typés ({draft.fields.length})
          </h2>
          <Button variant="secondary" size="xs" onClick={handleAddField}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Ajouter un champ</span>
          </Button>
        </div>

        {draft.fields.length === 0 ? (
          <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
            Aucun champ déclaré pour cet objet.
          </p>
        ) : (
          <div className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
            {draft.fields.map((field, idx) => (
              <div
                key={idx}
                className="grid grid-cols-1 items-center gap-2 px-5 py-3 sm:grid-cols-[1fr_7rem_auto_1fr_auto]"
              >
                <input
                  aria-label={`Nom du champ ${idx + 1}`}
                  value={field.name}
                  onChange={(e) => handleUpdateField(idx, { name: e.target.value })}
                  placeholder="total_cents"
                  className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                />
                <input
                  aria-label={`Type du champ ${idx + 1}`}
                  value={field.field_type}
                  onChange={(e) => handleUpdateField(idx, { field_type: e.target.value })}
                  placeholder="integer"
                  className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                />
                <label className="flex items-center gap-1.5 text-[11px] font-medium whitespace-nowrap">
                  <input
                    type="checkbox"
                    checked={field.required}
                    onChange={(e) => handleUpdateField(idx, { required: e.target.checked })}
                  />
                  <span>Requis</span>
                </label>
                <input
                  aria-label={`Notes du champ ${idx + 1}`}
                  value={field.notes}
                  onChange={(e) => handleUpdateField(idx, { notes: e.target.value })}
                  placeholder="Notes / contraintes"
                  className="at-input px-2.5 py-1.5 text-xs"
                />
                <Button
                  variant="ghost"
                  size="xs"
                  aria-label={`Supprimer le champ ${idx + 1}`}
                  onClick={() => handleRemoveField(idx)}
                  className="h-7 w-7 p-0"
                >
                  <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                </Button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* SQL RLS Policies Summary (read-only static scan output) */}
      {(draft.raw_policies?.length ?? 0) > 0 && (
        <div
          className="overflow-hidden rounded-[14px] border"
          style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
        >
          <div className="flex items-center justify-between border-b px-5 py-3.5" style={{ borderColor: "var(--outline-low)" }}>
            <h2 className="font-display text-sm font-semibold tabular-nums">
              Policies SQL détectées ({draft.raw_policies.length})
            </h2>
            <Chip tone="neutral" className="px-1.5 py-0 text-[10px]">
              Lecture seule
            </Chip>
          </div>
          <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
            {draft.raw_policies.map((policy, idx) => (
              <li key={`${policy.name}-${idx}`} className="flex flex-wrap items-center justify-between gap-2 px-5 py-3 text-xs">
                <div className="min-w-0 space-y-1">
                  <div className="font-mono-code font-semibold" style={{ color: "var(--text-high)" }}>
                    {policy.name}
                  </div>
                  <div className="flex flex-wrap items-center gap-1.5 text-[11px]" style={{ color: "var(--text-med)" }}>
                    {policy.sql_roles.length > 0 && (
                      <span>SQL : {policy.sql_roles.join(", ")}</span>
                    )}
                    {policy.app_roles.length > 0 && (
                      <span>· Rôles app : {policy.app_roles.join(", ")}</span>
                    )}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-1">
                  {policy.commands.read && <Chip tone="success" mono className="px-1.5 py-0 text-[10px]">SELECT</Chip>}
                  {policy.commands.create && <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">INSERT</Chip>}
                  {policy.commands.update && <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">UPDATE</Chip>}
                  {policy.commands.delete && <Chip tone="danger" mono className="px-1.5 py-0 text-[10px]">DELETE</Chip>}
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}

      {/* Lifecycle (State Machine) Editor */}
      <div
        className="overflow-hidden rounded-[14px] border"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div
          className="flex flex-wrap items-center justify-between gap-2 border-b px-5 py-3.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <div className="flex items-center gap-2">
            <GitBranch className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">
              Cycle de vie (Machine à états)
            </h2>
            {draft.lifecycle && (
              <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                {draft.lifecycle.states.length} états · {draft.lifecycle.transitions.length} tr.
              </Chip>
            )}
          </div>
          {draft.lifecycle ? (
            <Button variant="ghost" size="xs" onClick={handleClearLifecycle}>
              Retirer
            </Button>
          ) : (
            <Button variant="secondary" size="xs" onClick={handleInitLifecycle}>
              <Plus className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Initialiser</span>
            </Button>
          )}
        </div>

        <div className="space-y-4 p-5">
          <PedagogyTip topic="lifecycle" />

          {!draft.lifecycle ? (
            <p className="text-xs" style={{ color: "var(--text-med)" }}>
              Aucun cycle de vie défini. Ajoutez une machine à états pour valider les transitions
              métier (ex. <code>draft → sent → accepted</code>) et les rôles autorisés.
            </p>
          ) : (
            <>
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <div>
                  <label htmlFor="lifecycle-initial-state" className="block text-xs font-medium">
                    État initial
                  </label>
                  <input
                    id="lifecycle-initial-state"
                    value={draft.lifecycle.initial_state}
                    onChange={(e) => {
                      const val = e.target.value;
                      editDraft((prev) => ({
                        ...prev,
                        lifecycle: { ...ensureLifecycle(prev), initial_state: val },
                      }));
                    }}
                    placeholder="draft"
                    className="at-input font-mono-code mt-1.5 w-full px-2.5 py-1.5 text-xs"
                  />
                </div>
                <div>
                  <label htmlFor="lifecycle-states" className="block text-xs font-medium">
                    États (séparés par virgules)
                  </label>
                  <input
                    id="lifecycle-states"
                    value={statesText}
                    onChange={(e) => {
                      const raw = e.target.value;
                      setStatesText(raw);
                      editDraft((prev) => ({
                        ...prev,
                        lifecycle: { ...ensureLifecycle(prev), states: parseCsvList(raw) },
                      }));
                    }}
                    placeholder="draft, sent, accepted"
                    className="at-input font-mono-code mt-1.5 w-full px-2.5 py-1.5 text-xs"
                  />
                </div>
                <div>
                  <label htmlFor="lifecycle-terminal-states" className="block text-xs font-medium">
                    États terminaux
                  </label>
                  <input
                    id="lifecycle-terminal-states"
                    value={terminalStatesText}
                    onChange={(e) => {
                      const raw = e.target.value;
                      setTerminalStatesText(raw);
                      editDraft((prev) => ({
                        ...prev,
                        lifecycle: {
                          ...ensureLifecycle(prev),
                          terminal_states: parseCsvList(raw),
                        },
                      }));
                    }}
                    placeholder="accepted, cancelled"
                    className="at-input font-mono-code mt-1.5 w-full px-2.5 py-1.5 text-xs"
                  />
                </div>
              </div>

              {draft.lifecycle.states.length > 0 && (
                <div className="flex flex-wrap gap-1.5">
                  {draft.lifecycle.states.map((st) => {
                    const isInit = st === draft.lifecycle?.initial_state;
                    const isTerm = draft.lifecycle?.terminal_states.includes(st);
                    return (
                      <Chip
                        key={st}
                        tone={isInit ? "brand" : isTerm ? "success" : "neutral"}
                        mono
                        className="px-2 py-0.5 text-[10px]"
                      >
                        {st}
                        {isInit ? " (init)" : ""}
                        {isTerm ? " (terminal)" : ""}
                      </Chip>
                    );
                  })}
                </div>
              )}

              <div className="space-y-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
                <p
                  className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                  style={{ color: "var(--text-low)" }}
                >
                  Transitions ({draft.lifecycle.transitions.length})
                </p>

                {draft.lifecycle.transitions.length > 0 && (
                  <ul className="divide-y rounded-[10px] border" style={{ borderColor: "var(--outline-low)" }}>
                    {draft.lifecycle.transitions.map((tr, idx) => (
                      <li
                        key={`${tr.from}-${tr.to}-${tr.trigger}-${idx}`}
                        className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs"
                        style={{ borderColor: "var(--outline-low)" }}
                      >
                        <div className="min-w-0 space-y-1">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <code className="font-mono-code font-semibold">{tr.from}</code>
                            <ArrowRight className="h-3 w-3" style={{ color: "var(--text-low)" }} aria-hidden="true" />
                            <code className="font-mono-code font-semibold">{tr.to}</code>
                            <span style={{ color: "var(--text-med)" }}>via {tr.trigger}</span>
                          </div>
                          <div className="flex flex-wrap items-center gap-1.5 text-[10px]">
                            {tr.allowed_roles.length > 0 && (
                              <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">
                                rôles: {tr.allowed_roles.join(", ")}
                              </Chip>
                            )}
                            {tr.rule_codes.length > 0 && (
                              <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">
                                règles: {tr.rule_codes.join(", ")}
                              </Chip>
                            )}
                            {tr.side_effects.length > 0 && (
                              <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">
                                effets: {tr.side_effects.join(", ")}
                              </Chip>
                            )}
                          </div>
                        </div>
                        <Button
                          variant="ghost"
                          size="xs"
                          aria-label={`Supprimer transition ${tr.from} vers ${tr.to}`}
                          onClick={() => handleRemoveTransition(idx)}
                          className="h-7 w-7 p-0"
                        >
                          <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        </Button>
                      </li>
                    ))}
                  </ul>
                )}

                <div
                  className="grid grid-cols-1 gap-2 rounded-[10px] border p-3 sm:grid-cols-3"
                  style={{
                    backgroundColor: "var(--surface-s1)",
                    borderColor: "var(--outline-low)",
                  }}
                >
                  <input
                    aria-label="Transition depuis (from)"
                    value={newTrFrom}
                    onChange={(e) => setNewTrFrom(e.target.value)}
                    placeholder="De (ex. draft)"
                    className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Transition vers (to)"
                    value={newTrTo}
                    onChange={(e) => setNewTrTo(e.target.value)}
                    placeholder="Vers (ex. sent)"
                    className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Déclencheur de la transition"
                    value={newTrTrigger}
                    onChange={(e) => setNewTrTrigger(e.target.value)}
                    placeholder="Déclencheur (ex. send)"
                    className="at-input px-2.5 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Rôles autorisés"
                    value={newTrRoles}
                    onChange={(e) => setNewTrRoles(e.target.value)}
                    placeholder="Rôles (admin, owner)"
                    className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                  />
                  <input
                    aria-label="Codes de règles"
                    value={newTrRuleCodes}
                    onChange={(e) => setNewTrRuleCodes(e.target.value)}
                    placeholder="Règles (RM-001)"
                    className="at-input font-mono-code px-2.5 py-1.5 text-xs"
                  />
                  <div className="flex items-center gap-1.5">
                    <input
                      aria-label="Effets de bord"
                      value={newTrSideEffects}
                      onChange={(e) => setNewTrSideEffects(e.target.value)}
                      placeholder="Effets (send_email)"
                      className="at-input font-mono-code min-w-0 flex-1 px-2.5 py-1.5 text-xs"
                    />
                    <Button
                      variant="secondary"
                      size="xs"
                      disabled={!newTrFrom.trim() || !newTrTo.trim() || !newTrTrigger.trim()}
                      onClick={handleAddTransition}
                    >
                      <Plus className="h-3 w-3" aria-hidden="true" />
                      <span>Ajouter</span>
                    </Button>
                  </div>
                </div>
              </div>
            </>
          )}
        </div>
      </div>

      {/* Interactive RLS Matrix */}
      <div
        className="overflow-hidden rounded-[14px] border"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div
          className="space-y-2.5 border-b px-5 py-3.5"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <h2 className="font-display text-sm font-semibold">
            Matrice RLS (Personas × CRUD)
          </h2>
          <PedagogyTip topic="rls" />
        </div>

        {personas.length === 0 ? (
          <p className="px-5 py-4 text-xs" style={{ color: "var(--text-med)" }}>
            Aucun persona défini. Créez des Personas dans l&apos;onglet Parcours pour renseigner
            la matrice RLS.
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full border-collapse text-xs">
              <thead>
                <tr
                  className="border-b text-left text-[11px] uppercase tracking-[0.05em]"
                  style={{
                    borderColor: "var(--outline-low)",
                    backgroundColor: "var(--surface-s1)",
                    color: "var(--text-low)",
                  }}
                >
                  <th className="px-5 py-2.5 font-semibold">Persona</th>
                  <th className="px-3 py-2.5 text-center font-semibold">Lecture</th>
                  <th className="px-3 py-2.5 text-center font-semibold">Création</th>
                  <th className="px-3 py-2.5 text-center font-semibold">Modification</th>
                  <th className="px-3 py-2.5 text-center font-semibold">Suppression</th>
                </tr>
              </thead>
              <tbody className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
                {personas.map((persona) => {
                  const perms = draft.rls_matrix[persona.id] ?? EMPTY_PERMS;
                  const cols: Array<{ key: keyof RlsPermissions; label: string }> = [
                    { key: "read", label: "Lecture" },
                    { key: "create", label: "Création" },
                    { key: "update", label: "Modification" },
                    { key: "delete", label: "Suppression" },
                  ];
                  return (
                    <tr key={persona.id}>
                      <td className="px-5 py-3">
                        <div className="font-semibold" style={{ color: "var(--text-high)" }}>
                          {persona.name}
                        </div>
                        <div className="text-[11px]" style={{ color: "var(--text-med)" }}>
                          {persona.role}
                        </div>
                      </td>
                      {cols.map((col) => (
                        <td key={col.key} className="px-3 py-3 text-center">
                          <input
                            type="checkbox"
                            aria-label={`${persona.name} — ${col.label}`}
                            checked={perms[col.key]}
                            onChange={() => toggleRls(persona.id, col.key)}
                          />
                        </td>
                      ))}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}
