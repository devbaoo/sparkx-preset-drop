import React from "react";
import {
  ArrowRight,
  Box,
  CheckCircle2,
  AlertTriangle,
  Layers,
  Palette,
  Scissors,
  Sliders,
} from "lucide-react";
import type { Lang, LoadModelResponse, WorkflowTab } from "../lib/types";
import { archetypeLabel, COPY, formatNumber, formatVnd, formatHours } from "../lib/i18n";
import { StatusBadge, StudioButton } from "../components/StudioPrimitives";

interface AnalyzeTabProps {
  model: LoadModelResponse;
  lang: Lang;
  onNavigate: (tab: WorkflowTab) => void;
}

export const AnalyzeTab: React.FC<AnalyzeTabProps> = ({ model, lang, onNavigate }) => {
  const t = COPY[lang].analyze;
  const a = model.analysis;
  const m = model.mesh_summary;

  const sx = a ? (a.bbox_mm?.x ?? a.bbox_mm?.size_x ?? m.bbox_mm[0]) : m.bbox_mm[0];
  const sy = a ? (a.bbox_mm?.y ?? a.bbox_mm?.size_y ?? m.bbox_mm[1]) : m.bbox_mm[1];
  const sz = a ? (a.bbox_mm?.z ?? a.bbox_mm?.size_z ?? m.bbox_mm[2]) : m.bbox_mm[2];
  const fits = sx <= 260 && sy <= 260 && sz <= 255;

  return (
    <div className="space-y-5">
      {/* Classification Verdict */}
      {a ? (
        <div
          className="p-4 rounded-xl border space-y-3"
          style={{
            background: "var(--studio-well)",
            borderColor: "var(--studio-border)",
          }}
        >
          <div className="flex items-start justify-between gap-3">
            <div>
              <h2 className="font-display text-base font-semibold" style={{ color: "var(--studio-ink)" }}>
                {archetypeLabel(a.classification.archetype, lang)}
              </h2>
              <p className="text-xs mt-0.5" style={{ color: "var(--studio-ink-secondary)" }}>
                {model.bundle?.effective.preset_name ?? model.file_name}
              </p>
            </div>
            <StatusBadge tone="ok">
              {Math.round(a.classification.confidence * 100)}% {t.confidence}
            </StatusBadge>
          </div>

          {a.classification.reasons.length > 0 && (
            <ul className="space-y-1.5 pt-1 border-t" style={{ borderColor: "var(--studio-border)" }}>
              {a.classification.reasons.slice(0, 4).map((r, i) => (
                <li
                  key={i}
                  className="text-xs flex items-start gap-2 leading-relaxed"
                  style={{ color: "var(--studio-ink-secondary)" }}
                >
                  <span
                    className="w-1.5 h-1.5 rounded-full mt-1.5 shrink-0"
                    style={{ background: "var(--studio-accent)" }}
                  />
                  <span>{r}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : (
        <div
          className="p-3.5 rounded-xl border text-xs leading-relaxed"
          style={{
            background: "var(--studio-well)",
            borderColor: "var(--studio-border)",
            color: "var(--studio-ink-secondary)",
          }}
        >
          {t.stlNotice}
        </div>
      )}

      {/* Key Geometry Specs — crisp 2x2 hairline grid, no nested cards */}
      <div
        className="grid grid-cols-2 rounded-xl border overflow-hidden"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="p-3.5 border-r border-b" style={{ borderColor: "var(--studio-border)" }}>
          <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
            {t.dimensions}
          </div>
          <div className="font-mono-num text-[15px] font-semibold mt-1" style={{ color: "var(--studio-ink)" }}>
            {Math.round(sx)} × {Math.round(sy)} × {Math.round(sz)}
            <span className="text-[11px] font-normal ml-1" style={{ color: "var(--studio-ink-muted)" }}>
              mm
            </span>
          </div>
        </div>

        <div className="p-3.5 border-b" style={{ borderColor: "var(--studio-border)" }}>
          <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
            {t.volume}
          </div>
          <div className="font-mono-num text-[15px] font-semibold mt-1" style={{ color: "var(--studio-ink)" }}>
            {formatNumber(a ? a.volume_cm3 : m.volume_cm3, 1)}
            <span className="text-[11px] font-normal ml-1" style={{ color: "var(--studio-ink-muted)" }}>
              cm³
            </span>
          </div>
        </div>

        <div className="p-3.5 border-r" style={{ borderColor: "var(--studio-border)" }}>
          <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
            {t.overhang}
          </div>
          <div className="font-mono-num text-[15px] font-semibold mt-1" style={{ color: "var(--studio-ink)" }}>
            {a
              ? Math.round(
                  a.overhangs?.area_over_55_mm2 ??
                    ((a.overhangs?.true_overhang_55_65_mm2 ?? 0) +
                      (a.overhangs?.true_overhang_65_plus_mm2 ?? 0)),
                ).toLocaleString("en-US")
              : "—"}
            {a && (
              <span className="text-[11px] font-normal ml-1" style={{ color: "var(--studio-ink-muted)" }}>
                mm²
              </span>
            )}
          </div>
        </div>

        <div className="p-3.5">
          <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
            {t.colors}
          </div>
          <div className="font-mono-num text-[15px] font-semibold mt-1" style={{ color: "var(--studio-ink)" }}>
            {a ? (a.color_analysis?.body_or_extruder_count ?? a.colors?.distinct_colors ?? 1) : 1}
            <span className="text-[11px] font-normal ml-1.5" style={{ color: "var(--studio-ink-muted)" }}>
              {a
                ? `${a.color_analysis?.estimated_swaps ?? a.colors?.estimated_swaps ?? 0} ${t.swaps}`
                : t.meshOnly}
            </span>
          </div>
        </div>
      </div>

      {/* Build plate & mesh integrity strip */}
      <div className="space-y-2">
        <div
          className="flex items-center gap-2.5 px-3.5 py-2.5 rounded-xl border text-xs font-medium"
          style={{
            background: fits ? "var(--studio-ok-soft)" : "var(--studio-warn-soft)",
            borderColor: "transparent",
            color: fits ? "var(--studio-ok)" : "var(--studio-warn)",
          }}
        >
          {fits ? <CheckCircle2 className="w-4 h-4 shrink-0" /> : <AlertTriangle className="w-4 h-4 shrink-0" />}
          <span>{fits ? t.fitsPlate : t.exceedsPlate}</span>
        </div>

        <div className="flex flex-wrap items-center gap-2 pt-1">
          <StatusBadge tone={m.all_watertight ? "ok" : "warn"}>
            <Box className="w-3 h-3" />
            {m.all_watertight ? t.watertight : t.openMesh}
          </StatusBadge>
          <StatusBadge tone="neutral">
            <Layers className="w-3 h-3" />
            <span className="font-mono-num">{m.total_triangles.toLocaleString("en-US")}</span> {t.triangles}
          </StatusBadge>
          <StatusBadge tone="neutral">
            <Palette className="w-3 h-3" />
            <span className="font-mono-num">{m.part_count}</span> {t.parts}
          </StatusBadge>
        </div>
      </div>

      {/* Quick Cost Snapshot */}
      <div
        className="flex items-center justify-between gap-2 px-3.5 py-3 rounded-xl border"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="min-w-0">
          <div className="text-[11.5px]" style={{ color: "var(--studio-ink-muted)" }}>
            {t.quickEstimate}
          </div>
          <div className="font-mono-num text-sm font-semibold mt-0.5" style={{ color: "var(--studio-ink)" }}>
            {formatVnd(model.cost.total_vnd)}
            <span className="text-xs font-normal ml-2" style={{ color: "var(--studio-ink-secondary)" }}>
              · {formatNumber(model.cost.filament_g, 1)} g · {formatHours(model.cost.print_hours, lang)}
            </span>
          </div>
        </div>
        <button
          type="button"
          onClick={() => onNavigate("cost")}
          aria-label={t.openCost}
          title={t.openCost}
          className="studio-btn p-1.5 rounded-lg shrink-0"
          style={{ color: "var(--studio-ink-secondary)" }}
        >
          <ArrowRight className="w-4 h-4" />
        </button>
      </div>

      {/* Next step CTAs */}
      <div className="grid grid-cols-2 gap-2.5 pt-1 [&>button]:leading-tight [&>button]:text-center">
        <StudioButton variant="primary" onClick={() => onNavigate("preset")}>
          <Sliders className="w-3.5 h-3.5" />
          {t.goPreset}
        </StudioButton>
        <StudioButton variant="secondary" onClick={() => onNavigate("split")}>
          <Scissors className="w-3.5 h-3.5" />
          {t.goSplit}
        </StudioButton>
      </div>
    </div>
  );
};
