import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  Eye,
  Play,
  Plus,
  Route,
  Save,
  Trash2,
  UserRound,
  X,
} from "lucide-react";
import type {
  ErrorCost,
  FieldConstraints,
  Persona,
  PersonaAccessLevel,
  Scenario,
  ScenarioStep,
  SurfaceStateKey,
  TechComfort,
  UsageFrequency,
} from "../generated";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, type Tone } from "./ui";

const ACCESS_OPTIONS: Array<{ value: PersonaAccessLevel; label: string; tone: Tone }> = [
  { value: "allowed", label: "Autorisé", tone: "success" },
  { value: "restricted", label: "Limité", tone: "info" },
  { value: "paid", label: "Payant", tone: "brand" },
  { value: "blocked", label: "Bloqué", tone: "danger" },
];

const STATE_OPTIONS: Array<{ value: SurfaceStateKey; label: string }> = [
  { value: "normal", label: "Normal" },
  { value: "empty", label: "Vide" },
  { value: "loading", label: "Chargement" },
  { value: "error", label: "Erreur" },
  { value: "unauthorized", label: "Non autorisé" },
];

type Selection =
  | { kind: "persona"; id: string }
  | { kind: "scenario"; id: string }
  | null;

export function ScenariosView() {
  const surfaces = useStudioStore((s) => s.surfaces);
  const personas = useStudioStore((s) => s.personas);
  const scenarios = useStudioStore((s) => s.scenarios);
  const diagnostics = useStudioStore((s) => s.diagnostics);
  const activePersonaId = useStudioStore((s) => s.activePersonaId);
  const setActivePersonaId = useStudioStore((s) => s.setActivePersonaId);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const startWalkthrough = useStudioStore((s) => s.startWalkthrough);
  const createPersona = useStudioStore((s) => s.createPersona);
  const updatePersona = useStudioStore((s) => s.updatePersona);
  const deletePersona = useStudioStore((s) => s.deletePersona);
  const createScenario = useStudioStore((s) => s.createScenario);
  const updateScenario = useStudioStore((s) => s.updateScenario);
  const deleteScenario = useStudioStore((s) => s.deleteScenario);

  const [selection, setSelection] = useState<Selection>(() => {
    if (scenarios[0]) {
      return { kind: "scenario", id: scenarios[0].id };
    }
    if (personas[0]) {
      return { kind: "persona", id: personas[0].id };
    }
    return null;
  });

  const resolvedSelection: Selection = useMemo(() => {
    if (selection?.kind === "persona" && personas.some((p) => p.id === selection.id)) {
      return selection;
    }
    if (selection?.kind === "scenario" && scenarios.some((s) => s.id === selection.id)) {
      return selection;
    }
    if (scenarios[0]) {
      return { kind: "scenario", id: scenarios[0].id };
    }
    if (personas[0]) {
      return { kind: "persona", id: personas[0].id };
    }
    return null;
  }, [selection, personas, scenarios]);

  const personaDialogRef = useRef<HTMLDialogElement>(null);
  const scenarioDialogRef = useRef<HTMLDialogElement>(null);

  const [newPersName, setNewPersName] = useState("");
  const [newPersRole, setNewPersRole] = useState("");
  const [newPersPlan, setNewPersPlan] = useState("");

  const [newScenCode, setNewScenCode] = useState("");
  const [newScenTitle, setNewScenTitle] = useState("");
  const [newScenGoal, setNewScenGoal] = useState("");
  const [newScenPersonaId, setNewScenPersonaId] = useState("");

  const scenarioWarningsById = useMemo(() => {
    const map: Record<string, number> = {};
    for (const item of diagnostics?.items ?? []) {
      if (item.entity_id && item.code.startsWith("scenario_") && item.severity === "warning") {
        map[item.entity_id] = (map[item.entity_id] ?? 0) + 1;
      }
    }
    return map;
  }, [diagnostics]);

  async function handleCreatePersona(e: React.FormEvent) {
    e.preventDefault();
    if (!newPersName.trim() || !newPersRole.trim()) {
      return;
    }
    const now = new Date().toISOString();
    const created = await createPersona({
      id: generateUlidId("pers"),
      name: newPersName.trim(),
      role: newPersRole.trim(),
      plan: newPersPlan.trim(),
      context: "",
      frequency: "weekly",
      tech_comfort: "medium",
      error_cost: "medium",
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
      surface_access: {},
      validated_refs: {},
    });
    setSelection({ kind: "persona", id: created.id });
    setNewPersName("");
    setNewPersRole("");
    setNewPersPlan("");
    personaDialogRef.current?.close();
  }

  async function handleCreateScenario(e: React.FormEvent) {
    e.preventDefault();
    if (!newScenTitle.trim()) {
      return;
    }
    const now = new Date().toISOString();
    const autoCode = `SC-${String(scenarios.length + 1).padStart(3, "0")}`;
    const created = await createScenario({
      id: generateUlidId("scen"),
      code: newScenCode.trim() || autoCode,
      title: newScenTitle.trim(),
      goal: newScenGoal.trim(),
      persona_id: newScenPersonaId || undefined,
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
      steps: [],
      validated_refs: {},
    });
    setSelection({ kind: "scenario", id: created.id });
    setNewScenCode("");
    setNewScenTitle("");
    setNewScenGoal("");
    setNewScenPersonaId("");
    scenarioDialogRef.current?.close();
  }

  const activePersona =
    resolvedSelection?.kind === "persona"
      ? personas.find((p) => p.id === resolvedSelection.id) ?? null
      : null;

  const activeScenario =
    resolvedSelection?.kind === "scenario"
      ? scenarios.find((s) => s.id === resolvedSelection.id) ?? null
      : null;

  const activeScenarioDiagnostics = useMemo(() => {
    if (!activeScenario) {
      return [];
    }
    return (diagnostics?.items ?? []).filter(
      (i) => i.entity_id === activeScenario.id && i.code.startsWith("scenario_"),
    );
  }, [diagnostics, activeScenario]);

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
            <UserRound className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">Personas &amp; Rôles</h2>
          </div>
          <Button
            variant="secondary"
            size="xs"
            onClick={() => personaDialogRef.current?.showModal()}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Persona</span>
          </Button>
        </div>

        <ul className="space-y-1 border-b p-2.5" style={{ borderColor: "var(--outline-low)" }}>
          {personas.length === 0 ? (
            <li className="px-2 py-3 text-xs" style={{ color: "var(--text-med)" }}>
              Aucun persona défini. Créez un profil (ex. Invité, Admin) pour activer la Lentille Canvas.
            </li>
          ) : (
            personas.map((pers) => {
              const isSelected = resolvedSelection?.kind === "persona" && resolvedSelection.id === pers.id;
              const isLensActive = activePersonaId === pers.id;
              return (
                <li key={pers.id} className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() => setSelection({ kind: "persona", id: pers.id })}
                    className="flex min-w-0 flex-1 items-center justify-between gap-2 rounded-[10px] border px-3 py-2 text-left transition-colors"
                    style={{
                      backgroundColor: isSelected ? "var(--brand-tint)" : "transparent",
                      borderColor: isSelected ? "var(--brand-border)" : "transparent",
                    }}
                  >
                    <div className="min-w-0">
                      <div className="truncate text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                        {pers.name}
                      </div>
                      <div className="truncate text-[11px]" style={{ color: "var(--text-med)" }}>
                        {pers.role}
                        {pers.plan ? ` · ${pers.plan}` : ""}
                      </div>
                    </div>
                    {isLensActive && (
                      <Chip tone="brand" dot className="px-1.5 py-0 text-[10px]">
                        Lentille
                      </Chip>
                    )}
                  </button>
                  <Button
                    variant="ghost"
                    size="xs"
                    title="Activer la Lentille sur le Canvas"
                    aria-label={`Activer la lentille ${pers.name}`}
                    onClick={() => {
                      setActivePersonaId(pers.id);
                      setActiveTab("canvas");
                    }}
                  >
                    <Eye className="h-3.5 w-3.5" aria-hidden="true" />
                  </Button>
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
            <Route className="h-4 w-4" style={{ color: "var(--text-med)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold">Scénarios</h2>
          </div>
          <Button
            variant="primary"
            size="xs"
            onClick={() => {
              setNewScenCode(`SC-${String(scenarios.length + 1).padStart(3, "0")}`);
              scenarioDialogRef.current?.showModal();
            }}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Scénario</span>
          </Button>
        </div>

        <ul className="flex-1 space-y-1 overflow-y-auto p-2.5">
          {scenarios.length === 0 ? (
            <li className="px-2 py-3 text-xs" style={{ color: "var(--text-med)" }}>
              Aucun scénario d&apos;usage. Reliez vos Surfaces étape par étape pour lancer un Walkthrough (W).
            </li>
          ) : (
            scenarios.map((scen) => {
              const isSelected = resolvedSelection?.kind === "scenario" && resolvedSelection.id === scen.id;
              const warnCount = scenarioWarningsById[scen.id] ?? 0;
              return (
                <li key={scen.id}>
                  <button
                    type="button"
                    onClick={() => setSelection({ kind: "scenario", id: scen.id })}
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
                          {scen.code}
                        </span>
                        <span
                          className="truncate text-xs font-semibold"
                          style={{ color: "var(--text-high)" }}
                        >
                          {scen.title}
                        </span>
                      </div>
                      <div className="tabular-nums mt-0.5 text-[11px]" style={{ color: "var(--text-med)" }}>
                        {scen.steps.length} étape{scen.steps.length > 1 ? "s" : ""}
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
      </aside>

      <section className="overflow-y-auto p-6">
        {activePersona ? (
          <PersonaEditor
            key={activePersona.id}
            persona={activePersona}
            surfaces={surfaces}
            isLensActive={activePersonaId === activePersona.id}
            onActivateLens={() => {
              setActivePersonaId(activePersona.id);
              setActiveTab("canvas");
            }}
            onSave={updatePersona}
            onDelete={async () => {
              await deletePersona(activePersona.id);
              setSelection(null);
            }}
          />
        ) : activeScenario ? (
          <ScenarioEditor
            key={activeScenario.id}
            scenario={activeScenario}
            personas={personas}
            surfaces={surfaces}
            diagnostics={activeScenarioDiagnostics}
            onSave={updateScenario}
            onDelete={async () => {
              await deleteScenario(activeScenario.id);
              setSelection(null);
            }}
            onLaunchWalkthrough={() => startWalkthrough(activeScenario.id)}
          />
        ) : (
          <div className="mx-auto max-w-lg py-16 text-center">
            <h1 className="font-display text-lg font-semibold" style={{ color: "var(--text-high)" }}>
              Explorez vos parcours à rythme humain
            </h1>
            <p className="mt-2 text-sm" style={{ color: "var(--text-med)" }}>
              Définissez vos Personas (Admin, Invité, Client Pro) pour filtrer le Canvas avec la Lentille, puis assemblez des scénarios d&apos;usage vérifiés par le linter d&apos;ergonomie.
            </p>
            <div className="mt-6 flex items-center justify-center gap-2">
              <Button variant="secondary" size="sm" onClick={() => personaDialogRef.current?.showModal()}>
                <Plus className="h-4 w-4" aria-hidden="true" />
                <span>Créer un Persona</span>
              </Button>
              <Button
                variant="primary"
                size="sm"
                onClick={() => {
                  setNewScenCode(`SC-${String(scenarios.length + 1).padStart(3, "0")}`);
                  scenarioDialogRef.current?.showModal();
                }}
              >
                <Plus className="h-4 w-4" aria-hidden="true" />
                <span>Créer un Scénario</span>
              </Button>
            </div>
          </div>
        )}
      </section>

      <dialog ref={personaDialogRef} aria-labelledby="new-persona-title">
        <form onSubmit={(e) => void handleCreatePersona(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-persona-title" className="font-display text-lg font-semibold">
                Nouveau Persona
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Représente un rôle ou un plan tarifaire pour la Lentille Canvas.
              </p>
            </div>
            <Button variant="ghost" size="xs" aria-label="Fermer" onClick={() => personaDialogRef.current?.close()}>
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="space-y-4">
            <div>
              <label htmlFor="pers-name" className="block text-xs font-medium">
                Nom
              </label>
              <input
                id="pers-name"
                autoFocus
                required
                value={newPersName}
                onChange={(e) => setNewPersName(e.target.value)}
                placeholder="ex. Invité"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="pers-role" className="block text-xs font-medium">
                Rôle technique
              </label>
              <input
                id="pers-role"
                required
                value={newPersRole}
                onChange={(e) => setNewPersRole(e.target.value)}
                placeholder="ex. guest, member, admin"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="pers-plan" className="block text-xs font-medium">
                Plan (optionnel)
              </label>
              <input
                id="pers-plan"
                value={newPersPlan}
                onChange={(e) => setNewPersPlan(e.target.value)}
                placeholder="ex. free, pro, enterprise"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
            <Button variant="secondary" size="sm" onClick={() => personaDialogRef.current?.close()}>
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Créer
            </Button>
          </div>
        </form>
      </dialog>

      <dialog ref={scenarioDialogRef} aria-labelledby="new-scenario-title">
        <form onSubmit={(e) => void handleCreateScenario(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h1 id="new-scenario-title" className="font-display text-lg font-semibold">
                Nouveau Scénario d&apos;usage
              </h1>
              <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
                Enchaînement ordonné d&apos;étapes jouable en Walkthrough (W).
              </p>
            </div>
            <Button variant="ghost" size="xs" aria-label="Fermer" onClick={() => scenarioDialogRef.current?.close()}>
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>

          <div className="space-y-4">
            <div className="grid grid-cols-[7rem_1fr] gap-3">
              <div>
                <label htmlFor="scen-code" className="block text-xs font-medium">
                  Code
                </label>
                <input
                  id="scen-code"
                  required
                  value={newScenCode}
                  onChange={(e) => setNewScenCode(e.target.value)}
                  className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
              <div>
                <label htmlFor="scen-title" className="block text-xs font-medium">
                  Titre
                </label>
                <input
                  id="scen-title"
                  autoFocus
                  required
                  value={newScenTitle}
                  onChange={(e) => setNewScenTitle(e.target.value)}
                  placeholder="ex. Création d'un premier devis"
                  className="at-input mt-1.5 w-full px-3 py-2 text-sm"
                />
              </div>
            </div>

            <div>
              <label htmlFor="scen-persona" className="block text-xs font-medium">
                Persona lié (optionnel)
              </label>
              <select
                id="scen-persona"
                value={newScenPersonaId}
                onChange={(e) => setNewScenPersonaId(e.target.value)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              >
                <option value="">Aucun persona spécifique</option>
                {personas.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.role})
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label htmlFor="scen-goal" className="block text-xs font-medium">
                Objectif utilisateur
              </label>
              <textarea
                id="scen-goal"
                rows={2}
                value={newScenGoal}
                onChange={(e) => setNewScenGoal(e.target.value)}
                placeholder="Que cherche à accomplir l'humain dans ce parcours ?"
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
            <Button variant="secondary" size="sm" onClick={() => scenarioDialogRef.current?.close()}>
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

interface PersonaEditorProps {
  persona: Persona;
  surfaces: ReturnType<typeof useStudioStore.getState>["surfaces"];
  isLensActive: boolean;
  onActivateLens: () => void;
  onSave: (persona: Persona) => Promise<Persona>;
  onDelete: () => Promise<void>;
}

const DEFAULT_FIELD_CONSTRAINTS: FieldConstraints = {
  device: "",
  environment: "",
  network: "",
  time_pressure: "",
  min_touch_target_px: 44,
  require_aaa_contrast: false,
  offline_retry_required: false,
};

function PersonaEditor({
  persona,
  surfaces,
  isLensActive,
  onActivateLens,
  onSave,
  onDelete,
}: PersonaEditorProps) {
  const [draft, setDraft] = useState<Persona>(persona);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  const fc: FieldConstraints = draft.field_constraints ?? DEFAULT_FIELD_CONSTRAINTS;

  function patchFieldConstraints(patch: Partial<FieldConstraints>) {
    editDraft((prev) => ({
      ...prev,
      field_constraints: {
        ...(prev.field_constraints ?? DEFAULT_FIELD_CONSTRAINTS),
        ...patch,
      },
    }));
  }

  useEffect(() => {
    if (!dirty) {
      setDraft(persona);
    }
  }, [persona.id, persona.rev_hash, persona.updated_at, dirty, persona]);

  function editDraft(updater: (prev: Persona) => Persona) {
    setDraft(updater);
    setDirty(true);
  }

  async function save(next: Persona) {
    setSaving(true);
    try {
      await onSave(next);
      setDirty(false);
    } finally {
      setSaving(false);
    }
  }

  async function handleAccessChange(surfaceId: string, level: PersonaAccessLevel) {
    const nextAccess = { ...draft.surface_access };
    if (level === "allowed") {
      delete nextAccess[surfaceId];
    } else {
      nextAccess[surfaceId] = level;
    }
    const updated: Persona = { ...draft, surface_access: nextAccess };
    setDraft(updated);
    await save(updated);
  }

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="font-display text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {draft.name}
            </h1>
            <Chip tone="neutral" mono>
              {draft.role}
            </Chip>
            {isLensActive && (
              <Chip tone="brand" dot>
                Lentille active
              </Chip>
            )}
          </div>
          <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
            Les accès définis ici colorent instantanément le Canvas et alimentent le linter d&apos;ergonomie.
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button variant="secondary" size="sm" onClick={onActivateLens}>
            <Eye className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Activer la Lentille</span>
          </Button>
          <Button variant="primary" size="sm" disabled={saving} onClick={() => void save(draft)}>
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Enregistrer</span>
          </Button>
          <Button variant="danger" size="sm" onClick={() => void onDelete()} aria-label="Supprimer ce persona">
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          </Button>
        </div>
      </div>

      <div
        className="grid grid-cols-1 gap-4 rounded-[14px] border p-5 sm:grid-cols-2"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div>
          <label htmlFor="edit-pers-name" className="block text-xs font-medium">
            Nom
          </label>
          <input
            id="edit-pers-name"
            value={draft.name}
            onChange={(e) => editDraft((prev) => ({ ...prev, name: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-pers-role" className="block text-xs font-medium">
            Rôle
          </label>
          <input
            id="edit-pers-role"
            value={draft.role}
            onChange={(e) => editDraft((prev) => ({ ...prev, role: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-pers-plan" className="block text-xs font-medium">
            Plan
          </label>
          <input
            id="edit-pers-plan"
            value={draft.plan}
            onChange={(e) => editDraft((prev) => ({ ...prev, plan: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-pers-freq" className="block text-xs font-medium">
            Fréquence d&apos;usage
          </label>
          <select
            id="edit-pers-freq"
            value={draft.frequency}
            onChange={(e) =>
              editDraft((prev) => ({ ...prev, frequency: e.target.value as UsageFrequency }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            <option value="daily">Quotidienne</option>
            <option value="weekly">Hebdomadaire</option>
            <option value="occasional">Occasionnelle</option>
          </select>
        </div>
        <div>
          <label htmlFor="edit-pers-tech" className="block text-xs font-medium">
            Aisance technique
          </label>
          <select
            id="edit-pers-tech"
            value={draft.tech_comfort}
            onChange={(e) =>
              editDraft((prev) => ({ ...prev, tech_comfort: e.target.value as TechComfort }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            <option value="low">Débutant</option>
            <option value="medium">Intermédiaire</option>
            <option value="high">Avancé</option>
          </select>
        </div>
        <div>
          <label htmlFor="edit-pers-cost" className="block text-xs font-medium">
            Coût d&apos;erreur
          </label>
          <select
            id="edit-pers-cost"
            value={draft.error_cost}
            onChange={(e) =>
              editDraft((prev) => ({ ...prev, error_cost: e.target.value as ErrorCost }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            <option value="low">Faible</option>
            <option value="medium">Moyen</option>
            <option value="high">Critique</option>
          </select>
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-pers-context" className="block text-xs font-medium">
            Contexte terrain
          </label>
          <textarea
            id="edit-pers-context"
            rows={2}
            value={draft.context}
            onChange={(e) => editDraft((prev) => ({ ...prev, context: e.target.value }))}
            placeholder="Sur mobile, pressé, découvre la plateforme..."
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
      </div>

      <div
        className="space-y-4 rounded-[14px] border p-5"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
              Contraintes terrain
            </h2>
            <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">
              FieldConstraints
            </Chip>
          </div>
          {draft.field_constraints && (
            <Button
              variant="ghost"
              size="xs"
              onClick={() =>
                editDraft((prev) => ({
                  ...prev,
                  field_constraints: undefined,
                }))
              }
            >
              Effacer
            </Button>
          )}
        </div>
        <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
          Ces contraintes sont injectées automatiquement dans les contrats de page et de zone des écrans accessibles à ce persona.
        </p>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <div>
            <label htmlFor="edit-fc-device" className="block text-xs font-medium">
              Appareil principal
            </label>
            <input
              id="edit-fc-device"
              list="fc-device-options"
              value={fc.device}
              onChange={(e) => patchFieldConstraints({ device: e.target.value })}
              placeholder="ex. mobile, tablet, desktop"
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
            <datalist id="fc-device-options">
              <option value="mobile" />
              <option value="tablet" />
              <option value="desktop" />
              <option value="kiosk" />
            </datalist>
          </div>

          <div>
            <label htmlFor="edit-fc-environment" className="block text-xs font-medium">
              Environnement
            </label>
            <input
              id="edit-fc-environment"
              list="fc-env-options"
              value={fc.environment}
              onChange={(e) => patchFieldConstraints({ environment: e.target.value })}
              placeholder="ex. extérieur soleil, atelier, bureau"
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
            <datalist id="fc-env-options">
              <option value="extérieur plein soleil" />
              <option value="atelier / gants" />
              <option value="mobilité / transport" />
              <option value="bureau" />
            </datalist>
          </div>

          <div>
            <label htmlFor="edit-fc-network" className="block text-xs font-medium">
              Réseau
            </label>
            <input
              id="edit-fc-network"
              list="fc-network-options"
              value={fc.network}
              onChange={(e) => patchFieldConstraints({ network: e.target.value })}
              placeholder="ex. 3G instable, 4G, Wi-Fi"
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
            <datalist id="fc-network-options">
              <option value="3G instable" />
              <option value="4G intermittente" />
              <option value="Wi-Fi stable" />
              <option value="Hors-ligne fréquent" />
            </datalist>
          </div>

          <div>
            <label htmlFor="edit-fc-time-pressure" className="block text-xs font-medium">
              Pression temporelle
            </label>
            <input
              id="edit-fc-time-pressure"
              list="fc-pressure-options"
              value={fc.time_pressure}
              onChange={(e) => patchFieldConstraints({ time_pressure: e.target.value })}
              placeholder="ex. low, medium, high"
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
            <datalist id="fc-pressure-options">
              <option value="low" />
              <option value="medium" />
              <option value="high" />
              <option value="critical" />
            </datalist>
          </div>

          <div>
            <label htmlFor="edit-fc-touch-target" className="block text-xs font-medium">
              Cible tactile min. (px)
            </label>
            <input
              id="edit-fc-touch-target"
              type="number"
              min={24}
              max={96}
              value={fc.min_touch_target_px}
              onChange={(e) => {
                const parsed = Number.parseInt(e.target.value, 10);
                patchFieldConstraints({
                  min_touch_target_px: Number.isFinite(parsed) ? parsed : 44,
                });
              }}
              className="at-input tabular-nums mt-1.5 w-full px-3 py-2 text-sm"
            />
          </div>

          <div className="flex flex-col justify-end gap-2.5 pb-1">
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-medium">
              <input
                id="edit-fc-aaa"
                type="checkbox"
                checked={fc.require_aaa_contrast}
                onChange={(e) => patchFieldConstraints({ require_aaa_contrast: e.target.checked })}
                className="h-4 w-4 rounded"
              />
              <span>Contraste AAA requis (7:1)</span>
            </label>
            <label className="inline-flex cursor-pointer items-center gap-2 text-xs font-medium">
              <input
                id="edit-fc-offline"
                type="checkbox"
                checked={fc.offline_retry_required}
                onChange={(e) =>
                  patchFieldConstraints({ offline_retry_required: e.target.checked })
                }
                className="h-4 w-4 rounded"
              />
              <span>Retry hors-ligne / 3G requis</span>
            </label>
          </div>
        </div>
      </div>

      <div
        className="overflow-hidden rounded-[14px] border"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div className="border-b px-5 py-3.5" style={{ borderColor: "var(--outline-low)" }}>
          <h2 className="font-display text-sm font-semibold">Matrice d&apos;accès par Surface</h2>
        </div>

        {surfaces.length === 0 ? (
          <p className="px-5 py-6 text-xs" style={{ color: "var(--text-med)" }}>
            Aucune Surface disponible.
          </p>
        ) : (
          <ul className="divide-y" style={{ borderColor: "var(--outline-low)" }}>
            {surfaces.map((surf) => {
              const current: PersonaAccessLevel = draft.surface_access[surf.id] ?? "allowed";
              return (
                <li
                  key={surf.id}
                  className="flex flex-wrap items-center justify-between gap-3 px-5 py-3"
                >
                  <div className="min-w-0">
                    <div className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                      {surf.title}
                    </div>
                    {surf.code_binding?.route_pattern && (
                      <code
                        className="font-mono-code text-[11px]"
                        style={{ color: "var(--text-med)" }}
                      >
                        {surf.code_binding.route_pattern}
                      </code>
                    )}
                  </div>
                  <div className="flex items-center gap-1" role="group" aria-label={`Accès ${surf.title}`}>
                    {ACCESS_OPTIONS.map((opt) => {
                      const active = current === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          aria-pressed={active}
                          onClick={() => void handleAccessChange(surf.id, opt.value)}
                          className="rounded-[7px] border px-2.5 py-1 text-[11px] font-medium transition-colors"
                          style={{
                            backgroundColor: active
                              ? opt.tone === "success"
                                ? "var(--success-tint)"
                                : opt.tone === "info"
                                  ? "var(--info-tint)"
                                  : opt.tone === "brand"
                                    ? "var(--brand-tint)"
                                    : "var(--danger-tint)"
                              : "transparent",
                            borderColor: active
                              ? opt.tone === "success"
                                ? "var(--success-border)"
                                : opt.tone === "info"
                                  ? "var(--info-border)"
                                  : opt.tone === "brand"
                                    ? "var(--brand-border)"
                                    : "var(--danger-border)"
                              : "var(--outline-low)",
                            color: active
                              ? opt.tone === "success"
                                ? "var(--success-text)"
                                : opt.tone === "info"
                                  ? "var(--info-text)"
                                  : opt.tone === "brand"
                                    ? "var(--brand-text)"
                                    : "var(--danger-text)"
                              : "var(--text-med)",
                          }}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </div>
  );
}

interface ScenarioEditorProps {
  scenario: Scenario;
  personas: Persona[];
  surfaces: ReturnType<typeof useStudioStore.getState>["surfaces"];
  diagnostics: NonNullable<ReturnType<typeof useStudioStore.getState>["diagnostics"]>["items"];
  onSave: (scenario: Scenario) => Promise<Scenario>;
  onDelete: () => Promise<void>;
  onLaunchWalkthrough: () => void;
}

function ScenarioEditor({
  scenario,
  personas,
  surfaces,
  diagnostics,
  onSave,
  onDelete,
  onLaunchWalkthrough,
}: ScenarioEditorProps) {
  const [draft, setDraft] = useState<Scenario>(scenario);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!dirty) {
      setDraft(scenario);
    }
  }, [scenario.id, scenario.rev_hash, scenario.updated_at, dirty, scenario]);

  function editDraft(updater: (prev: Scenario) => Scenario) {
    setDraft(updater);
    setDirty(true);
  }

  async function save(next: Scenario) {
    setSaving(true);
    try {
      await onSave(next);
      setDirty(false);
    } finally {
      setSaving(false);
    }
  }

  async function handleLaunch() {
    if (dirty) {
      await save(draft);
    }
    onLaunchWalkthrough();
  }

  function addStep() {
    const defaultSurface = surfaces[0];
    if (!defaultSurface) {
      return;
    }
    const nextStep: ScenarioStep = {
      surface_id: defaultSurface.id,
      state: "normal",
      action: "",
      expected_outcome: "",
    };
    editDraft((prev) => ({ ...prev, steps: [...prev.steps, nextStep] }));
  }

  function updateStep(index: number, patch: Partial<ScenarioStep>) {
    editDraft((prev) => ({
      ...prev,
      steps: prev.steps.map((step, i) => (i === index ? { ...step, ...patch } : step)),
    }));
  }

  function moveStep(index: number, delta: -1 | 1) {
    editDraft((prev) => {
      const target = index + delta;
      if (target < 0 || target >= prev.steps.length) {
        return prev;
      }
      const nextSteps = [...prev.steps];
      const [item] = nextSteps.splice(index, 1);
      nextSteps.splice(target, 0, item);
      return { ...prev, steps: nextSteps };
    });
  }

  function removeStep(index: number) {
    editDraft((prev) => ({
      ...prev,
      steps: prev.steps.filter((_, i) => i !== index),
    }));
  }

  return (
    <div className="mx-auto max-w-3xl space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <Chip tone="neutral" mono>
              {draft.code}
            </Chip>
            <h1 className="font-display text-xl font-semibold" style={{ color: "var(--text-high)" }}>
              {draft.title}
            </h1>
          </div>
          <p className="mt-1 text-xs" style={{ color: "var(--text-med)" }}>
            Rejouez ce scénario pas à pas sur le Canvas avec le raccourci W (← / → / Échap).
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={draft.steps.length === 0 || saving}
            onClick={() => void handleLaunch()}
          >
            <Play className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Lancer le Walkthrough (W)</span>
          </Button>
          <Button variant="primary" size="sm" disabled={saving} onClick={() => void save(draft)}>
            <Save className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Enregistrer</span>
          </Button>
          <Button variant="danger" size="sm" onClick={() => void onDelete()} aria-label="Supprimer ce scénario">
            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
          </Button>
        </div>
      </div>

      {diagnostics.length > 0 ? (
        <InfoNote
          tone={diagnostics.some((d) => d.severity === "warning") ? "warning" : "info"}
          icon={<AlertTriangle className="h-4 w-4" />}
          title={`Linter d'ergonomie (${diagnostics.length})`}
        >
          <ul className="space-y-1">
            {diagnostics.map((item, idx) => (
              <li key={`${item.code}-${idx}`} className="flex items-start gap-2">
                <span className="font-mono-code text-[10px]" style={{ color: "var(--text-med)" }}>
                  {item.code}
                </span>
                <span>{item.message}</span>
              </li>
            ))}
          </ul>
        </InfoNote>
      ) : (
        <InfoNote
          tone="success"
          icon={<CheckCircle2 className="h-4 w-4" />}
          title="Linter d'ergonomie : aucune alerte détectée sur ce scénario."
        />
      )}

      <div
        className="grid grid-cols-1 gap-4 rounded-[14px] border p-5 sm:grid-cols-2"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div>
          <label htmlFor="edit-scen-code" className="block text-xs font-medium">
            Code
          </label>
          <input
            id="edit-scen-code"
            value={draft.code}
            onChange={(e) => editDraft((prev) => ({ ...prev, code: e.target.value }))}
            className="at-input font-mono-code mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div>
          <label htmlFor="edit-scen-persona" className="block text-xs font-medium">
            Persona
          </label>
          <select
            id="edit-scen-persona"
            value={draft.persona_id ?? ""}
            onChange={(e) =>
              editDraft((prev) => ({ ...prev, persona_id: e.target.value || undefined }))
            }
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          >
            <option value="">Aucun persona spécifique</option>
            {personas.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({p.role})
              </option>
            ))}
          </select>
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-scen-title" className="block text-xs font-medium">
            Titre
          </label>
          <input
            id="edit-scen-title"
            value={draft.title}
            onChange={(e) => editDraft((prev) => ({ ...prev, title: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
        <div className="sm:col-span-2">
          <label htmlFor="edit-scen-goal" className="block text-xs font-medium">
            Objectif
          </label>
          <textarea
            id="edit-scen-goal"
            rows={2}
            value={draft.goal}
            onChange={(e) => editDraft((prev) => ({ ...prev, goal: e.target.value }))}
            className="at-input mt-1.5 w-full px-3 py-2 text-sm"
          />
        </div>
      </div>

      <div
        className="rounded-[14px] border p-5"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)" }}
      >
        <div className="flex items-center justify-between gap-3">
          <h2 className="font-display text-sm font-semibold">
            Étapes du parcours ({draft.steps.length})
          </h2>
          <Button variant="secondary" size="xs" disabled={surfaces.length === 0} onClick={addStep}>
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Ajouter une étape</span>
          </Button>
        </div>

        {draft.steps.length === 0 ? (
          <p className="mt-4 text-xs" style={{ color: "var(--text-med)" }}>
            Ajoutez au moins une étape pour parcourir ce scénario en Walkthrough.
          </p>
        ) : (
          <ol className="mt-4 space-y-3">
            {draft.steps.map((step, index) => (
              <li
                key={index}
                className="space-y-3 rounded-[12px] border p-4"
                style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
              >
                <div className="flex items-center justify-between gap-2">
                  <Chip tone="brand" mono className="tabular-nums px-2 py-0 text-[10px]">
                    Étape {index + 1}
                  </Chip>
                  <div className="flex items-center gap-1">
                    <Button
                      variant="ghost"
                      size="xs"
                      disabled={index === 0}
                      aria-label={`Monter étape ${index + 1}`}
                      onClick={() => moveStep(index, -1)}
                    >
                      <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      disabled={index === draft.steps.length - 1}
                      aria-label={`Descendre étape ${index + 1}`}
                      onClick={() => moveStep(index, 1)}
                    >
                      <ArrowDown className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                    <Button
                      variant="ghost"
                      size="xs"
                      aria-label={`Supprimer étape ${index + 1}`}
                      onClick={() => removeStep(index)}
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    </Button>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-[1fr_11rem]">
                  <div>
                    <label htmlFor={`step-surface-${index}`} className="block text-[11px] font-medium">
                      Surface
                    </label>
                    <select
                      id={`step-surface-${index}`}
                      value={step.surface_id}
                      onChange={(e) => updateStep(index, { surface_id: e.target.value })}
                      className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
                    >
                      {surfaces.map((s) => (
                        <option key={s.id} value={s.id}>
                          {s.title}
                          {s.code_binding?.route_pattern ? ` (${s.code_binding.route_pattern})` : ""}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label htmlFor={`step-state-${index}`} className="block text-[11px] font-medium">
                      État visé
                    </label>
                    <select
                      id={`step-state-${index}`}
                      value={step.state}
                      onChange={(e) =>
                        updateStep(index, { state: e.target.value as SurfaceStateKey })
                      }
                      className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
                    >
                      {STATE_OPTIONS.map((opt) => (
                        <option key={opt.value} value={opt.value}>
                          {opt.label}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div>
                    <label htmlFor={`step-action-${index}`} className="block text-[11px] font-medium">
                      Action humaine
                    </label>
                    <input
                      id={`step-action-${index}`}
                      value={step.action}
                      onChange={(e) => updateStep(index, { action: e.target.value })}
                      placeholder="ex. Cliquer sur Nouveau devis"
                      className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
                    />
                  </div>
                  <div>
                    <label htmlFor={`step-outcome-${index}`} className="block text-[11px] font-medium">
                      Résultat attendu
                    </label>
                    <input
                      id={`step-outcome-${index}`}
                      value={step.expected_outcome}
                      onChange={(e) => updateStep(index, { expected_outcome: e.target.value })}
                      placeholder="ex. Tiroir d'édition ouvert"
                      className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
                    />
                  </div>
                </div>

                <div>
                  <label htmlFor={`step-friction-${index}`} className="block text-[11px] font-medium">
                    Note de friction (optionnel)
                  </label>
                  <input
                    id={`step-friction-${index}`}
                    value={step.friction_note ?? ""}
                    onChange={(e) =>
                      updateStep(index, {
                        friction_note: e.target.value ? e.target.value : undefined,
                      })
                    }
                    placeholder="ex. Le CTA est peu visible sur l'état vide"
                    className="at-input mt-1 w-full px-2.5 py-1.5 text-xs"
                  />
                </div>
              </li>
            ))}
          </ol>
        )}
      </div>
    </div>
  );
}
