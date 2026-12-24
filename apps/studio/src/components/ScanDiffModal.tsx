import { useEffect, useRef, useState } from "react";
import { CheckCircle2, RefreshCw, ScanSearch, X } from "lucide-react";
import type { ScanResponse } from "../api/client";
import { useStudioStore } from "../store/useStudioStore";
import { Button, Chip, InfoNote } from "./ui";

export function ScanDiffModal() {
  const scanModalOpen = useStudioStore((s) => s.scanModalOpen);
  const setScanModalOpen = useStudioStore((s) => s.setScanModalOpen);
  const runScan = useStudioStore((s) => s.runScan);

  const dialogRef = useRef<HTMLDialogElement>(null);
  const [loading, setLoading] = useState(false);
  const [applying, setApplying] = useState(false);
  const [preview, setPreview] = useState<ScanResponse | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) {
      return;
    }
    if (scanModalOpen) {
      if (!dialog.open) {
        dialog.showModal();
      }
      setLoading(true);
      setPreview(null);
      void runScan(false)
        .then((res) => setPreview(res))
        .finally(() => setLoading(false));
    } else if (dialog.open) {
      dialog.close();
    }
  }, [scanModalOpen, runScan]);

  async function handleApply() {
    setApplying(true);
    try {
      const res = await runScan(true);
      if (res) {
        setPreview(res);
      }
      setScanModalOpen(false);
    } finally {
      setApplying(false);
    }
  }

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby="scan-diff-title"
      onCancel={() => setScanModalOpen(false)}
      className="w-[min(36rem,calc(100%-2rem))] rounded-[16px] p-0"
    >
      <div className="flex flex-col gap-4 p-6">
        <div className="flex items-start justify-between gap-4">
          <div className="flex items-start gap-2.5">
            <span
              className="mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px]"
              style={{ backgroundColor: "var(--brand-tint)", color: "var(--brand-text)" }}
            >
              <ScanSearch className="h-4 w-4" aria-hidden="true" />
            </span>
            <div>
              <h2 id="scan-diff-title" className="font-display text-base font-semibold">
                Synchronisation avec le code
              </h2>
              <p className="mt-0.5 text-xs" style={{ color: "var(--text-med)" }}>
                Analyse en lecture seule (Next.js, SQL/RLS, Design Tokens). Vérifiez le diff avant d&apos;appliquer.
              </p>
            </div>
          </div>
          <Button
            variant="ghost"
            size="xs"
            aria-label="Fermer"
            onClick={() => setScanModalOpen(false)}
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </Button>
        </div>

        {loading && (
          <div
            className="flex items-center gap-2 rounded-[12px] border px-4 py-6 text-xs"
            style={{
              backgroundColor: "var(--surface-s1)",
              borderColor: "var(--outline-low)",
              color: "var(--text-med)",
            }}
          >
            <RefreshCw className="h-4 w-4 animate-spin" aria-hidden="true" />
            <span>Analyse statique du dépôt en cours…</span>
          </div>
        )}

        {!loading && preview && (
          <div className="space-y-3 text-xs">
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <div className="rounded-[10px] border p-2.5" style={{ borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s1)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>Fichiers</div>
                <div className="tabular-nums font-display text-base font-semibold">{preview.scan.scanned_files}</div>
              </div>
              <div className="rounded-[10px] border p-2.5" style={{ borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s1)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>Nouvelles</div>
                <div className="tabular-nums font-display text-base font-semibold">{preview.diff.new_surfaces.length}</div>
              </div>
              <div className="rounded-[10px] border p-2.5" style={{ borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s1)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>Modifiées</div>
                <div className="tabular-nums font-display text-base font-semibold">{preview.diff.updated_surfaces.length}</div>
              </div>
              <div className="rounded-[10px] border p-2.5" style={{ borderColor: "var(--outline-low)", backgroundColor: "var(--surface-s1)" }}>
                <div className="text-[10px]" style={{ color: "var(--text-low)" }}>Absentes</div>
                <div className="tabular-nums font-display text-base font-semibold">{preview.diff.missing_from_code.length}</div>
              </div>
            </div>

            {preview.diff.new_surfaces.length === 0 &&
              preview.diff.updated_surfaces.length === 0 &&
              preview.diff.missing_from_code.length === 0 && (
                <InfoNote
                  tone="success"
                  icon={<CheckCircle2 className="h-4 w-4" />}
                  title="Toutes les surfaces sont déjà synchronisées avec le code."
                >
                  <p className="text-[11px]" style={{ color: "var(--text-med)" }}>
                    Appliquer mettra tout de même à jour les liaisons d&apos;arêtes, les objets directs et les tokens Design System.
                  </p>
                </InfoNote>
              )}

            {preview.diff.new_surfaces.length > 0 && (
              <div className="space-y-1.5">
                <p className="text-[11px] font-semibold" style={{ color: "var(--text-high)" }}>
                  Nouvelles surfaces ({preview.diff.new_surfaces.length})
                </p>
                <div className="flex max-h-28 flex-wrap gap-1 overflow-y-auto">
                  {preview.diff.new_surfaces.slice(0, 20).map((s) => (
                    <Chip key={s.route_pattern} tone="success" mono className="px-1.5 py-0 text-[10px]">
                      {s.route_pattern}
                    </Chip>
                  ))}
                </div>
              </div>
            )}

            {preview.diff.updated_surfaces.length > 0 && (
              <div className="space-y-1.5">
                <p className="text-[11px] font-semibold" style={{ color: "var(--text-high)" }}>
                  Surfaces modifiées ({preview.diff.updated_surfaces.length})
                </p>
                <div className="flex max-h-28 flex-wrap gap-1 overflow-y-auto">
                  {preview.diff.updated_surfaces.slice(0, 20).map((s) => (
                    <Chip key={s.surface_id} tone="warning" mono className="px-1.5 py-0 text-[10px]">
                      {s.route_pattern}
                    </Chip>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}

        <div className="flex items-center justify-end gap-2 border-t pt-4" style={{ borderColor: "var(--outline-low)" }}>
          <Button variant="secondary" size="sm" onClick={() => setScanModalOpen(false)}>
            Fermer
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={loading || applying || !preview}
            onClick={() => void handleApply()}
          >
            {applying ? "Application…" : "Appliquer le scan au graphe"}
          </Button>
        </div>
      </div>
    </dialog>
  );
}
