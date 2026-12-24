import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { Monitor, Moon, Sun } from "lucide-react";
import { useTheme, type ThemeMode } from "../../hooks/useTheme";

export type ButtonVariant =
  | "primary"
  | "secondary"
  | "ghost"
  | "success"
  | "warning"
  | "danger";
export type ButtonSize = "xs" | "sm" | "md";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  ({ variant = "secondary", size = "sm", type = "button", className = "", ...props }, ref) => {
    return (
      <button
        ref={ref}
        type={type}
        className={`at-btn at-btn-${size} at-btn-${variant} ${className}`.trim()}
        {...props}
      />
    );
  },
);
Button.displayName = "Button";

export type Tone = "neutral" | "brand" | "success" | "warning" | "danger" | "info";

const TONE_STYLES: Record<Tone, { bg: string; border: string; text: string; dot: string }> = {
  neutral: {
    bg: "var(--surface-s2)",
    border: "var(--outline-low)",
    text: "var(--text-med)",
    dot: "var(--text-low)",
  },
  brand: {
    bg: "var(--brand-tint)",
    border: "var(--brand-border)",
    text: "var(--brand-text)",
    dot: "var(--p-brand-500)",
  },
  success: {
    bg: "var(--success-tint)",
    border: "var(--success-border)",
    text: "var(--success-text)",
    dot: "var(--p-success-500)",
  },
  warning: {
    bg: "var(--warning-tint)",
    border: "var(--warning-border)",
    text: "var(--warning-text)",
    dot: "var(--warning-dot)",
  },
  danger: {
    bg: "var(--danger-tint)",
    border: "var(--danger-border)",
    text: "var(--danger-text)",
    dot: "var(--p-danger-500)",
  },
  info: {
    bg: "var(--info-tint)",
    border: "var(--info-border)",
    text: "var(--info-text)",
    dot: "var(--p-info-500)",
  },
};

export interface ChipProps {
  tone?: Tone;
  mono?: boolean;
  dot?: boolean;
  className?: string;
  children: ReactNode;
}

export function Chip({ tone = "neutral", mono = false, dot = false, className = "", children }: ChipProps) {
  const s = TONE_STYLES[tone];
  return (
    <span
      className={`inline-flex shrink-0 items-center gap-1.5 rounded-[7px] border px-2 py-0.5 text-[11px] font-medium leading-4 ${mono ? "font-mono-code" : ""} ${className}`.trim()}
      style={{
        backgroundColor: s.bg,
        borderColor: s.border,
        color: s.text,
      }}
    >
      {dot && (
        <span
          className="h-1.5 w-1.5 shrink-0 rounded-full"
          style={{ backgroundColor: s.dot }}
          aria-hidden="true"
        />
      )}
      {children}
    </span>
  );
}

export interface InfoNoteProps {
  tone?: Exclude<Tone, "neutral">;
  icon?: ReactNode;
  title?: ReactNode;
  action?: ReactNode;
  role?: string;
  className?: string;
  children?: ReactNode;
}

export function InfoNote({
  tone = "info",
  icon,
  title,
  action,
  role,
  className = "",
  children,
}: InfoNoteProps) {
  const s = TONE_STYLES[tone];
  return (
    <div
      role={role}
      className={`rounded-[12px] border p-3.5 text-xs ${className}`.trim()}
      style={{
        backgroundColor: s.bg,
        borderColor: s.border,
        color: "var(--text-high)",
      }}
    >
      {(icon || title || action) && (
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-start gap-2">
            {icon && (
              <span className="mt-0.5 shrink-0" style={{ color: s.text }} aria-hidden="true">
                {icon}
              </span>
            )}
            {title && (
              <div className="font-semibold leading-snug" style={{ color: s.text }}>
                {title}
              </div>
            )}
          </div>
          {action && <div className="shrink-0">{action}</div>}
        </div>
      )}
      {children && <div className={title || icon || action ? "mt-2" : ""}>{children}</div>}
    </div>
  );
}

export interface FeatureIconProps {
  tone?: Tone;
  size?: "sm" | "md";
  children: ReactNode;
}

export function FeatureIcon({ tone = "neutral", size = "md", children }: FeatureIconProps) {
  const s = TONE_STYLES[tone];
  const dims = size === "sm" ? "h-8 w-8 rounded-[9px]" : "h-10 w-10 rounded-[11px]";
  return (
    <span
      className={`inline-flex shrink-0 items-center justify-center border ${dims}`}
      style={{
        backgroundColor: s.bg,
        borderColor: s.border,
        color: s.text,
        boxShadow: "var(--shadow-e1)",
      }}
      aria-hidden="true"
    >
      {children}
    </span>
  );
}

export function Kbd({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <kbd className={`at-kbd ${className}`.trim()}>{children}</kbd>;
}

const THEME_LABELS: Record<ThemeMode, string> = {
  auto: "Système",
  light: "Clair",
  dark: "Sombre",
};

export function ThemeToggle() {
  const { theme, cycleTheme } = useTheme();
  const Icon = theme === "light" ? Sun : theme === "dark" ? Moon : Monitor;

  return (
    <Button
      variant="ghost"
      size="xs"
      onClick={cycleTheme}
      data-testid="theme-toggle"
      aria-label={`Thème : ${THEME_LABELS[theme]} (cliquer pour changer)`}
      title={`Thème : ${THEME_LABELS[theme]}`}
      className="min-w-7 px-2"
    >
      <Icon className="h-3.5 w-3.5" aria-hidden="true" />
      <span className="sr-only">{THEME_LABELS[theme]}</span>
    </Button>
  );
}

export { InlineMarkdown } from "./InlineMarkdown";
export { PedagogyTip, type PedagogyTipProps } from "./PedagogyTip";
export {
  SocraticGuardDialog,
  resetSocraticGuardBypasses,
  useSocraticGuard,
  type SocraticGuardDialogProps,
} from "./SocraticGuardDialog";
