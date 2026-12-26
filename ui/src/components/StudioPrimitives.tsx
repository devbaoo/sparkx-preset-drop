import React from "react";
import { CheckCircle2, AlertTriangle, Info, X } from "lucide-react";

export const InvoraLogoMark: React.FC<{ className?: string }> = ({ className = "w-6 h-6" }) => (
  <svg viewBox="0 0 32 32" fill="none" className={className} aria-hidden="true">
    <rect width="32" height="32" rx="8" fill="#171614" />
    <path d="M16 6.5L25 11.7L16 16.9L7 11.7L16 6.5Z" fill="#D97706" />
    <path
      d="M8 17.8L16 22.4L24 17.8"
      stroke="#F5F4F0"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="M8 22.3L16 26.8L24 22.3"
      stroke="#F5F4F0"
      strokeOpacity="0.65"
      strokeWidth="2.2"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const StudioButton: React.FC<
  React.ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: "primary" | "secondary" | "ghost";
    size?: "sm" | "md";
  }
> = ({ variant = "secondary", size = "md", className = "", style, children, ...props }) => {
  const base =
    variant === "primary"
      ? {
          background: "var(--studio-accent)",
          color: "var(--studio-on-accent)",
          borderColor: "transparent",
        }
      : variant === "secondary"
        ? {
            background: "var(--studio-surface)",
            color: "var(--studio-ink)",
            borderColor: "var(--studio-border-strong)",
          }
        : {
            background: "transparent",
            color: "var(--studio-ink-secondary)",
            borderColor: "transparent",
          };

  const pad = size === "sm" ? "px-2.5 py-1.5 text-xs" : "px-3.5 py-2 text-[13px]";

  return (
    <button
      type="button"
      className={`studio-btn inline-flex items-center justify-center gap-1.5 rounded-lg border font-medium disabled:opacity-45 disabled:cursor-not-allowed ${pad} ${className}`}
      style={{ ...base, ...style }}
      {...props}
    >
      {children}
    </button>
  );
};

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  compact = false,
}: {
  options: { value: T; label: string }[];
  value: T;
  onChange: (v: T) => void;
  compact?: boolean;
}) {
  return (
    <div
      className="grid gap-1 p-1 rounded-lg"
      style={{
        background: "var(--studio-well)",
        gridTemplateColumns: `repeat(${options.length}, minmax(0, 1fr))`,
      }}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            onClick={() => onChange(opt.value)}
            className={`studio-btn rounded-md font-medium truncate ${
              compact ? "px-2 py-1 text-[11.5px]" : "px-2.5 py-1.5 text-xs"
            }`}
            style={{
              background: active ? "var(--studio-surface)" : "transparent",
              color: active ? "var(--studio-ink)" : "var(--studio-ink-secondary)",
              boxShadow: active ? "0 1px 2px rgba(0,0,0,0.08)" : "none",
            }}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

export const SliderRow: React.FC<{
  label: string;
  valueLabel: string;
  min: number;
  max: number;
  step: number;
  value: number;
  onChange: (v: number) => void;
  hint?: string;
}> = ({ label, valueLabel, min, max, step, value, onChange, hint }) => (
  <div className="space-y-1.5">
    <div className="flex items-start justify-between gap-2">
      <span className="min-w-0 text-xs font-medium leading-tight py-0.5" style={{ color: "var(--studio-ink-secondary)" }}>
        {label}
      </span>
      <span
        className="font-mono-num text-xs font-medium px-2 py-0.5 rounded-md shrink-0 text-right"
        style={{ background: "var(--studio-well)", color: "var(--studio-ink)" }}
      >
        {valueLabel}
      </span>
    </div>
    <input
      type="range"
      aria-label={label}
      min={min}
      max={max}
      step={step}
      value={value}
      onChange={(e) => onChange(Number(e.target.value))}
      className="studio-slider w-full"
    />
    {hint && (
      <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
        {hint}
      </div>
    )}
  </div>
);

export const ToggleSwitch: React.FC<{
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  sublabel?: string;
}> = ({ checked, onChange, label, sublabel }) => (
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    onClick={() => onChange(!checked)}
    className="studio-btn w-full flex items-center justify-between gap-3 py-1.5 text-left"
  >
    <div className="min-w-0">
      <div className="text-[13px] font-medium" style={{ color: "var(--studio-ink)" }}>
        {label}
      </div>
      {sublabel && (
        <div className="text-[11.5px]" style={{ color: "var(--studio-ink-muted)" }}>
          {sublabel}
        </div>
      )}
    </div>
    <span
      className="relative inline-flex h-5 w-9 shrink-0 items-center rounded-full transition-colors duration-150"
      style={{
        background: checked ? "var(--studio-accent)" : "var(--studio-border-strong)",
      }}
    >
      <span
        className="inline-block h-3.5 w-3.5 rounded-full bg-white shadow-sm transition-transform duration-150"
        style={{
          transform: checked ? "translateX(18px)" : "translateX(3px)",
          transitionTimingFunction: "var(--ease-out)",
        }}
      />
    </span>
  </button>
);

export const StatusBadge: React.FC<{
  tone: "ok" | "warn" | "err" | "neutral" | "accent";
  children: React.ReactNode;
}> = ({ tone, children }) => {
  const palette = {
    ok: { bg: "var(--studio-ok-soft)", fg: "var(--studio-ok)" },
    warn: { bg: "var(--studio-warn-soft)", fg: "var(--studio-warn)" },
    err: { bg: "var(--studio-err-soft)", fg: "var(--studio-err)" },
    accent: { bg: "var(--studio-accent-soft)", fg: "var(--studio-accent-ink)" },
    neutral: { bg: "var(--studio-well)", fg: "var(--studio-ink-secondary)" },
  }[tone];

  return (
    <span
      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full text-[11.5px] font-medium"
      style={{ background: palette.bg, color: palette.fg }}
    >
      {children}
    </span>
  );
};

export interface ToastItem {
  id: number;
  tone: "ok" | "err" | "info";
  message: string;
}

export const ToastStack: React.FC<{
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}> = ({ toasts, onDismiss }) => {
  if (toasts.length === 0) return null;
  return (
    <div aria-live="polite" className="studio-toasts fixed z-50 flex flex-col gap-2 max-w-sm">
      {toasts.map((t) => (
        <div
          key={t.id}
          className="flex items-start gap-2.5 px-3.5 py-2.5 rounded-xl border shadow-lg text-xs"
          style={{
            background: "var(--studio-surface)",
            borderColor: "var(--studio-border-strong)",
            color: "var(--studio-ink)",
          }}
        >
          {t.tone === "ok" ? (
            <CheckCircle2 className="w-4 h-4 shrink-0 mt-0.5" style={{ color: "var(--studio-ok)" }} />
          ) : t.tone === "err" ? (
            <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5" style={{ color: "var(--studio-err)" }} />
          ) : (
            <Info className="w-4 h-4 shrink-0 mt-0.5" style={{ color: "var(--studio-accent)" }} />
          )}
          <span className="flex-1 leading-relaxed">{t.message}</span>
          <button
            type="button"
            onClick={() => onDismiss(t.id)}
            aria-label={document.documentElement.lang === "vi" ? "Đóng" : "Close"}
            className="studio-btn p-0.5 rounded"
            style={{ color: "var(--studio-ink-muted)" }}
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      ))}
    </div>
  );
};
