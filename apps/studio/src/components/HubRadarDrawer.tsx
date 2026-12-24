import { useCallback, useEffect, useState } from "react";
import { AlertTriangle, GitMerge, Link2, RefreshCw, ShieldCheck, Trash2, Unplug, X } from "lucide-react";
import { api, type HubLeaseConflictDetail, type HubStatusResponse } from "../api/client";
import { Button, Chip, InfoNote } from "./ui";

interface HubRadarDrawerProps {
  open: boolean;
  status: HubStatusResponse | null;
  onStatusChange: (next: HubStatusResponse) => void;
  onClose: () => void;
}

function formatTtl(expiresAt: string): string {
  const s = Math.round((new Date(expiresAt).getTime() - Date.now()) / 1000);
  if (Number.isNaN(s)) return "—";
  if (s <= 0) return "expiré";
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)}h${m % 60 ? ` ${m % 60}m` : ""}`;
}

export function HubRadarDrawer({ open, status, onStatusChange, onClose }: HubRadarDrawerProps) {
  const [urlInput, setUrlInput] = useState(status?.hub_url ?? "http://127.0.0.1:4780");
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [releasingId, setReleasingId] = useState<string | null>(null);
  const [agentId, setAgentId] = useState("");
  const [scopesInput, setScopesInput] = useState("");
  const [ttlSeconds, setTtlSeconds] = useState("300");
  const [prNumber, setPrNumber] = useState("");
  const [acquiring, setAcquiring] = useState(false);
  const [leaseError, setLeaseError] = useState<string | null>(null);
  const [leaseConflicts, setLeaseConflicts] = useState<HubLeaseConflictDetail[]>([]);

  useEffect(() => {
    if (status?.hub_url) setUrlInput(status.hub_url);
  }, [status?.hub_url]);

  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    setErrorMsg(null);
    try {
      onStatusChange(await api.fetchHubStatus());
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Hub inaccessible.");
    } finally {
      setRefreshing(false);
    }
  }, [onStatusChange]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") onClose(); };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  if (!open) return null;

  async function saveConfig(nextUrl: string | null) {
    setBusy(true);
    setErrorMsg(null);
    if (nextUrl === null) { setLeaseError(null); setLeaseConflicts([]); }
    try {
      const next = await api.saveHubConfig(nextUrl);
      onStatusChange(next);
      if (!next.connected && next.error) setErrorMsg(next.error);
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Échec de configuration du Hub.");
    } finally {
      setBusy(false);
    }
  }

  async function handleAcquireLease(e: React.FormEvent) {
    e.preventDefault();
    const scopes = scopesInput.split(",").map((s) => s.trim()).filter(Boolean);
    if (!agentId.trim() || scopes.length === 0) {
      setLeaseError("Renseignez un agent_id et au moins un scope.");
      return;
    }
    const pr = prNumber.trim() ? Number.parseInt(prNumber.trim(), 10) : undefined;
    setAcquiring(true);
    setLeaseError(null);
    setLeaseConflicts([]);
    try {
      const res = await api.acquireHubLease({
        agent_id: agentId.trim(),
        scopes,
        ttl_seconds: Math.max(10, Number.parseInt(ttlSeconds, 10) || 300),
        pr_number: pr && pr > 0 ? pr : undefined,
      });
      if (!res.ok) {
        setLeaseError(
          res.status === 409
            ? `Conflit 409 : ${res.error ?? "scope déjà verrouillé par un lease actif."}`
            : (res.error ?? `Erreur HTTP ${res.status}`),
        );
        setLeaseConflicts(res.conflicts ?? []);
      } else {
        setScopesInput("");
        setPrNumber("");
      }
      await handleRefresh();
    } catch (err) {
      setLeaseError(err instanceof Error ? err.message : "Échec de prise de lease.");
    } finally {
      setAcquiring(false);
    }
  }

  async function handleRelease(leaseId: string) {
    setReleasingId(leaseId);
    setErrorMsg(null);
    try {
      await api.releaseHubLease(leaseId);
      await handleRefresh();
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : "Impossible de libérer le lease.");
    } finally {
      setReleasingId(null);
    }
  }

  const connected = Boolean(status?.connected);
  const leases = status?.active_leases ?? [];
  const matrix = status?.collision_matrix ?? [];
  const recent = status?.recent_collisions ?? [];
  const mergeOrder = status?.merge_order ?? [];
  const collisionsCount = matrix.length + recent.length;

  return (
    <div className="fixed inset-0 z-50 flex justify-end" role="dialog" aria-modal="true" aria-label="Radar routeloom-hub live">
      <div className="absolute inset-0 bg-black/25" aria-hidden="true" onClick={onClose} />
      <aside
        className="relative z-10 flex h-full w-full max-w-md flex-col border-l"
        style={{ backgroundColor: "var(--surface-s0)", borderColor: "var(--outline-med)", boxShadow: "var(--shadow-dialog)" }}
      >
        <div className="flex items-center justify-between gap-2 border-b px-4 py-3" style={{ borderColor: "var(--outline-low)" }}>
          <div className="flex items-center gap-2">
            <h2 className="font-display text-sm font-semibold" style={{ color: "var(--text-high)" }}>
              Radar routeloom-hub
            </h2>
            <Chip tone={connected ? "success" : "neutral"} dot className="px-2 py-0 text-[10px]">
              {connected ? "Connecté" : "Local-first"}
            </Chip>
          </div>
          <div className="flex items-center gap-1">
            <Button variant="ghost" size="xs" disabled={refreshing} aria-label="Rafraîchir le Hub" onClick={() => void handleRefresh()}>
              <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? "animate-spin" : ""}`} aria-hidden="true" />
            </Button>
            <Button variant="ghost" size="xs" aria-label="Fermer le radar Hub" onClick={onClose}>
              <X className="h-4 w-4" aria-hidden="true" />
            </Button>
          </div>
        </div>

        <div className="flex-1 space-y-4 overflow-y-auto p-4 text-xs">
          <form onSubmit={(e) => { e.preventDefault(); void saveConfig(urlInput.trim() || null); }} className="space-y-2">
            <label htmlFor="hub-url-input" className="block text-[11px] font-medium" style={{ color: "var(--text-med)" }}>
              URL du serveur routeloom-hub (stockée hors dépôt)
            </label>
            <div className="flex gap-2">
              <input
                id="hub-url-input"
                type="url"
                value={urlInput}
                onChange={(e) => setUrlInput(e.target.value)}
                placeholder="http://127.0.0.1:4780"
                className="at-input min-w-0 flex-1 px-2.5 py-1.5 font-mono-code text-[11px]"
              />
              <Button type="submit" variant="primary" size="xs" disabled={busy}>
                <Link2 className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Connecter</span>
              </Button>
            </div>
            {(connected || status?.hub_url) && (
              <div className="flex justify-end">
                <Button variant="ghost" size="xs" disabled={busy} onClick={() => void saveConfig(null)}>
                  <Unplug className="h-3 w-3" aria-hidden="true" />
                  <span>Déconnecter</span>
                </Button>
              </div>
            )}
          </form>

          {(errorMsg || status?.error) && (
            <InfoNote tone="warning" icon={<AlertTriangle className="h-4 w-4" />} title={errorMsg ?? status?.error ?? "Hub hors-ligne"} />
          )}

          {collisionsCount > 0 && (
            <section aria-label="Collisions actives">
              <InfoNote tone="warning" icon={<AlertTriangle className="h-4 w-4" />} title={`${collisionsCount} collision(s) détectée(s)`}>
                <ul className="mt-1 space-y-1 text-[11px]">
                  {matrix.map((c, i) => (
                    <li key={`m-${i}`}>
                      <strong>{c.agent_a}</strong> ↔ <strong>{c.agent_b}</strong> :{" "}
                      <code className="font-mono-code">{c.overlapping_scopes.join(", ")}</code>
                    </li>
                  ))}
                  {recent.slice(0, 5).map((c, i) => (
                    <li key={`r-${i}`}>
                      <strong>{c.requesting_agent}</strong> bloqué par <strong>{c.conflicting_agents.join(", ")}</strong> :{" "}
                      <code className="font-mono-code">{c.overlapping_scopes.join(", ")}</code>
                    </li>
                  ))}
                </ul>
              </InfoNote>
            </section>
          )}

          <section aria-label="Leases sémantiques actifs" className="space-y-2">
            <div className="flex items-center justify-between">
              <h3 className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
                Semantic Leases ({leases.length})
              </h3>
              {status?.chain_valid && (
                <Chip tone="success" className="px-1.5 py-0 text-[10px]">
                  <ShieldCheck className="h-3 w-3" aria-hidden="true" />
                  <span>Provenance OK</span>
                </Chip>
              )}
            </div>
            {leases.length === 0 ? (
              <p className="rounded-[10px] border p-3 text-[11px]" style={{ color: "var(--text-med)", borderColor: "var(--outline-low)" }}>
                {connected ? "Aucun lease actif pour le moment." : "Connectez un Hub pour voir les leases en temps réel."}
              </p>
            ) : (
              <ul className="space-y-2">
                {leases.map((lease) => (
                  <li key={lease.lease_id} className="rounded-[10px] border p-2.5" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0 space-y-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-semibold" style={{ color: "var(--text-high)" }}>{lease.agent_id}</span>
                          {lease.pr_number != null && <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">PR #{lease.pr_number}</Chip>}
                          <Chip tone="neutral" mono className="tabular-nums px-1.5 py-0 text-[10px]">TTL {formatTtl(lease.expires_at)}</Chip>
                        </div>
                        <p className="font-mono-code break-words text-[10px]" style={{ color: "var(--text-med)" }}>{lease.scopes.join(", ")}</p>
                      </div>
                      <Button variant="ghost" size="xs" disabled={releasingId === lease.lease_id} aria-label={`Libérer ${lease.agent_id}`} onClick={() => void handleRelease(lease.lease_id)}>
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                        <span>Libérer</span>
                      </Button>
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </section>

          {mergeOrder.length > 0 && (
            <section aria-label="Ordre de merge recommandé" className="space-y-2">
              <div className="flex items-center gap-1.5">
                <GitMerge className="h-3.5 w-3.5" style={{ color: "var(--text-low)" }} aria-hidden="true" />
                <h3 className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
                  Ordre de merge PR recommandé
                </h3>
              </div>
              <ol className="space-y-1.5">
                {mergeOrder.map((entry) => (
                  <li key={entry.pr_number} className="rounded-[10px] border px-2.5 py-2 text-[11px]" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
                    <div className="flex items-center gap-2">
                      <Chip tone="brand" mono className="px-1.5 py-0 text-[10px]">#{entry.rank}</Chip>
                      <span className="font-semibold" style={{ color: "var(--text-high)" }}>PR #{entry.pr_number}</span>
                      <span style={{ color: "var(--text-low)" }}>{entry.agent_ids.join(", ")}</span>
                    </div>
                    <p className="mt-0.5 text-[10px]" style={{ color: "var(--text-med)" }}>{entry.rationale}</p>
                  </li>
                ))}
              </ol>
            </section>
          )}

          {connected && (
            <form onSubmit={(e) => void handleAcquireLease(e)} className="space-y-2.5 rounded-[12px] border p-3" style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}>
              <h3 className="text-[11px] font-semibold uppercase tracking-wide" style={{ color: "var(--text-low)" }}>
                Prendre un lease
              </h3>
              <div className="grid grid-cols-2 gap-2">
                <input aria-label="Agent ID" placeholder="agent-id" value={agentId} onChange={(e) => setAgentId(e.target.value)} className="at-input px-2 py-1 text-[11px]" />
                <input aria-label="Numéro de PR" type="number" min={1} placeholder="PR # (optionnel)" value={prNumber} onChange={(e) => setPrNumber(e.target.value)} className="at-input px-2 py-1 text-[11px]" />
              </div>
              <input aria-label="Scopes" placeholder="zone:billing, surface:invoices" value={scopesInput} onChange={(e) => setScopesInput(e.target.value)} className="at-input w-full px-2 py-1 font-mono-code text-[11px]" />
              <div className="flex items-center justify-between gap-2">
                <input aria-label="TTL en secondes" type="number" min={10} value={ttlSeconds} onChange={(e) => setTtlSeconds(e.target.value)} className="at-input w-24 px-2 py-1 text-[11px]" />
                <Button type="submit" variant="primary" size="xs" disabled={acquiring}>
                  {acquiring ? "Acquisition..." : "Acquérir le lease"}
                </Button>
              </div>
              {leaseError && (
                <InfoNote tone="warning" icon={<AlertTriangle className="h-3.5 w-3.5" />} title={leaseError}>
                  {leaseConflicts.length > 0 && (
                    <ul className="mt-1 space-y-0.5 font-mono-code text-[10px]">
                      {leaseConflicts.map((c) => (
                        <li key={c.lease_id}>
                          {c.agent_id}{c.pr_number != null ? ` (PR #${c.pr_number})` : ""} : {c.overlapping_scopes.join(", ")}
                        </li>
                      ))}
                    </ul>
                  )}
                </InfoNote>
              )}
            </form>
          )}
        </div>
      </aside>
    </div>
  );
}
