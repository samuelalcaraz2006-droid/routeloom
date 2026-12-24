import { useMemo, useRef, useState } from "react";
import { AlertTriangle, Plus, RefreshCw, X } from "lucide-react";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote, InlineMarkdown, type Tone } from "./ui";

function decisionStatusTone(status: string): Tone {
  switch (status) {
    case "active":
      return "success";
    case "superseded":
      return "neutral";
    case "draft":
      return "info";
    default:
      return "neutral";
  }
}

export function DecisionsView() {
  const decisions = useStudioStore((s) => s.decisions);
  const blastRadius = useStudioStore((s) => s.blastRadius);
  const createDecision = useStudioStore((s) => s.createDecision);
  const simulateBlastRadius = useStudioStore((s) => s.simulateBlastRadius);
  const clearBlastRadius = useStudioStore((s) => s.clearBlastRadius);
  const supersedeDecision = useStudioStore((s) => s.supersedeDecision);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const sortedDecisions = useMemo(
    () =>
      [...decisions].sort((a, b) =>
        a.code.localeCompare(b.code, undefined, { numeric: true, sensitivity: "base" }),
      ),
    [decisions],
  );

  const [activeId, setActiveId] = useState<string | null>(sortedDecisions[0]?.id ?? null);
  const createDialogRef = useRef<HTMLDialogElement>(null);
  const supersedeDialogRef = useRef<HTMLDialogElement>(null);

  const [code, setCode] = useState("");
  const [title, setTitle] = useState("");
  const [statement, setStatement] = useState("");
  const [rationale, setRationale] = useState("");

  const active =
    sortedDecisions.find((d) => d.id === activeId) ?? sortedDecisions[0] ?? null;

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    const now = new Date().toISOString();
    const created = await createDecision({
      id: generateUlidId("dec"),
      code: code.trim() || `DEC-${String(decisions.length + 1).padStart(3, "0")}`,
      title: title.trim(),
      status: "active",
      statement: statement.trim(),
      rationale: rationale.trim(),
      alternatives_rejected: [],
      depends_on: [],
      origin: "human",
      reviewed_by: "human",
      created_at: now,
      updated_at: now,
      rev_hash: "00000000",
      validated_refs: {},
    });
    setActiveId(created.id);
    setCode("");
    setTitle("");
    setStatement("");
    setRationale("");
    createDialogRef.current?.close();
  }

  async function handleSupersede(e: React.FormEvent) {
    e.preventDefault();
    if (!active) {
      return;
    }
    await supersedeDecision(active.id, {
      code: code.trim() || `DEC-${String(decisions.length + 1).padStart(3, "0")}`,
      title: title.trim(),
      statement: statement.trim(),
      rationale: rationale.trim(),
      alternatives_rejected: [],
      depends_on: [],
    });
    setCode("");
    setTitle("");
    setStatement("");
    setRationale("");
    supersedeDialogRef.current?.close();
  }

  return (
    <div className="grid h-full grid-cols-1 md:grid-cols-[20rem_1fr]">
      <div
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
            <h1 className="font-display text-sm font-semibold">Décisions</h1>
            <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">
              {decisions.length}
            </Chip>
          </div>
          <Button
            variant="primary"
            size="xs"
            onClick={() => createDialogRef.current?.showModal()}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Nouvelle</span>
          </Button>
        </div>

        <ul className="flex-1 space-y-1 overflow-y-auto p-2.5">
          {sortedDecisions.map((dec) => {
            const isActive = active?.id === dec.id;
            return (
              <li key={dec.id}>
                <button
                  type="button"
                  onClick={() => {
                    setActiveId(dec.id);
                    clearBlastRadius();
                  }}
                  className="flex w-full flex-col gap-1.5 rounded-[10px] border px-3 py-2.5 text-left transition-colors"
                  style={{
                    backgroundColor: isActive ? "var(--brand-tint)" : "transparent",
                    borderColor: isActive ? "var(--brand-border)" : "transparent",
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <Chip tone={isActive ? "brand" : "neutral"} mono className="px-1.5 py-0 text-[10px]">
                      {dec.code}
                    </Chip>
                    <Chip
                      tone={decisionStatusTone(dec.status)}
                      dot
                      className="px-1.5 py-0 text-[10px]"
                    >
                      {dec.status}
                    </Chip>
                  </div>
                  <span
                    className="truncate text-xs font-medium"
                    style={{ color: "var(--text-high)" }}
                  >
                    {dec.title}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>

      <div className="overflow-y-auto p-8" style={{ backgroundColor: "var(--surface-s1)" }}>
        {active ? (
          <div className="mx-auto max-w-2xl space-y-6">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div>
                <div className="flex items-center gap-2">
                  <Chip tone="brand" mono>
                    {active.code}
                  </Chip>
                  <Chip tone="neutral" mono>
                    {active.rev_hash}
                  </Chip>
                  <Chip tone={decisionStatusTone(active.status)} dot>
                    {active.status}
                  </Chip>
                </div>
                <h2 className="font-display text-balance mt-3 text-[25px] font-semibold leading-[32px] tracking-[-0.5px]">
                  {active.title}
                </h2>
              </div>
              <div className="flex items-center gap-2">
                <Button
                  variant="warning"
                  size="sm"
                  onClick={() => void simulateBlastRadius(active.id)}
                >
                  <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Simuler Blast Radius</span>
                </Button>
                {active.status === "active" && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => supersedeDialogRef.current?.showModal()}
                  >
                    <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Remplacer</span>
                  </Button>
                )}
              </div>
            </div>

            <div className="at-card p-6">
              <h3
                className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                style={{ color: "var(--text-low)" }}
              >
                Énoncé
              </h3>
              <p
                className="text-pretty mt-2 text-sm leading-relaxed"
                style={{ color: "var(--text-high)" }}
              >
                <InlineMarkdown text={active.statement} />
              </p>

              {active.rationale && (
                <>
                  <div
                    className="my-5 h-px"
                    style={{ backgroundColor: "var(--outline-low)" }}
                    aria-hidden="true"
                  />
                  <h3
                    className="text-[11px] font-semibold uppercase tracking-[0.06em]"
                    style={{ color: "var(--text-low)" }}
                  >
                    Justification
                  </h3>
                  <p
                    className="text-pretty mt-2 text-sm leading-relaxed"
                    style={{ color: "var(--text-med)" }}
                  >
                    <InlineMarkdown text={active.rationale} />
                  </p>
                </>
              )}
            </div>

            {blastRadius && blastRadius.decision_id === active.id && (
              <InfoNote
                tone="warning"
                icon={<AlertTriangle className="h-4 w-4" />}
                title={
                  <span className="tabular-nums">
                    Impact en cascade : {blastRadius.total} élément(s)
                  </span>
                }
                action={
                  <Button variant="secondary" size="xs" onClick={() => setActiveTab("canvas")}>
                    Voir sur le Canvas
                  </Button>
                }
              >
                {blastRadius.impacted.length === 0 ? (
                  <p className="text-xs" style={{ color: "var(--text-med)" }}>
                    Aucun élément dépendant identifié.
                  </p>
                ) : (
                  <ul className="space-y-1.5 text-xs">
                    {blastRadius.impacted.map((item) => (
                      <li
                        key={item.id}
                        className="flex items-center justify-between rounded-[8px] border px-3 py-2"
                        style={{
                          backgroundColor: "var(--surface-s0)",
                          borderColor: "var(--outline-low)",
                        }}
                      >
                        <span className="font-medium">{item.title}</span>
                        <Chip tone="warning" mono className="tabular-nums px-1.5 py-0 text-[10px]">
                          profondeur {item.depth}
                        </Chip>
                      </li>
                    ))}
                  </ul>
                )}
              </InfoNote>
            )}
          </div>
        ) : (
          <div className="mx-auto max-w-md pt-12">
            <InfoNote
              tone="info"
              title="Aucune Décision enregistrée"
              action={
                <Button
                  variant="primary"
                  size="xs"
                  onClick={() => createDialogRef.current?.showModal()}
                >
                  Créer
                </Button>
              }
            >
              <p className="text-xs" style={{ color: "var(--text-med)" }}>
                Créez la première Décision pour ancrer vos choix produit.
              </p>
            </InfoNote>
          </div>
        )}
      </div>

      <dialog ref={createDialogRef} aria-labelledby="new-decision-title">
        <form onSubmit={(e) => void handleCreate(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <h1 id="new-decision-title" className="font-display text-lg font-semibold">
              Nouvelle Décision
            </h1>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => createDialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>
          <div className="grid grid-cols-[7.5rem_1fr] gap-3">
            <div>
              <label htmlFor="dec-code" className="block text-xs font-medium">
                Code
              </label>
              <input
                id="dec-code"
                value={code}
                onChange={(e) => setCode(e.target.value)}
                placeholder="DEC-001"
                className="at-input font-mono-code mt-1.5 w-full px-2.5 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="dec-title" className="block text-xs font-medium">
                Titre
              </label>
              <input
                id="dec-title"
                required
                autoFocus
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>
          <div>
            <label htmlFor="dec-stmt" className="block text-xs font-medium">
              Énoncé
            </label>
            <textarea
              id="dec-stmt"
              required
              rows={3}
              value={statement}
              onChange={(e) => setStatement(e.target.value)}
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
          </div>
          <div>
            <label htmlFor="dec-rat" className="block text-xs font-medium">
              Justification
            </label>
            <textarea
              id="dec-rat"
              rows={2}
              value={rationale}
              onChange={(e) => setRationale(e.target.value)}
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
          </div>
          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button variant="secondary" size="sm" onClick={() => createDialogRef.current?.close()}>
              Annuler
            </Button>
            <Button type="submit" variant="primary" size="sm">
              Enregistrer
            </Button>
          </div>
        </form>
      </dialog>

      <dialog ref={supersedeDialogRef} aria-labelledby="supersede-title">
        <form onSubmit={(e) => void handleSupersede(e)} className="flex flex-col gap-5 p-6">
          <div className="flex items-start justify-between gap-4">
            <h1 id="supersede-title" className="font-display text-lg font-semibold">
              Remplacer {active?.code}
            </h1>
            <Button
              variant="ghost"
              size="xs"
              aria-label="Fermer"
              onClick={() => supersedeDialogRef.current?.close()}
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>
          <div className="grid grid-cols-[7.5rem_1fr] gap-3">
            <div>
              <label htmlFor="sup-code" className="block text-xs font-medium">
                Nouveau code
              </label>
              <input
                id="sup-code"
                value={code}
                onChange={(e) => setCode(e.target.value)}
                className="at-input font-mono-code mt-1.5 w-full px-2.5 py-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="sup-title" className="block text-xs font-medium">
                Titre
              </label>
              <input
                id="sup-title"
                required
                autoFocus
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                className="at-input mt-1.5 w-full px-3 py-2 text-sm"
              />
            </div>
          </div>
          <div>
            <label htmlFor="sup-stmt" className="block text-xs font-medium">
              Nouvel énoncé
            </label>
            <textarea
              id="sup-stmt"
              required
              rows={3}
              value={statement}
              onChange={(e) => setStatement(e.target.value)}
              className="at-input mt-1.5 w-full px-3 py-2 text-sm"
            />
          </div>
          <div
            className="flex justify-end gap-2 border-t pt-4"
            style={{ borderColor: "var(--outline-low)" }}
          >
            <Button
              variant="secondary"
              size="sm"
              onClick={() => supersedeDialogRef.current?.close()}
            >
              Annuler
            </Button>
            <Button type="submit" variant="warning" size="sm">
              Remplacer la Décision
            </Button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
