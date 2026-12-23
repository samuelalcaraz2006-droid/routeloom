import { useState } from "react";
import { Compass, ScanSearch } from "lucide-react";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";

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
  const createSurface = useStudioStore((s) => s.createSurface);
  const runScan = useStudioStore((s) => s.runScan);
  const lastScanResult = useStudioStore((s) => s.lastScanResult);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const [step, setStep] = useState(0);
  const [answers, setAnswers] = useState<Record<string, string>>({
    promise: "",
    user: "",
    surface: "",
    edge: "",
    rule: "",
  });
  const [submitting, setSubmitting] = useState(false);

  const current = GRILL_STEPS[step];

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
        statement: answers.rule.trim() || answers.promise.trim() || "Garder le flux calme et lisible.",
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
    <div className="mx-auto flex max-w-4xl flex-col gap-6 px-6 py-12">
      <div className="max-w-xl">
        <h1 className="text-2xl font-semibold tracking-tight">
          Démarrer votre carte produit
        </h1>
        <p className="mt-2 text-sm leading-relaxed" style={{ color: "var(--text-secondary)" }}>
          Deux points d&apos;entrée calmes : cadrer une feuille blanche en cinq réponses
          ou scanner un dépôt Next.js existant en lecture seule.
        </p>
      </div>

      <div className="grid gap-5 md:grid-cols-2">
        <section
          className="flex flex-col rounded-xl border p-6"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2">
            <Compass className="h-4 w-4" style={{ color: "var(--accent-indigo)" }} aria-hidden="true" />
            <h2 className="text-base font-medium">Feuille blanche — Grill 5 cartes</h2>
          </div>
          <p className="mt-1 text-xs" style={{ color: "var(--text-secondary)" }}>
            Déterministe, local et sans appel IA.
          </p>

          <form onSubmit={(e) => void handleFinishGrill(e)} className="mt-5 flex flex-1 flex-col gap-4">
            <div>
              <label htmlFor={`grill-${current.key}`} className="block text-sm font-medium">
                {step + 1}/5 — {current.label}
              </label>
              <p
                id={`grill-hint-${current.key}`}
                className="mt-1 text-xs"
                style={{ color: "var(--text-secondary)" }}
              >
                {current.hint}
              </p>
              <textarea
                id={`grill-${current.key}`}
                aria-describedby={`grill-hint-${current.key}`}
                rows={3}
                value={answers[current.key]}
                onChange={(e) =>
                  setAnswers((prev) => ({ ...prev, [current.key]: e.target.value }))
                }
                className="mt-2 w-full rounded-lg border px-3 py-2 text-sm"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-primary)",
                }}
              />
            </div>

            <div className="mt-auto flex items-center justify-between pt-2">
              <button
                type="button"
                disabled={step === 0}
                onClick={() => setStep((s) => Math.max(0, s - 1))}
                className="min-h-8 rounded-md border px-3 text-xs font-medium disabled:opacity-40"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                Précédent
              </button>
              <button
                type="submit"
                disabled={submitting}
                className="min-h-8 rounded-md px-3.5 text-xs font-medium text-white disabled:opacity-50"
                style={{ backgroundColor: "var(--accent-indigo)" }}
              >
                {step === GRILL_STEPS.length - 1
                  ? submitting
                    ? "Création..."
                    : "Créer DEC-001 et la Surface"
                  : "Carte suivante"}
              </button>
            </div>
          </form>
        </section>

        <section
          className="flex flex-col rounded-xl border p-6"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
          }}
        >
          <div className="flex items-center gap-2">
            <ScanSearch className="h-4 w-4" style={{ color: "var(--accent-sage)" }} aria-hidden="true" />
            <h2 className="text-base font-medium">Scanner un projet Next.js</h2>
          </div>
          <p className="mt-1 text-xs leading-relaxed" style={{ color: "var(--text-secondary)" }}>
            Analyse statique en lecture seule (App Router, `loading.tsx`, `error.tsx`,
            liens `&lt;Link&gt;` et `router.push`). Aucun script exécuté.
          </p>

          <div className="mt-5 flex flex-col gap-3">
            <button
              type="button"
              onClick={() => void runScan()}
              className="min-h-9 self-start rounded-md border px-4 text-xs font-medium"
              style={{
                borderColor: "var(--accent-sage)",
                color: "var(--accent-sage)",
              }}
            >
              Lancer le scan (lecture seule)
            </button>

            {lastScanResult && (
              <div
                className="rounded-lg border p-3 text-xs"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                <p className="font-medium">
                  {lastScanResult.scan.surfaces.length} route(s) détectée(s)
                </p>
                <p className="mt-1" style={{ color: "var(--text-secondary)" }}>
                  {lastScanResult.scan.scanned_files} fichier(s) analysé(s),{" "}
                  {lastScanResult.scan.warnings.length} avertissement(s).
                </p>
                <p className="mt-1" style={{ color: "var(--text-secondary)" }}>
                  Exécutez <span className="font-mono-code">routeloom scan --apply</span> pour
                  écrire les fiches dans `.routeloom/surfaces/`.
                </p>
              </div>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
