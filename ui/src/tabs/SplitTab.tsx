import React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Crosshair,
  Download,
  ExternalLink,
  Scissors,
  Sparkles,
  Trash2,
} from "lucide-react";
import type {
  CutSpecDto,
  Lang,
  MultiSplitResponseDto,
  SplitRequestDto,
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
  pickMode: boolean;
  result: MultiSplitResponseDto | null;
  splitting: boolean;
  lang: Lang;
  onUpdateParams: (patch: Partial<SplitRequestDto>) => void;
  onTogglePick: () => void;
  onAutoSuggest: () => void;
  onSelectCut: (id: number) => void;
  onUpdateCut: (id: number, patch: Partial<CutSpecDto>) => void;
  onRemoveCut: (id: number) => void;
  onRunMultiSplit: () => void;
  onExport3mf: () => void;
  onOpenSolidcraft: () => void;
}

type Vec3 = [number, number, number];

const AXES: Record<string, Vec3> = { z: [0, 0, 1], x: [1, 0, 0], y: [0, 1, 0] };
// dominant axis index -> [u, v] tilt axes
const TILT_AXES: Record<number, [number, number]> = { 0: [1, 2], 1: [0, 2], 2: [0, 1] };

function decompose(n: Vec3): { k: number; sign: number; a: number; b: number } {
  const k = [0, 1, 2].reduce((m, i) => (Math.abs(n[i]) > Math.abs(n[m]) ? i : m), 0);
  const sign = n[k] < 0 ? -1 : 1;
  const [u, v] = TILT_AXES[k];
  const d = Math.abs(n[k]) || 1e-6;
  const deg = (x: number) => Math.round((Math.atan(x / d) * 180) / Math.PI);
  return { k, sign, a: deg(sign * n[u]), b: deg(sign * n[v]) };
}

function compose(k: number, sign: number, aDeg: number, bDeg: number): Vec3 {
  const [u, v] = TILT_AXES[k];
  const n: Vec3 = [0, 0, 0];
  n[k] = 1;
  n[u] = Math.tan((aDeg * Math.PI) / 180);
  n[v] = Math.tan((bDeg * Math.PI) / 180);
  const len = Math.hypot(...n);
  return [(sign * n[0]) / len, (sign * n[1]) / len, (sign * n[2]) / len];
}

