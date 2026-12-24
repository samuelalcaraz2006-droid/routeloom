import { useCallback, useEffect, useId, useRef, useState } from "react";
import { ShieldAlert, X } from "lucide-react";
import { useStudioStore } from "../../store/useStudioStore";

export type SocraticConfirmVariant = "danger" | "warning" | "primary";

export interface SocraticGuardDialogProps {
  open: boolean;
  title: string;
  question: string;
  consequence?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  confirmVariant?: SocraticConfirmVariant;
  bypassKey?: string;
  onConfirm: () => void;
  onCancel: () => void;
}

const sessionBypassedKeys = new Set<string>();

export function resetSocraticGuardBypasses() {
  sessionBypassedKeys.clear();
}

export function SocraticGuardDialog({
  open,
  title,
  question,
  consequence,
  confirmLabel = "Confirmer l'action",
  cancelLabel = "Annuler",
  confirmVariant = "danger",
  bypassKey,
  onConfirm,
  onCancel,
}: SocraticGuardDialogProps) {
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const autoConfirmedRef = useRef(false);
  const titleId = useId();
  const [bypassNext, setBypassNext] = useState(false);

  const shouldAutoConfirm =
    guidanceProfile === "expert" ||
    (guidanceProfile === "standard" && Boolean(bypassKey && sessionBypassedKeys.has(bypassKey)));

  useEffect(() => {
    const dialog = dialogRef.current;

    if (!open) {
      autoConfirmedRef.current = false;
      setBypassNext(false);
      if (dialog?.open) {
        dialog.close();
      }
      return;
    }

    if (shouldAutoConfirm) {
      if (dialog?.open) {
        dialog.close();
      }
      if (!autoConfirmedRef.current) {
        autoConfirmedRef.current = true;
        onConfirm();
      }
      return;
    }

    if (dialog && !dialog.open) {
      dialog.showModal();
    }
  }, [open, shouldAutoConfirm, onConfirm]);

  function handleConfirm() {
    if (guidanceProfile === "standard" && bypassNext && bypassKey) {
      sessionBypassedKeys.add(bypassKey);
    }
    if (dialogRef.current?.open) {
      dialogRef.current.close();
    }
    onConfirm();
  }

  function handleCancel() {
    if (dialogRef.current?.open) {
      dialogRef.current.close();
    }
    onCancel();
  }

  if (shouldAutoConfirm) {
    return null;
  }

  return (
    <dialog
      ref={dialogRef}
      aria-labelledby={titleId}
      onCancel={(e) => {
        e.preventDefault();
        handleCancel();
      }}
      className="w-[min(32rem,calc(100%-2rem))] rounded-[16px] p-0"
    >
      <div className="flex flex-col gap-4 p-6">
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-start gap-2.5">
            <span
              className="mt-0.5 inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px] border"
              style={{
                backgroundColor: "var(--warning-tint)",
                borderColor: "var(--warning-border)",
                color: "var(--warning-text)",
              }}
              aria-hidden="true"
            >
              <ShieldAlert className="h-4 w-4" />
            </span>
            <div>
              <h2
                id={titleId}
                className="font-display text-base font-semibold leading-snug"
                style={{ color: "var(--text-high)" }}
              >
                {title}
              </h2>
              <p className="mt-0.5 text-[11px]" style={{ color: "var(--text-low)" }}>
                {guidanceProfile === "guided"
                  ? "Garde-fou socratique · Vérification avant action sensible"
                  : "Confirmation d'action sensible"}
              </p>
            </div>
          </div>
          <button
            type="button"
            aria-label="Fermer"
            onClick={handleCancel}
            className="at-btn at-btn-xs at-btn-ghost h-7 w-7 p-0"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div
          className="rounded-[12px] border p-3.5 text-xs leading-relaxed"
          style={{
            backgroundColor: "var(--surface-s1)",
            borderColor: "var(--outline-low)",
            color: "var(--text-high)",
          }}
        >
          <p className="font-medium">{question}</p>
          {consequence && (
            <p className="mt-2" style={{ color: "var(--text-med)" }}>
              {consequence}
            </p>
          )}
        </div>

        {guidanceProfile === "standard" && (
          <label
            className="flex cursor-pointer items-center gap-2 text-xs"
            style={{ color: "var(--text-med)" }}
          >
            <input
              type="checkbox"
              checked={bypassNext}
              onChange={(e) => setBypassNext(e.target.checked)}
              className="h-3.5 w-3.5 rounded"
            />
            <span>Ne plus demander pour cette action durant la session</span>
          </label>
        )}

        <div
          className="flex items-center justify-end gap-2 border-t pt-4"
          style={{ borderColor: "var(--outline-low)" }}
        >
          <button
            type="button"
            onClick={handleCancel}
            className="at-btn at-btn-sm at-btn-secondary"
          >
            {cancelLabel}
          </button>
          <button
            type="button"
            onClick={handleConfirm}
            className={`at-btn at-btn-sm at-btn-${confirmVariant}`}
          >
            {confirmLabel}
          </button>
        </div>
      </div>
    </dialog>
  );
}

export function useSocraticGuard() {
  const guidanceProfile = useStudioStore((s) => s.guidanceProfile);
  const [pendingAction, setPendingAction] = useState<(() => void) | null>(null);

  const request = useCallback(
    (action: () => void, bypassKey?: string) => {
      if (
        guidanceProfile === "expert" ||
        (guidanceProfile === "standard" && bypassKey && sessionBypassedKeys.has(bypassKey))
      ) {
        action();
        return;
      }
      setPendingAction(() => action);
    },
    [guidanceProfile],
  );

  const confirm = useCallback(() => {
    const action = pendingAction;
    setPendingAction(null);
    action?.();
  }, [pendingAction]);

  const cancel = useCallback(() => {
    setPendingAction(null);
  }, []);

  return {
    open: pendingAction !== null,
    request,
    confirm,
    cancel,
  };
}
