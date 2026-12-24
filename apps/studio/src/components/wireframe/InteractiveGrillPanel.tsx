import { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, ChevronDown, ChevronRight, FileText, Gavel, LayoutGrid, Scale, Sparkles } from "lucide-react";
import { api } from "../../api/client";
import type { PageGrillQuestion, PageIaBlueprint, PageObjectRole, Surface, WireframeBlock } from "../../generated";
import { generateUlidId, useStudioStore } from "../../store/useStudioStore";
import { Button, Chip, InfoNote, type Tone } from "../ui";

const RANKED_OBJECTS_LIMIT = 15;
const OBJECT_ROLE_META: Record<PageObjectRole, { label: string; tone: Tone }> = {
  pivot: { label: "Pivot", tone: "brand" },
  satellite: { label: "Satellite", tone: "neutral" },
  technical: { label: "Technique", tone: "warning" },
};

function nextSequentialCode(prefix: "DEC" | "RM", existingCodes: string[]): string {
  const re = new RegExp(`^${prefix}-(\\d+)$`, "i");
  let max = 0;
  for (const code of existingCodes) {
    const m = re.exec(code.trim());
    if (m) max = Math.max(max, Number.parseInt(m[1], 10));
  }
  return `${prefix}-${String(max + 1).padStart(3, "0")}`;
}

function summarizeLabel(text: string, maxLen = 48): string {
  const clean = text.trim().replace(/\s+/g, " ");
  return clean.length <= maxLen ? clean : `${clean.slice(0, maxLen - 1).trimEnd()}…`;
}

export interface InteractiveGrillPanelProps {
  surface: Surface;
  blueprint: PageIaBlueprint;
  open: boolean;
  onToggleOpen: () => void;
  onAddP2Block: (block: WireframeBlock) => void;
}

