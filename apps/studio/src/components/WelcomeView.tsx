import { useState } from "react";
import {
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Compass,
  ScanSearch,
  Sparkles,
} from "lucide-react";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { Button, Chip, FeatureIcon, InfoNote } from "./ui";

const GRILL_STEPS = [
  {
    key: "promise",
    label: "Promesse produit",
    hint: "Quel problème concret le produit résout-il en une phrase ?",
  },
  {
    key: "user",
    label: "Utilisateur principal",
    hint: "Qui ouvre cet écran en premier au quotidien ?",
  },
  {
    key: "surface",
    label: "Premier écran clé",
    hint: "Nom de la première Surface à cartographier (ex. Liste des devis).",
  },
  {
    key: "edge",
    label: "État limite critique",
    hint: "Que doit voir l'utilisateur si les données sont vides ou en erreur ?",
  },
  {
    key: "rule",
    label: "Règle fondatrice",
    hint: "Une décision non négociable pour garder le produit cohérent.",
  },
] as const;

export function WelcomeView() {
  const createDecision = useStudioStore((s) => s.createDecision);
  const createPersona = useStudioStore((s) => s.createPersona);
  const createSurface = useStudioStore((s) => s.createSurface);
  const updateNodePosition = useStudioStore((s) => s.updateNodePosition);
  const runScan = useStudioStore((s) => s.runScan);
  const lastScanResult = useStudioStore((s) => s.lastScanResult);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);
  const setToast = useStudioStore((s) => s.setToast);

  const [step, setStep] = useState(0);
  const [answers, setAnswers] = useState<Record<string, string>>({
    promise: "",
    user: "",
    surface: "",
    edge: "",
    rule: "",
  });
  const [submitting, setSubmitting] = useState(false);
  const [generatingStarter, setGeneratingStarter] = useState(false);

  const current = GRILL_STEPS[step];

  async function handleGenerateStarterFlow() {
    setGeneratingStarter(true);
    try {
      const now = new Date().toISOString();
      const decision = await createDecision({
        id: generateUlidId("dec"),
        code: "DEC-001",
        title: answers.promise.trim() || "Parcours initial en 3 étapes",
        status: "active",
        statement:
          answers.rule.trim() ||
          answers.promise.trim() ||
          "Guider l'utilisateur de l'entrée vers la liste puis le détail.",
        rationale:
          "Généré depuis l'onboarding Day-0 (3 écrans reliés gauche → droite).",
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });

      const entryId = generateUlidId("surf");
      const listId = generateUlidId("surf");
      const detailId = generateUlidId("surf");
      const validated = { [decision.id]: decision.rev_hash };

      const baseStates = {
        normal: "draft" as const,
        empty: "missing" as const,
        loading: "missing" as const,
        error: "missing" as const,
        unauthorized: "missing" as const,
      };

      const detail = await createSurface({
        id: detailId,
        title: "Détail",
        summary: "Vue détaillée d'un élément sélectionné depuis la liste.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      const list = await createSurface({
        id: listId,
        title: "Liste",
        summary: "Vue principale listant les éléments à parcourir et filtrer.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [
          {
            target_id: detail.id,
            kind: "navigation",
            trigger: "Ouvrir un élément",
            from_state: "normal",
            to_state: "normal",
            preserves_context: false,
          },
        ],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      const entry = await createSurface({
        id: entryId,
        title: "Entrée",
        summary:
          answers.promise.trim() ||
          "Point d'entrée guidant l'utilisateur vers la liste principale.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        zone: "parcours-initial",
        external_entry: true,
        object_refs: [],
        direct_object_refs: [],
        states: baseStates,
        edges: [
          {
            target_id: list.id,
            kind: "navigation",
            trigger: "Accéder à la liste",
            from_state: "normal",
            to_state: "normal",
            preserves_context: false,
          },
        ],
        validated_refs: validated,
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });

      await createPersona({
        id: generateUlidId("pers"),
        name: answers.user.trim() || "Utilisateur principal",
        role: "Membre",
        plan: "Standard",
        context: "Parcours quotidien depuis l'écran d'entrée jusqu'au détail.",
        frequency: "daily",
        tech_comfort: "medium",
        error_cost: "medium",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        surface_access: {
          [entry.id]: "allowed",
          [list.id]: "allowed",
          [detail.id]: "allowed",
        },
        validated_refs: validated,
      });

      await updateNodePosition(entry.id, 80, 140);
      await updateNodePosition(list.id, 440, 140);
      await updateNodePosition(detail.id, 800, 140);

      setToast("Parcours initial généré (DEC-001, 1 persona, 3 écrans reliés).");
      setActiveTab("canvas");
    } finally {
      setGeneratingStarter(false);
    }
  }

  async function handleFinishGrill(e: React.FormEvent) {
    e.preventDefault();
    if (step < GRILL_STEPS.length - 1) {
      setStep(step + 1);
      return;
    }
    setSubmitting(true);
    try {
      const now = new Date().toISOString();
      const decision = await createDecision({
        id: generateUlidId("dec"),
        code: "DEC-001",
        title: answers.promise.trim() || "Décision fondatrice",
        status: "active",
        statement:
          answers.rule.trim() || answers.promise.trim() || "Garder le flux calme et lisible.",
        rationale: answers.user.trim()
          ? `Conçu pour ${answers.user.trim()}. État limite clé : ${answers.edge.trim() || "à préciser"}.`
          : "Issu du cadrage initial 5 cartes.",
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });

      await createSurface({
        id: generateUlidId("surf"),
        title: answers.surface.trim() || "Écran principal",
        summary: answers.promise.trim() || "Première Surface créée depuis le Grill initial.",
        kind: "page",
        fidelity: "intention",
        status: "ghost",
        external_entry: false,
        object_refs: [],
        direct_object_refs: [],
        states: {
          normal: "draft",
          empty: answers.edge.trim() ? "draft" : "missing",
          loading: "missing",
          error: "missing",
          unauthorized: "missing",
        },
        edges: [],
        validated_refs: { [decision.id]: decision.rev_hash },
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
      });
      setActiveTab("canvas");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <div className="mx-auto flex max-w-5xl flex-col gap-8 px-6 py-12">
      <div className="max-w-2xl">
        <Chip tone="brand" dot>
          Studio Local · Vérité Produit
        </Chip>
        <h1 className="font-display text-balance mt-3 text-[32px] font-semibold leading-[40px] tracking-[-0.5px]">
          Démarrer votre carte produit
        </h1>
        <p
          className="text-pretty mt-2.5 text-sm leading-relaxed"
          style={{ color: "var(--text-med)" }}
        >
          Deux points d&apos;entrée calmes : cadrer une feuille blanche en cinq réponses ou
          scanner un dépôt Next.js existant en lecture seule.
        </p>
      </div>

      <div className="grid gap-6 md:grid-cols-2">
        <section className="at-card flex flex-col rounded-[20px] p-7">
          <div className="flex items-start gap-3.5">
            <FeatureIcon tone="brand">
              <Compass className="h-5 w-5" />
            </FeatureIcon>
            <div>
              <h2 className="font-display text-base font-semibold tracking-[-0.01em]">
                Feuille blanche — Grill 5 cartes
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
                Déterministe, local et sans appel IA.
              </p>
            </div>
          </div>

          <div className="mt-5 flex items-center gap-2" aria-label="Progression du Grill">
            <div className="flex flex-1 gap-1.5">
              {GRILL_STEPS.map((gs, idx) => {
                const active = idx === step;
                const done = idx < step || answers[gs.key].trim().length > 0;
                return (
                  <button
                    key={gs.key}
                    type="button"
                    onClick={() => setStep(idx)}
                    aria-label={`Aller à l'étape ${idx + 1} : ${gs.label}`}
                    aria-current={active ? "step" : undefined}
                    className="h-2 flex-1 rounded-full transition-colors"
                    style={{
                      backgroundColor: active
                        ? "var(--p-brand-500)"
                        : done
                          ? "var(--brand-border)"
                          : "var(--surface-s3)",
                    }}
                  />
                );
              })}
            </div>
            <span
              className="tabular-nums font-mono-code text-[11px] font-medium"
              style={{ color: "var(--text-med)" }}
            >
              {step + 1}/5
            </span>
          </div>

          <form
            onSubmit={(e) => void handleFinishGrill(e)}
            className="mt-5 flex flex-1 flex-col gap-4"
          >
            <div>
              <label
                htmlFor={`grill-${current.key}`}
                className="block text-sm font-semibold"
                style={{ color: "var(--text-high)" }}
              >
                {step + 1}/5 — {current.label}
              </label>
              <p
                id={`grill-hint-${current.key}`}
                className="text-pretty mt-1 text-xs leading-relaxed"
                style={{ color: "var(--text-med)" }}
              >
                {current.hint}
              </p>
              <textarea
                id={`grill-${current.key}`}
                aria-describedby={`grill-hint-${current.key}`}
                rows={4}
                value={answers[current.key]}
                onChange={(e) =>
                  setAnswers((prev) => ({ ...prev, [current.key]: e.target.value }))
                }
                placeholder="Votre réponse concise..."
                className="at-input mt-3 w-full px-3.5 py-2.5 text-sm leading-relaxed"
              />
            </div>

            <div className="mt-auto flex items-center justify-between pt-2">
              <Button
                variant="secondary"
                size="sm"
                disabled={step === 0}
                onClick={() => setStep((s) => Math.max(0, s - 1))}
              >
                <ArrowLeft className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Précédent</span>
              </Button>
              <Button type="submit" variant="primary" size="sm" disabled={submitting}>
                <span>
                  {step === GRILL_STEPS.length - 1
                    ? submitting
                      ? "Création..."
                      : "Créer DEC-001 et la Surface"
                    : "Carte suivante"}
                </span>
                {step < GRILL_STEPS.length - 1 && (
                  <ArrowRight className="h-3.5 w-3.5" aria-hidden="true" />
                )}
              </Button>
            </div>
          </form>
        </section>

        <section className="at-card flex flex-col rounded-[20px] p-7">
          <div className="flex items-start gap-3.5">
            <FeatureIcon tone="success">
              <ScanSearch className="h-5 w-5" />
            </FeatureIcon>
            <div>
              <h2 className="font-display text-base font-semibold tracking-[-0.01em]">
                Scanner un projet Next.js
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
                Découverte statique de l&apos;architecture existante.
              </p>
            </div>
          </div>

          <div className="mt-5 flex flex-wrap gap-1.5">
            <Chip tone="neutral">App Router</Chip>
            <Chip tone="neutral">AST lecture seule</Chip>
            <Chip tone="success">Zéro exécution</Chip>
          </div>

          <p
            className="text-pretty mt-4 text-xs leading-relaxed"
            style={{ color: "var(--text-med)" }}
          >
            Analyse statique en lecture seule (routes,{" "}
            <code className="font-mono-code">loading.tsx</code>,{" "}
            <code className="font-mono-code">error.tsx</code>, liens{" "}
            <code className="font-mono-code">&lt;Link&gt;</code> et{" "}
            <code className="font-mono-code">router.push</code>). Aucun script n&apos;est
            exécuté.
          </p>

          <div className="mt-6 flex flex-1 flex-col gap-4">
            <Button
              variant="success"
              size="md"
              onClick={() => void runScan()}
              className="self-start"
            >
              <ScanSearch className="h-4 w-4" aria-hidden="true" />
              <span>Lancer le scan (lecture seule)</span>
            </Button>

            {lastScanResult && (
              <InfoNote
                tone="success"
                icon={<CheckCircle2 className="h-4 w-4" />}
                title={
                  <span className="tabular-nums">
                    {lastScanResult.scan.surfaces.length} route(s) détectée(s)
                  </span>
                }
              >
                <p className="tabular-nums text-xs" style={{ color: "var(--text-med)" }}>
                  {lastScanResult.scan.scanned_files} fichier(s) analysé(s),{" "}
                  {lastScanResult.scan.warnings.length} avertissement(s).
                </p>
                <p className="mt-2 text-xs" style={{ color: "var(--text-med)" }}>
                  Exécutez la commande suivante pour écrire les fiches dans{" "}
                  <code className="font-mono-code">.routeloom/surfaces/</code> :
                </p>
                <pre
                  className="font-mono-code mt-1.5 overflow-x-auto rounded-[8px] border px-3 py-2 text-[11px]"
                  style={{
                    backgroundColor: "var(--surface-s0)",
                    borderColor: "var(--outline-med)",
                    color: "var(--text-high)",
                  }}
                >
                  routeloom scan --apply
                </pre>
              </InfoNote>
            )}
          </div>
        </section>
      </div>

      <section
        className="at-card flex flex-wrap items-center justify-between gap-4 rounded-[16px] p-5"
        aria-label="Parcours initial rapide"
      >
        <div className="min-w-0 space-y-1">
          <div className="flex items-center gap-2">
            <Sparkles className="h-4 w-4 shrink-0" style={{ color: "var(--brand-text)" }} aria-hidden="true" />
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
              Démarrage instantané Day-0
            </h2>
          </div>
          <p className="text-xs" style={{ color: "var(--text-med)" }}>
            Crée <code className="font-mono-code">DEC-001</code>, 1 persona et 3 écrans reliés (
            <span className="font-medium">Entrée → Liste → Détail</span>) disposés de gauche à
            droite sur le Canvas.
          </p>
        </div>
        <Button
          variant="secondary"
          size="sm"
          disabled={generatingStarter || submitting}
          onClick={() => void handleGenerateStarterFlow()}
        >
          <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
          <span>
            {generatingStarter
              ? "Génération..."
              : "Générer un parcours initial (3 écrans reliés)"}
          </span>
        </Button>
      </section>
    </div>
  );
}
