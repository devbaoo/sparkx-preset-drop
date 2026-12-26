import React from "react";
import { AlertTriangle, RotateCcw } from "lucide-react";
import type { Lang } from "../lib/types";
import { COPY } from "../lib/i18n";

interface ErrorBoundaryProps {
  lang: Lang;
  compact?: boolean;
  onReset?: () => void;
  children?: React.ReactNode;
}

interface ErrorBoundaryState {
  error: Error | null;
}

export class ErrorBoundary extends React.Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: unknown): ErrorBoundaryState {
    return { error: error instanceof Error ? error : new Error(String(error)) };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error("UI error caught by ErrorBoundary:", error, info.componentStack);
  }

  private handleReset = () => {
    if (this.props.onReset) {
      this.setState({ error: null });
      this.props.onReset();
    } else {
      window.location.reload();
    }
  };

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;

    const t = COPY[this.props.lang].errorBoundary;
    const compact = this.props.compact;
    return (
      <div
        className={`${compact ? "flex-1 min-w-0" : "h-screen w-screen"} flex items-center justify-center p-6`}
        style={{ background: "var(--studio-bg)" }}
      >
        <div
          className="w-full max-w-md p-6 rounded-2xl border shadow-xl text-center space-y-4"
          style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border)" }}
        >
          <div
            className="mx-auto w-12 h-12 rounded-2xl flex items-center justify-center"
            style={{ background: "rgba(220, 38, 38, 0.12)", color: "#dc2626" }}
          >
            <AlertTriangle className="w-5 h-5" />
          </div>
          <div className="space-y-1.5">
            <h2 className="font-display text-base font-semibold" style={{ color: "var(--studio-ink)" }}>
              {t.title}
            </h2>
            <p className="text-xs leading-relaxed break-words" style={{ color: "var(--studio-ink-secondary)" }}>
              {error.message || String(error)}
            </p>
          </div>
          <button
            type="button"
            onClick={this.handleReset}
            className="studio-btn inline-flex items-center justify-center gap-2 px-4 py-2 rounded-lg text-xs font-semibold"
            style={{ background: "var(--studio-accent)", color: "#ffffff" }}
          >
            <RotateCcw className="w-3.5 h-3.5" />
            {t.reload}
          </button>
        </div>
      </div>
    );
  }
}