export function InteractiveGrillPanel({ surface, blueprint, open, onToggleOpen, onAddP2Block }: InteractiveGrillPanelProps) {
  const decisions = useStudioStore((s) => s.decisions);
  const rules = useStudioStore((s) => s.rules);
  const createDecision = useStudioStore((s) => s.createDecision);
  const createRule = useStudioStore((s) => s.createRule);
  const updateSurface = useStudioStore((s) => s.updateSurface);

  const [directOnlyObjects, setDirectOnlyObjects] = useState(true);
  const [showAllRankedObjects, setShowAllRankedObjects] = useState(false);
  const [answers, setAnswers] = useState<Record<string, string>>({});
  const [busyKey, setBusyKey] = useState<string | null>(null);
  const [confirmations, setConfirmations] = useState<Record<string, string>>({});
  const [aiQuestions, setAiQuestions] = useState<PageGrillQuestion[]>([]);
  const [aiSource, setAiSource] = useState<string | null>(null);
  const [aiProvider, setAiProvider] = useState<string | null>(null);
  const [aiNote, setAiNote] = useState<string | null>(null);
  const [loadingAiGrill, setLoadingAiGrill] = useState(false);

  useEffect(() => {
    setShowAllRankedObjects(false);
    setAnswers({});
    setConfirmations({});
    setAiQuestions([]);
    setAiSource(null);
    setAiProvider(null);
    setAiNote(null);
  }, [surface.id]);

  const mergedQuestions = useMemo(() => {
    const seen = new Set<string>();
    const out: PageGrillQuestion[] = [];
    for (const q of [...blueprint.grill_questions, ...aiQuestions]) {
      const key = q.question.trim().toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(q);
      }
    }
    return out;
  }, [blueprint.grill_questions, aiQuestions]);

  async function handleRunAiGrill() {
    setLoadingAiGrill(true);
    setAiNote(null);
    try {
      const res = await api.runAiGrill(surface.id);
      setAiQuestions(res.questions ?? []);
      setAiSource(res.source);
      setAiProvider(res.provider);
      setAiNote(res.note ?? null);
    } catch (err) {
      setAiNote(err instanceof Error ? err.message : "Approfondissement BYO-AI indisponible.");
    } finally {
      setLoadingAiGrill(false);
    }
  }

  const confirm = (qId: string, msg: string) => setConfirmations((prev) => ({ ...prev, [qId]: msg }));

  async function handleSaveDecision(qId: string, question: string, category: string) {
    const answer = (answers[qId] ?? "").trim();
    if (!answer) return;
    setBusyKey(`${qId}:decision`);
    try {
      const now = new Date().toISOString();
      const created = await createDecision({
        id: generateUlidId("dec"),
        code: nextSequentialCode("DEC", decisions.map((d) => d.code)),
        title: summarizeLabel(question, 72),
        status: "active",
        statement: answer,
        rationale: `Arbitrage Grill-me (${category}) sur « ${surface.title} » : ${question}`,
        alternatives_rejected: [],
        depends_on: [],
        origin: "human",
        reviewed_by: "human",
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });
      await updateSurface({
        ...surface,
        validated_refs: { ...surface.validated_refs, [created.id]: created.rev_hash },
      });
      confirm(qId, `Décision ${created.code} créée & liée`);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleCreateRule(qId: string, question: string) {
    const answer = (answers[qId] ?? "").trim();
    if (!answer) return;
    setBusyKey(`${qId}:rule`);
    try {
      const now = new Date().toISOString();
      const created = await createRule({
        id: generateUlidId("rm"),
        code: nextSequentialCode("RM", rules.map((r) => r.code)),
        title: summarizeLabel(question, 72),
        statement: answer,
        severity: "should",
        surface_ids: [surface.id],
        created_at: now,
        updated_at: now,
        rev_hash: "00000000",
        validated_refs: {},
      });
      confirm(qId, `Règle ${created.code} créée`);
    } finally {
      setBusyKey(null);
    }
  }

  async function handleUpdateIntent(qId: string) {
    const answer = (answers[qId] ?? "").trim();
    if (!answer) return;
    setBusyKey(`${qId}:intent`);
    try {
      const cur = surface.summary.trim();
      const summary = cur ? (cur.includes(answer) ? cur : `${cur}\n\n${answer}`) : answer;
      await updateSurface({ ...surface, summary });
      confirm(qId, "Intention mise à jour");
    } finally {
      setBusyKey(null);
    }
  }

  function handleAddBlockP2(qId: string) {
    const answer = (answers[qId] ?? "").trim();
    if (!answer) return;
    onAddP2Block({
      block_type: "detail_panel",
      label: summarizeLabel(answer, 44),
      intent: answer,
      priority: "P2",
      placement: "main",
      graph_refs: [],
      hidden_for_personas: [],
    });
    confirm(qId, "Bloc P2 ajouté (non enregistré)");
  }

  const directCount = blueprint.ranked_objects.filter((o) => o.is_direct).length;
  const hasInherited = directCount < blueprint.ranked_objects.length;
  const visibleList = directOnlyObjects && hasInherited && directCount > 0
    ? blueprint.ranked_objects.filter((o) => o.is_direct)
    : blueprint.ranked_objects;
  const unrepCount = blueprint.unrepresented_rules.length + blueprint.unrepresented_outgoing.length;

  return (
    <div className="at-card shrink-0 overflow-hidden rounded-[12px]">
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggleOpen}
        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3.5 py-2.5 text-left text-xs font-semibold hover:bg-[var(--surface-s1)]"
        style={{ color: "var(--text-high)" }}
      >
        <span className="flex items-center gap-2">
          {open ? <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" /> : <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />}
          <span>Objets classés &amp; Grill-me de cette page</span>
        </span>
        <span className="flex items-center gap-1.5 tabular-nums">
          <Chip tone="neutral" mono className="px-1.5 py-0 text-[10px]">{blueprint.ranked_objects.length} obj.</Chip>
          {unrepCount > 0 && <Chip tone="warning" mono className="px-1.5 py-0 text-[10px]">{unrepCount} oubli{unrepCount > 1 ? "s" : ""}</Chip>}
          <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">{blueprint.grill_questions.length} Q</Chip>
        </span>
      </button>

      {open && (
        <div className="space-y-4 border-t p-3.5 text-xs" style={{ borderColor: "var(--outline-low)" }}>
          {unrepCount > 0 && (
            <InfoNote tone="warning" icon={<AlertTriangle className="h-4 w-4" />} title="Éléments du graphe non représentés">
              <div className="space-y-1.5 text-[11px]">
                {blueprint.unrepresented_rules.length > 0 && <div><span className="font-semibold">Règles non couvertes : </span>{blueprint.unrepresented_rules.join(", ")}</div>}
                {blueprint.unrepresented_outgoing.length > 0 && <div><span className="font-semibold">Transitions sortantes absentes : </span>{blueprint.unrepresented_outgoing.join(", ")}</div>}
              </div>
            </InfoNote>
          )}

          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="font-display text-xs font-semibold">
                Objets classés ({visibleList.length}{hasInherited ? ` / ${blueprint.ranked_objects.length}` : ""})
              </h2>
              {hasInherited && (
                <Button variant={directOnlyObjects ? "secondary" : "ghost"} size="xs" aria-pressed={directOnlyObjects} onClick={() => setDirectOnlyObjects((v) => !v)}>
                  {directOnlyObjects ? "Directs uniquement" : "Afficher hop 2"}
                </Button>
              )}
            </div>
            {visibleList.length === 0 ? (
              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>Aucun objet métier lié à cette Surface.</p>
            ) : (
              <>
                <ul className="space-y-1.5">
                  {(showAllRankedObjects ? visibleList : visibleList.slice(0, RANKED_OBJECTS_LIMIT)).map((item) => {
                    const roleMeta = OBJECT_ROLE_META[item.role];
                    return (
                      <li key={item.object_id} className="flex flex-wrap items-start justify-between gap-2 rounded-[8px] border px-2.5 py-2" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                        <div className="min-w-0 space-y-0.5">
                          <div className="flex flex-wrap items-center gap-1.5">
                            <Chip tone={roleMeta.tone} className="px-1.5 py-0 text-[10px]">{roleMeta.label}</Chip>
                            <Chip tone={item.is_direct ? "success" : "neutral"} className="px-1.5 py-0 text-[10px]">{item.is_direct ? "Direct" : "Hérité"}</Chip>
                            <span className="font-semibold" style={{ color: "var(--text-high)" }}>{item.name}</span>
                            {item.table_name && <code className="font-mono-code text-[10px]" style={{ color: "var(--text-low)" }}>{item.table_name}</code>}
                          </div>
                          <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{item.reason}</p>
                        </div>
                        <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">score {item.score}</Chip>
                      </li>
                    );
                  })}
                </ul>
                {visibleList.length > RANKED_OBJECTS_LIMIT && (
                  <Button variant="secondary" size="xs" onClick={() => setShowAllRankedObjects((prev) => !prev)}>
                    {showAllRankedObjects ? `Réduire (${RANKED_OBJECTS_LIMIT})` : `Afficher tout (${visibleList.length})`}
                  </Button>
                )}
              </>
            )}
          </div>

          <div className="space-y-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <h2 className="font-display text-xs font-semibold">Grill-me de cette page ({mergedQuestions.length})</h2>
                {aiSource && (
                  <Chip tone={aiSource === "ai" ? "brand" : "neutral"} mono className="px-1.5 py-0 text-[10px]">
                    {aiSource === "ai" ? `BYO-AI · ${aiProvider ?? "provider"}` : "local"}
                  </Chip>
                )}
              </div>
              <Button variant="secondary" size="xs" disabled={loadingAiGrill} onClick={() => void handleRunAiGrill()}>
                <Sparkles className="h-3 w-3" aria-hidden="true" />
                <span>{loadingAiGrill ? "Analyse…" : "Approfondir (BYO-AI)"}</span>
              </Button>
            </div>
            {aiNote && (
              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{aiNote}</p>
            )}
            {mergedQuestions.length === 0 ? (
              <p className="text-[11px]" style={{ color: "var(--text-med)" }}>Aucune question ouverte sur cette Surface.</p>
            ) : (
              <ul className="space-y-2.5">
                {mergedQuestions.map((q) => {
                  const answer = answers[q.id] ?? "";
                  const disabled = !answer.trim() || (busyKey !== null && busyKey.startsWith(`${q.id}:`));
                  const confirmedMsg = confirmations[q.id];
                  return (
                    <li key={q.id} className="space-y-2 rounded-[10px] border p-2.5" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                      <div className="space-y-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <Chip tone="info" mono className="px-1.5 py-0 text-[10px]">{q.category}</Chip>
                          <span className="font-medium" style={{ color: "var(--text-high)" }}>{q.question}</span>
                        </div>
                        {q.context && <p className="text-[11px]" style={{ color: "var(--text-med)" }}>{q.context}</p>}
                      </div>
                      <textarea
                        rows={2}
                        aria-label={`Réponse à : ${q.question}`}
                        value={answer}
                        onChange={(e) => setAnswers((prev) => ({ ...prev, [q.id]: e.target.value }))}
                        placeholder="Votre réponse ou arbitrage produit…"
                        className="at-input w-full px-2.5 py-1.5 text-xs"
                      />
                      <div className="flex flex-wrap items-center gap-1.5">
                        <Button variant="primary" size="xs" disabled={disabled} onClick={() => void handleSaveDecision(q.id, q.question, q.category)}>
                          <Gavel className="h-3 w-3" aria-hidden="true" /><span>Enregistrer en Décision</span>
                        </Button>
                        <Button variant="secondary" size="xs" disabled={disabled} onClick={() => void handleCreateRule(q.id, q.question)}>
                          <Scale className="h-3 w-3" aria-hidden="true" /><span>Créer Règle métier</span>
                        </Button>
                        <Button variant="secondary" size="xs" disabled={disabled} onClick={() => void handleUpdateIntent(q.id)}>
                          <FileText className="h-3 w-3" aria-hidden="true" /><span>Mettre à jour l&apos;Intention</span>
                        </Button>
                        <Button variant="secondary" size="xs" disabled={disabled} onClick={() => handleAddBlockP2(q.id)}>
                          <LayoutGrid className="h-3 w-3" aria-hidden="true" /><span>Ajouter bloc P2</span>
                        </Button>
                      </div>
                      {confirmedMsg && (
                        <div>
                          <Chip tone="success" className="px-2 py-0.5 text-[10px]">
                            <Check className="h-3 w-3" aria-hidden="true" /><span>{confirmedMsg}</span>
                          </Chip>
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
