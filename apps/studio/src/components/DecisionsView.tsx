import { useRef, useState } from "react";
import { AlertTriangle, Plus, RefreshCw } from "lucide-react";
import { generateUlidId, useStudioStore } from "../store/useStudioStore";

export function DecisionsView() {
  const decisions = useStudioStore((s) => s.decisions);
  const blastRadius = useStudioStore((s) => s.blastRadius);
  const createDecision = useStudioStore((s) => s.createDecision);
  const simulateBlastRadius = useStudioStore((s) => s.simulateBlastRadius);
  const clearBlastRadius = useStudioStore((s) => s.clearBlastRadius);
  const supersedeDecision = useStudioStore((s) => s.supersedeDecision);
  const setActiveTab = useStudioStore((s) => s.setActiveTab);

  const [activeId, setActiveId] = useState<string | null>(decisions[0]?.id ?? null);
  const createDialogRef = useRef<HTMLDialogElement>(null);
  const supersedeDialogRef = useRef<HTMLDialogElement>(null);

  const [code, setCode] = useState("");
  const [title, setTitle] = useState("");
  const [statement, setStatement] = useState("");
  const [rationale, setRationale] = useState("");

  const active = decisions.find((d) => d.id === activeId) ?? decisions[0] ?? null;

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
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <div
          className="flex items-center justify-between border-b px-4 py-3"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <h1 className="text-sm font-semibold">Décisions</h1>
          <button
            type="button"
            onClick={() => createDialogRef.current?.showModal()}
            className="inline-flex min-h-7 items-center gap-1 rounded-md border px-2 text-xs font-medium"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Nouvelle</span>
          </button>
        </div>

        <ul className="flex-1 overflow-y-auto p-2">
          {decisions.map((dec) => (
            <li key={dec.id}>
              <button
                type="button"
                onClick={() => {
                  setActiveId(dec.id);
                  clearBlastRadius();
                }}
                className="flex w-full flex-col gap-1 rounded-lg px-3 py-2 text-left"
                style={{
                  backgroundColor:
                    active?.id === dec.id ? "var(--bg-canvas)" : "transparent",
                }}
              >
                <div className="flex items-center justify-between">
                  <span className="font-mono-code text-[11px] font-medium">
                    {dec.code}
                  </span>
                  <span
                    className="text-[10px] font-medium"
                    style={{
                      color:
                        dec.status === "active"
                          ? "var(--accent-sage)"
                          : "var(--accent-muted)",
                    }}
                  >
                    {dec.status}
                  </span>
                </div>
                <span className="truncate text-xs font-medium">{dec.title}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>

      <div className="overflow-y-auto p-8">
        {active ? (
          <div className="mx-auto max-w-2xl space-y-6">
            <div className="flex items-start justify-between gap-4">
              <div>
                <p className="font-mono-code text-xs" style={{ color: "var(--text-secondary)" }}>
                  {active.code} · {active.rev_hash}
                </p>
                <h2 className="mt-1 text-xl font-semibold tracking-tight">{active.title}</h2>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void simulateBlastRadius(active.id)}
                  className="inline-flex min-h-8 items-center gap-1.5 rounded-md border px-3 text-xs font-medium"
                  style={{
                    borderColor: "var(--accent-amber)",
                    color: "var(--accent-amber)",
                  }}
                >
                  <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Simuler Blast Radius</span>
                </button>
                {active.status === "active" && (
                  <button
                    type="button"
                    onClick={() => supersedeDialogRef.current?.showModal()}
                    className="inline-flex min-h-8 items-center gap-1.5 rounded-md border px-3 text-xs font-medium"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
                    <span>Remplacer</span>
                  </button>
                )}
              </div>
            </div>

            <div
              className="rounded-xl border p-5"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
              }}
            >
              <h3 className="text-xs font-semibold" style={{ color: "var(--text-secondary)" }}>
                Énoncé
              </h3>
              <p className="mt-2 text-sm leading-relaxed">{active.statement}</p>

              {active.rationale && (
                <>
                  <h3
                    className="mt-5 text-xs font-semibold"
                    style={{ color: "var(--text-secondary)" }}
                  >
                    Justification
                  </h3>
                  <p className="mt-2 text-sm leading-relaxed">{active.rationale}</p>
                </>
              )}
            </div>

            {blastRadius && blastRadius.decision_id === active.id && (
              <div
                className="rounded-xl border p-5"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--accent-amber)",
                }}
              >
                <div className="flex items-center justify-between">
                  <h3 className="text-sm font-semibold" style={{ color: "var(--accent-amber)" }}>
                    Impact en cascade : {blastRadius.total} élément(s)
                  </h3>
                  <button
                    type="button"
                    onClick={() => setActiveTab("canvas")}
                    className="text-xs font-medium underline"
                  >
                    Voir sur le Canvas
                  </button>
                </div>
                {blastRadius.impacted.length === 0 ? (
                  <p className="mt-2 text-xs" style={{ color: "var(--text-secondary)" }}>
                    Aucun élément dépendant identifié.
                  </p>
                ) : (
                  <ul className="mt-3 space-y-1.5 text-xs">
                    {blastRadius.impacted.map((item) => (
                      <li key={item.id} className="flex items-center justify-between">
                        <span>{item.title}</span>
                        <span
                          className="font-mono-code"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          profondeur {item.depth}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            )}
          </div>
        ) : (
          <p className="text-sm" style={{ color: "var(--text-secondary)" }}>
            Aucune Décision enregistrée. Créez la première pour ancrer vos choix produit.
          </p>
        )}
      </div>

      <dialog ref={createDialogRef} aria-labelledby="new-decision-title">
        <form onSubmit={(e) => void handleCreate(e)} className="flex flex-col gap-4 p-6">
          <h1 id="new-decision-title" className="text-base font-semibold">
            Nouvelle Décision
          </h1>
          <div className="grid grid-cols-[7rem_1fr] gap-3">
            <div>
              <label htmlFor="dec-code" className="block text-xs font-medium">
                Code
              </label>
              <input
                id="dec-code"
                value={code}
                onChange={(e) => setCode(e.target.value)}
                placeholder="DEC-001"
                className="font-mono-code mt-1 w-full rounded-md border px-2.5 py-1.5 text-sm"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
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
                className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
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
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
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
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
          </div>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => createDialogRef.current?.close()}
              className="min-h-8 rounded-md border px-3 text-xs font-medium"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              Annuler
            </button>
            <button
              type="submit"
              className="min-h-8 rounded-md px-3.5 text-xs font-medium text-white"
              style={{ backgroundColor: "var(--accent-indigo)" }}
            >
              Enregistrer
            </button>
          </div>
        </form>
      </dialog>

      <dialog ref={supersedeDialogRef} aria-labelledby="supersede-title">
        <form onSubmit={(e) => void handleSupersede(e)} className="flex flex-col gap-4 p-6">
          <h1 id="supersede-title" className="text-base font-semibold">
            Remplacer {active?.code}
          </h1>
          <div className="grid grid-cols-[7rem_1fr] gap-3">
            <div>
              <label htmlFor="sup-code" className="block text-xs font-medium">
                Nouveau code
              </label>
              <input
                id="sup-code"
                value={code}
                onChange={(e) => setCode(e.target.value)}
                className="font-mono-code mt-1 w-full rounded-md border px-2.5 py-1.5 text-sm"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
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
                className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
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
              className="mt-1 w-full rounded-md border px-3 py-1.5 text-sm"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
          </div>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => supersedeDialogRef.current?.close()}
              className="min-h-8 rounded-md border px-3 text-xs font-medium"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              Annuler
            </button>
            <button
              type="submit"
              className="min-h-8 rounded-md px-3.5 text-xs font-medium text-white"
              style={{ backgroundColor: "var(--accent-amber)" }}
            >
              Remplacer la Décision
            </button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