export const SplitTab: React.FC<SplitTabProps> = ({
  params,
  cuts,
  selectedCutId,
  pickMode,
  result,
  splitting,
  lang,
  onUpdateParams,
  onTogglePick,
  onAutoSuggest,
  onSelectCut,
  onUpdateCut,
  onRemoveCut,
  onRunMultiSplit,
  onExport3mf,
  onOpenSolidcraft,
}) => {
  const t = COPY[lang].split;
  const vi = lang === "vi";
  const enabledCount = cuts.filter((c) => c.enabled).length;
  const selected = cuts.find((c) => c.id === selectedCutId) ?? null;
  const label = { color: "var(--studio-ink-secondary)" };

  const joints: { id: CutSpecDto["joint"]; title: string; desc: string }[] = [
    { id: "tapered", title: t.tapered, desc: t.taperedDesc },
    { id: "keyed", title: t.keyed, desc: t.keyedDesc },
    { id: "dovetail", title: t.dovetail, desc: t.dovetailDesc },
  ];

  const chips: { axis: string; title: string }[] = [
    { axis: "z", title: vi ? "Ngang (Cổ/Eo)" : "Horizontal (Neck/Waist)" },
    { axis: "x", title: vi ? "Dọc (Vai/Tay)" : "Vertical (Shoulder/Arm)" },
    { axis: "y", title: vi ? "Trước/Sau" : "Front/Back" },
  ];

  const dec = selected ? decompose(selected.normal) : null;

  return (
    <div className="space-y-5">
      {/* Primary actions */}
      <div className="grid grid-cols-2 gap-2">
        <button
          type="button"
          onClick={onTogglePick}
          aria-pressed={pickMode}
          className="studio-btn flex items-center justify-center gap-1.5 px-3 py-2.5 rounded-xl border text-[13px] font-semibold"
          style={{
            background: pickMode ? "var(--studio-accent)" : "var(--studio-accent-soft)",
            borderColor: "var(--studio-accent)",
            color: pickMode ? "#ffffff" : "var(--studio-accent-ink)",
          }}
        >
          <Crosshair className="w-4 h-4" />
          {vi ? "Chạm lên 3D" : "Click on 3D"}
        </button>
        <StudioButton variant="secondary" onClick={onAutoSuggest}>
          <Sparkles className="w-4 h-4" />
          {vi ? "Tự động gợi ý" : "Auto suggest"}
        </StudioButton>
      </div>

      {/* Cut list */}
      {cuts.length === 0 ? (
        <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
          {vi
            ? "Bấm 'Chạm lên 3D' rồi click vào vai/cổ/tay trên mô hình, hoặc bấm 'Tự động gợi ý'."
            : "Press 'Click on 3D' then click the shoulder/neck/arm on the model, or press 'Auto suggest'."}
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
                  aria-label={vi ? "Bật/tắt nhát cắt" : "Enable cut"}
                  className="w-4 h-4 shrink-0"
                  style={{ accentColor: "var(--studio-accent)" }}
                />
                <span className="flex-1 min-w-0 truncate text-xs font-semibold" style={{ color: "var(--studio-ink)" }}>
                  {c.label || `${vi ? "Vùng cắt" : "Cut"} #${c.id}`}
                </span>
                <span
                  className="font-mono-num text-[10.5px] px-1.5 py-0.5 rounded-full shrink-0"
                  style={{ background: "var(--studio-well)", color: "var(--studio-ink-secondary)" }}
                >
                  {c.radius_mm != null
                    ? `${vi ? "Vùng" : "Zone"} R=${formatNumber(c.radius_mm, 0)}mm`
                    : vi
                      ? "Toàn phần"
                      : "Full"}
                </span>
                <button
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onRemoveCut(c.id);
                  }}
                  aria-label={vi ? "Xóa" : "Remove"}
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
            <span className="text-xs font-medium block" style={label}>
              {vi ? "Hướng mặt cắt" : "Cut direction"}
            </span>
            <div className="grid grid-cols-3 gap-1.5">
              {chips.map((ch) => {
                const on = dec.k === AXES[ch.axis].findIndex((v) => v === 1) && dec.a === 0 && dec.b === 0;
                return (
                  <button
                    key={ch.axis}
                    type="button"
                    onClick={() => onUpdateCut(selected.id, { normal: AXES[ch.axis] })}
                    className="studio-btn px-1.5 py-2 rounded-lg border text-[11px] font-medium leading-tight"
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

          <SliderRow
            label={vi ? "Nghiêng ngang" : "Tilt sideways"}
            valueLabel={`${dec.a}°`}
            min={-60}
            max={60}
            step={1}
            value={dec.a}
            onChange={(a) => onUpdateCut(selected.id, { normal: compose(dec.k, dec.sign, a, dec.b) })}
          />
          <SliderRow
            label={vi ? "Nghiêng dọc" : "Tilt forward"}
            valueLabel={`${dec.b}°`}
            min={-60}
            max={60}
            step={1}
            value={dec.b}
            onChange={(b) => onUpdateCut(selected.id, { normal: compose(dec.k, dec.sign, dec.a, b) })}
          />

          <ToggleSwitch
            checked={selected.radius_mm != null}
            onChange={(on) => onUpdateCut(selected.id, { radius_mm: on ? 20 : null })}
            label={
              vi
                ? "Chỉ cắt trong vòng tròn (không ăn sang thân)"
                : "Cut inside the circle only (don't bite into the body)"
            }
          />
          {selected.radius_mm != null && (
            <SliderRow
              label={vi ? "Bán kính vùng cắt" : "Cut zone radius"}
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
              {vi ? "Kiểu khớp nối" : "Joint style"}
            </span>
            <div className="grid grid-cols-3 gap-2">
              {joints.map((j) => {
                const on = selected.joint === j.id;
                return (
                  <button
                    key={j.id}
                    type="button"
                    onClick={() => onUpdateCut(selected.id, { joint: j.id })}
                    className="studio-btn p-2.5 rounded-xl border text-left"
                    style={{
                      background: on ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                      borderColor: on ? "var(--studio-accent)" : "var(--studio-border)",
                    }}
                  >
                    <div
                      className="text-xs font-semibold truncate"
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
        <ToggleSwitch
          checked={params.arrange_plate}
          onChange={(arrange_plate) => onUpdateParams({ arrange_plate })}
          label={vi ? "Tự xoay & xếp các mảnh lên bàn in" : "Auto-rotate & arrange parts on the plate"}
        />
      </div>

      <StudioButton
        variant="primary"
        className="w-full"
        disabled={splitting || enabledCount === 0}
        onClick={onRunMultiSplit}
      >
        <Scissors className="w-4 h-4" />
        {splitting
          ? t.splitting
          : vi
            ? `Cắt mô hình (${enabledCount} nhát)`
            : `Split model (${enabledCount} cuts)`}
      </StudioButton>

      {/* Post-split verification strip */}
      {result && (
        <div
          className="p-3.5 rounded-xl border space-y-3"
          style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-semibold" style={{ color: "var(--studio-ink)" }}>
              {result.part_count} {vi ? "mảnh" : "parts"}
            </span>
            <span className="font-mono-num text-[11.5px]" style={{ color: "var(--studio-accent-ink)" }}>
              {result.reports.reduce((n, r) => n + r.joints.length, 0)} {t.jointsPlaced}
            </span>
          </div>
          <div className="flex flex-wrap gap-1.5">
            <StatusBadge tone={result.all_watertight ? "ok" : "err"}>
              {result.all_watertight ? <CheckCircle2 className="w-3 h-3" /> : <AlertTriangle className="w-3 h-3" />}
              {vi ? "Tất cả kín khối (Watertight)" : "All watertight"}
            </StatusBadge>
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
          <div className="grid grid-cols-2 gap-2">
            <StudioButton variant="secondary" onClick={onExport3mf}>
              <Download className="w-4 h-4" />
              {vi ? "Xuất .3mf" : "Export .3mf"}
            </StudioButton>
            <StudioButton variant="secondary" onClick={onOpenSolidcraft}>
              <ExternalLink className="w-4 h-4" />
              {vi ? "Mở trong SolidCraft" : "Open in SolidCraft"}
            </StudioButton>
          </div>
        </div>
      )}
    </div>
  );
};
