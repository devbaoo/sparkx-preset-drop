import React from "react";
import {
  AlertTriangle,
  ArrowUpDown,
  CheckCircle2,
  Crosshair,
  Palette,
  Download,
  ExternalLink,
  PenTool,
  Plus,
  Rotate3d,
  Scissors,
  Sparkles,
  Trash2,
  Undo2,
} from "lucide-react";
import type {
  CutSpecDto,
  Lang,
  MultiSplitResponseDto,
  SmallPatchPolicy,
  SplitRequestDto,
  ViewportTool,
} from "../lib/types";
import { COPY } from "../lib/i18n";
import { formatNumber } from "../lib/i18n";
import {
  SliderRow,
  StatusBadge,
  StudioButton,
  ToggleSwitch,
} from "../components/StudioPrimitives";

interface SplitTabProps {
  params: SplitRequestDto;
  cuts: CutSpecDto[];
  selectedCutId: number | null;
  tool: ViewportTool;
  modelBounds: { min: [number, number, number]; max: [number, number, number] };
  canUndo: boolean;
  result: MultiSplitResponseDto | null;
  splitting: boolean;
  colorCount?: number;
  smallPatchPolicy: SmallPatchPolicy;
  onChangeSmallPatchPolicy: (p: SmallPatchPolicy) => void;
  onSplitByColor: () => void;
  lang: Lang;
  onUpdateParams: (patch: Partial<SplitRequestDto>) => void;
  onSetTool: (t: ViewportTool) => void;
  onAddPlane: () => void;
  onUndo: () => void;
  onClearCuts: () => void;
  onAutoSuggest: () => void;
  onSelectCut: (id: number) => void;
  onUpdateCut: (id: number, patch: Partial<CutSpecDto>) => void;
  onRemoveCut: (id: number) => void;
  onRunMultiSplit: () => void;
  exportSmooth: boolean;
  onChangeExportSmooth: (v: boolean) => void;
  onExport3mf: () => void;
  onOpenSolidcraft: () => void;
}

type Vec3 = [number, number, number];

const AXES: Record<string, Vec3> = { z: [0, 0, 1], x: [1, 0, 0], y: [0, 1, 0] };

/** Dominant axis index and tilt (deg) of a normal away from that axis. */
function axisTilt(n: Vec3): { k: number; tilt: number } {
  const k = [0, 1, 2].reduce((m, i) => (Math.abs(n[i]) > Math.abs(n[m]) ? i : m), 0);
  const len = Math.hypot(...n) || 1;
  const c = Math.min(1, Math.abs(n[k]) / len);
  return { k, tilt: Math.round((Math.acos(c) * 180) / Math.PI) };
}


export const SplitTab: React.FC<SplitTabProps> = ({
  params,
  cuts,
  selectedCutId,
  tool,
  canUndo,
  result,
  splitting,
  colorCount,
  smallPatchPolicy,
  onChangeSmallPatchPolicy,
  onSplitByColor,
  lang,
  onUpdateParams,
  onSetTool,
  onAddPlane,
  onUndo,
  onClearCuts,
  onAutoSuggest,
  onSelectCut,
  onUpdateCut,
  onRemoveCut,
  onRunMultiSplit,
  exportSmooth,
  onChangeExportSmooth,
  onExport3mf,
  onOpenSolidcraft,
}) => {
  const t = COPY[lang].split;
  const enabledCount = cuts.filter((c) => c.enabled).length;
  const selected = cuts.find((c) => c.id === selectedCutId) ?? null;
  const label = { color: "var(--studio-ink-secondary)" };

  const joints: { id: CutSpecDto["joint"]; title: string; desc: string }[] = [
    { id: "tapered", title: t.tapered, desc: t.taperedDesc },
    { id: "keyed", title: t.keyed, desc: t.keyedDesc },
    { id: "dovetail", title: t.dovetail, desc: t.dovetailDesc },
  ];

  const chips: { axis: string; title: string }[] = [
    { axis: "z", title: t.axisZ },
    { axis: "x", title: t.axisX },
    { axis: "y", title: t.axisY },
  ];

  const dec = selected ? axisTilt(selected.normal) : null;

  const setNormal = (n: Vec3) => {
    if (!selected) return;
    onUpdateCut(selected.id, { normal: n });
  };

  const tools: { id: ViewportTool; title: string; icon: React.ReactNode }[] = [
    { id: "orbit", title: t.toolOrbit, icon: <Rotate3d className="w-4 h-4" /> },
    { id: "pick", title: t.toolPick, icon: <Crosshair className="w-4 h-4" /> },
    { id: "brush", title: t.toolBrush, icon: <PenTool className="w-4 h-4" /> },
  ];

  const reports = result?.reports ?? [];
  const withJoints = reports.filter((r) => r.joints.length > 0);
  const maxOf = (xs: number[]) => (xs.length ? Math.max(...xs) : null);
  const minOf = (xs: number[]) => (xs.length ? Math.min(...xs) : null);
  const metrics: { label: string; value: number | null; unit: string; digits: number }[] = [
    { label: t.mVolErr, value: maxOf(reports.map((r) => Math.abs(r.volume_error_pct))), unit: "%", digits: 2 },
    { label: t.mMinWall, value: minOf(withJoints.map((r) => r.min_measured_wall_mm)), unit: "mm", digits: 2 },
    { label: t.mCapGap, value: maxOf(reports.map((r) => r.cap_gap_mm)), unit: "mm", digits: 3 },
    { label: t.mInterlock, value: minOf(withJoints.map((r) => r.interlock_depth_mm)), unit: "mm", digits: 1 },
    { label: t.mRadial, value: minOf(withJoints.map((r) => r.measured_radial_clear_mm)), unit: "mm", digits: 2 },
    { label: t.mAxial, value: minOf(withJoints.map((r) => r.measured_axial_clear_mm)), unit: "mm", digits: 2 },
  ];

  return (
    <div className="space-y-5">
      {/* Tool switcher */}
      <div className="grid grid-cols-3 gap-1 p-1 rounded-xl" style={{ background: "var(--studio-well)" }}>
        {tools.map((tl) => {
          const on = tool === tl.id;
          return (
            <button
              key={tl.id}
              type="button"
              onClick={() => onSetTool(tl.id)}
              aria-pressed={on}
              className="studio-btn flex items-center justify-center gap-1.5 px-1.5 py-2 rounded-lg text-[11.5px] font-semibold leading-tight"
              style={{
                background: on ? "var(--studio-accent)" : "transparent",
                color: on ? "#ffffff" : "var(--studio-ink-secondary)",
              }}
            >
              {tl.icon}
              {tl.title}
            </button>
          );
        })}
      </div>

      {(colorCount ?? 1) >= 2 && (
        <div
          className="p-3 rounded-xl border text-xs leading-relaxed flex items-start gap-2"
          style={{ background: "var(--studio-accent-soft)", borderColor: "var(--studio-accent)", color: "var(--studio-accent-ink)" }}
        >
          <Palette className="w-4 h-4 shrink-0 mt-0.5" />
          <span>{t.multicolorHint(colorCount!)}</span>
        </div>
      )}

      {/* Primary actions */}
      <div className="grid grid-cols-2 gap-2">
        <StudioButton variant="secondary" onClick={onAutoSuggest}>
          <Sparkles className="w-4 h-4" />
          {t.autoSuggest}
        </StudioButton>
        <StudioButton
          variant={(colorCount ?? 1) >= 2 ? "primary" : "secondary"}
          disabled={splitting || (colorCount ?? 1) < 2}
          onClick={onSplitByColor}
        >
          <Palette className="w-4 h-4" />
          {t.splitByColor}
        </StudioButton>
        <StudioButton variant="secondary" onClick={onAddPlane}>
          <Plus className="w-4 h-4" />
          {t.addPlane}
        </StudioButton>
        <StudioButton variant="secondary" disabled={!canUndo} onClick={onUndo}>
          <Undo2 className="w-4 h-4" />
          {t.undo}
        </StudioButton>
        <StudioButton variant="secondary" disabled={cuts.length === 0} onClick={onClearCuts}>
          <Trash2 className="w-4 h-4" />
          {t.clear}
        </StudioButton>
      </div>

      {/* Cut list */}
      {cuts.length === 0 ? (
        <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
          {t.emptyCuts}
        </p>
      ) : (
        <div className="space-y-1.5">
          {cuts.map((c) => {
            const active = c.id === selectedCutId;
            return (
              <div
                key={c.id}
                role="button"
                tabIndex={0}
                onClick={() => onSelectCut(c.id)}
                onKeyDown={(e) => {
                  if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    onSelectCut(c.id);
                  }
                }}
                className="studio-btn flex items-center gap-2.5 px-2.5 py-2 rounded-xl border cursor-pointer"
                style={{
                  background: active ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                  borderColor: active ? "var(--studio-accent)" : "var(--studio-border)",
                  opacity: c.enabled ? 1 : 0.55,
                }}
              >
                <input
                  type="checkbox"
                  checked={c.enabled}
                  onClick={(e) => e.stopPropagation()}
                  onChange={(e) => onUpdateCut(c.id, { enabled: e.target.checked })}
                  aria-label={t.toggleCut}
                  className="w-4 h-4 shrink-0"
                  style={{ accentColor: "var(--studio-accent)" }}
                />
                <span className="flex-1 min-w-0 text-xs font-semibold leading-tight break-words" style={{ color: "var(--studio-ink)" }}>
                  {c.label || `${COPY[lang].cutLabel.zone} #${c.id}`}
                </span>
                <span
                  className="font-mono-num text-[10.5px] px-1.5 py-0.5 rounded-full shrink-0"
                  style={{ background: "var(--studio-well)", color: "var(--studio-ink-secondary)" }}
                >
                  {c.closed_contour ? t.contour : c.radius_mm != null ? `${t.zone} R=${formatNumber(c.radius_mm, 0)}mm` : t.full}
                </span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onRemoveCut(c.id);
                  }}
                  aria-label={t.remove}
                  className="studio-btn p-1 rounded-md shrink-0"
                  style={{ color: "var(--studio-ink-muted)" }}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            );
          })}
        </div>
      )}

      {/* Selected cut editor */}
      {selected && dec && (
        <div
          className="p-3.5 rounded-xl border space-y-4"
          style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
        >
          <div className="space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-semibold block" style={{ color: "var(--studio-ink)" }}>
                {t.cutOrientation}
              </span>
              <button
                type="button"
                onClick={() =>
                  setNormal([-selected.normal[0], -selected.normal[1], -selected.normal[2]])
                }
                className="studio-btn flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] font-medium"
                style={{
                  background: "var(--studio-surface)",
                  borderColor: "var(--studio-border)",
                  color: "var(--studio-ink)",
                }}
              >
                <ArrowUpDown className="w-3.5 h-3.5" />
                {t.flip}
              </button>
            </div>
            <div className="font-mono-num text-[11px]" style={label}>
              {t.originLabel}: {selected.origin.map((v) => formatNumber(v, 1)).join(", ")} mm · {t.tiltLabel}: {dec.tilt}°
            </div>
            <p className="text-[10.5px] leading-snug" style={{ color: "var(--studio-ink-muted)" }}>
              {t.direct3dHint}
            </p>
            <div className="grid grid-cols-3 gap-1.5">
              {chips.map((ch) => {
                const on = dec.k === AXES[ch.axis].findIndex((v) => v === 1) && dec.tilt === 0;
                return (
                  <button
                    key={ch.axis}
                    type="button"
                    onClick={() => setNormal(AXES[ch.axis])}
                    className="studio-btn min-w-0 px-1.5 py-2 rounded-lg border text-[11px] font-medium leading-tight break-words"
                    style={{
                      background: on ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                      borderColor: on ? "var(--studio-accent)" : "var(--studio-border)",
                      color: on ? "var(--studio-accent-ink)" : "var(--studio-ink)",
                    }}
                  >
                    {ch.title}
                  </button>
                );
              })}
            </div>
          </div>

          <ToggleSwitch
            checked={selected.radius_mm != null}
            onChange={(on) => onUpdateCut(selected.id, { radius_mm: on ? 20 : null })}
            label={t.zoneOnly}
          />
          {!selected.closed_contour && selected.radius_mm != null && (
            <SliderRow
              label={t.zoneRadius}
              valueLabel={`${formatNumber(selected.radius_mm, 0)} mm`}
              min={8}
              max={80}
              step={1}
              value={Math.min(80, Math.max(8, selected.radius_mm))}
              onChange={(radius_mm) => onUpdateCut(selected.id, { radius_mm })}
            />
          )}

          <div className="space-y-1.5">
            <span className="text-xs font-medium block" style={label}>
              {t.jointStyle}
            </span>
            <div className="grid grid-cols-3 gap-2">
              {joints.map((j) => {
                const on = selected.joint === j.id;
                return (
                  <button
                    key={j.id}
                    type="button"
                    aria-pressed={on}
                    onClick={() => onUpdateCut(selected.id, { joint: j.id })}
                    className="studio-btn min-w-0 p-2.5 rounded-xl border text-left"
                    style={{
                      background: on ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                      borderColor: on ? "var(--studio-accent)" : "var(--studio-border)",
                    }}
                  >
                    <div
                      className="text-xs font-semibold leading-tight break-words"
                      style={{ color: on ? "var(--studio-accent-ink)" : "var(--studio-ink)" }}
                    >
                      {j.title}
                    </div>
                    <div className="text-[10.5px] mt-0.5 leading-snug" style={{ color: "var(--studio-ink-muted)" }}>
                      {j.desc}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        </div>
      )}

      {/* Shared settings */}
      <div className="space-y-3.5">
        <SliderRow
          label={t.radialClear}
          valueLabel={`${formatNumber(params.radial_clear, 2)} mm`}
          min={0.1}
          max={0.45}
          step={0.01}
          value={params.radial_clear}
          onChange={(radial_clear) => onUpdateParams({ radial_clear })}
        />
        <SliderRow
          label={t.axialClear}
          valueLabel={`${formatNumber(params.axial_clear, 2)} mm`}
          min={0.1}
          max={0.5}
          step={0.01}
          value={params.axial_clear}
          onChange={(axial_clear) => onUpdateParams({ axial_clear })}
        />
        <div className="space-y-1.5">
          <span className="text-xs font-medium block" style={label}>
            {t.smallPatchPolicy}
          </span>
          <div className="grid grid-cols-2 gap-1 p-0.5 rounded-lg" style={{ background: "var(--studio-well)" }}>
            {([
              ["separate_unjointed", t.separateUnjointed],
              ["merge_adjacent", t.mergeAdjacent],
            ] as const).map(([id, title]) => (
              <button
                key={id}
                type="button"
                aria-pressed={smallPatchPolicy === id}
                onClick={() => onChangeSmallPatchPolicy(id)}
                className="studio-btn px-2 py-1.5 rounded-md text-[11px] font-medium leading-tight"
                style={{
                  background: smallPatchPolicy === id ? "var(--studio-accent-soft)" : "transparent",
                  color: smallPatchPolicy === id ? "var(--studio-accent-ink)" : "var(--studio-ink-secondary)",
                }}
              >
                {title}
              </button>
            ))}
          </div>
        </div>
        <ToggleSwitch
          checked={params.arrange_plate}
          onChange={(arrange_plate) => onUpdateParams({ arrange_plate })}
          label={t.arrangeParts}
        />
      </div>

      <StudioButton
        variant="primary"
        className="w-full"
        disabled={splitting || enabledCount === 0}
        onClick={onRunMultiSplit}
      >
        <Scissors className="w-4 h-4" />
        {splitting ? t.splitting : t.runSplitN(enabledCount)}
      </StudioButton>

      {/* Post-split verification strip */}
      {result && (
        <div
          className="p-3.5 rounded-xl border space-y-3"
          style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-semibold" style={{ color: "var(--studio-ink)" }}>
              {result.part_count} {t.partsWord}
            </span>
            <span className="font-mono-num text-[11.5px]" style={{ color: "var(--studio-accent-ink)" }}>
              {result.reports.reduce((n, r) => n + r.joints.length, 0)} {t.jointsPlaced}
            </span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            <StatusBadge tone={result.all_watertight ? "ok" : "err"}>
              {result.all_watertight ? <CheckCircle2 className="w-3 h-3" /> : <AlertTriangle className="w-3 h-3" />}
              {t.allWatertight}
            </StatusBadge>
          </div>
          <div className="grid grid-cols-2 gap-1.5">
            {metrics.map((m) => (
              <div
                key={m.label}
                className="px-2.5 py-1.5 rounded-lg border"
                style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border)" }}
              >
                <div className="text-[10.5px] leading-tight" style={{ color: "var(--studio-ink-muted)" }}>
                  {m.label}
                </div>
                <div className="font-mono-num text-xs font-semibold" style={{ color: "var(--studio-ink)" }}>
                  {m.value == null ? "—" : `${formatNumber(m.value, m.digits)} ${m.unit}`}
                </div>
              </div>
            ))}
          </div>
          {result.warnings.length > 0 && (
            <div
              className="text-[11.5px] space-y-1 pt-1 border-t"
              style={{ borderColor: "var(--studio-border)", color: "var(--studio-warn)" }}
            >
              {result.warnings.map((w, i) => (
                <div key={i}>• {w}</div>
              ))}
            </div>
          )}
          <label className="flex items-center gap-2 text-[12px] cursor-pointer" style={label}>
            <input
              type="checkbox"
              checked={exportSmooth}
              onChange={(e) => onChangeExportSmooth(e.target.checked)}
            />
            {t.exportSmooth}
          </label>
          <div className="grid grid-cols-2 gap-2">
            <StudioButton variant="secondary" onClick={onExport3mf}>
              <Download className="w-4 h-4" />
              {t.export3mf}
            </StudioButton>
            <StudioButton variant="secondary" onClick={onOpenSolidcraft}>
              <ExternalLink className="w-4 h-4" />
              {t.openSolidcraft}
            </StudioButton>
          </div>
        </div>
      )}
    </div>
  );
};
