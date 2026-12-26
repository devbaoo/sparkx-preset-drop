import React from 'react';
import { ArrowUpDown } from 'lucide-react';
import { COPY, formatNumber } from '../lib/i18n';
import { bottomMmToOriginZ, normalToSphericalDeg, originZToBottomMm, sphericalDegToNormal } from '../lib/shortcuts';
import { SliderRow, ToggleSwitch } from '../components/StudioPrimitives';
import type { CutSpecDto } from '../lib/types';
import type { SplitTabProps } from './SplitTab';

type Vec3 = [number, number, number];

const fmtNum = (v: number, digits: number) => (Number.isFinite(v) ? v.toFixed(digits) : "0");

/** Numeric input that keeps the raw text while typing and only normalizes on blur. */
const NumField = React.forwardRef<
  HTMLInputElement,
  { label: string; value: number; digits?: number; onCommit: (v: number) => void }
>(({ label, value, digits = 1, onCommit }, ref) => {
  const [text, setText] = React.useState(fmtNum(value, digits));
  const focused = React.useRef(false);
  React.useEffect(() => {
    if (!focused.current) setText(fmtNum(value, digits));
  }, [value, digits]);
  return (
    <label className="block min-w-0">
      <span className="text-[10.5px] block leading-tight mb-0.5" style={{ color: "var(--studio-ink-secondary)" }}>
        {label}
      </span>
      <input
        ref={ref}
        type="text"
        inputMode="decimal"
        value={text}
        onFocus={(e) => {
          focused.current = true;
          e.currentTarget.select();
        }}
        onChange={(e) => {
          setText(e.target.value);
          const n = Number(e.target.value.replace(",", "."));
          if (e.target.value.trim() !== "" && Number.isFinite(n)) onCommit(n);
        }}
        onBlur={() => {
          focused.current = false;
          setText(fmtNum(value, digits));
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") e.currentTarget.blur();
        }}
        className="font-mono-num w-full px-2 py-1 rounded-lg border text-xs"
        style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border)", color: "var(--studio-ink)" }}
      />
    </label>
  );
});
NumField.displayName = "NumField";

const AXES: Record<string, Vec3> = { z: [0, 0, 1], x: [1, 0, 0], y: [0, 1, 0] };

/** Dominant axis index and tilt (deg) of a normal away from that axis. */
function axisTilt(n: Vec3): { k: number; tilt: number } {
  const k = [0, 1, 2].reduce((m, i) => (Math.abs(n[i]) > Math.abs(n[m]) ? i : m), 0);
  const len = Math.hypot(...n) || 1;
  const c = Math.min(1, Math.abs(n[k]) / len);
  return { k, tilt: Math.round((Math.acos(c) * 180) / Math.PI) };
}

export function PlaneEditor({ lang, modelBounds, onUpdateCut, focusTransformSeq = 0, selected }:
  Pick<SplitTabProps, 'lang' | 'modelBounds' | 'onUpdateCut' | 'focusTransformSeq'> & { selected: CutSpecDto }) {
  const t = COPY[lang].split;
  const sc = COPY[lang].solidcraft;
  const zRef = React.useRef<HTMLInputElement>(null);
  const azimuthRef = React.useRef<{ id: number | null; deg: number }>({ id: null, deg: 0 });
  React.useEffect(() => {
    if (focusTransformSeq > 0) zRef.current?.focus();
  }, [focusTransformSeq]);
  const label = { color: "var(--studio-ink-secondary)" };


  const chips: { axis: string; title: string }[] = [
    { axis: "z", title: t.axisZ },
    { axis: "x", title: t.axisX },
    { axis: "y", title: t.axisY },
  ];

  const dec = axisTilt(selected.normal);

  const setNormal = (n: Vec3) => {
    if (!selected) return;
    onUpdateCut(selected.id, { normal: n });
  };

  if (azimuthRef.current.id !== (selected?.id ?? null)) azimuthRef.current = { id: selected?.id ?? null, deg: 0 };
  const sph = normalToSphericalDeg(selected.normal, azimuthRef.current.deg);
  if (sph && sph.tiltDeg > 0.01 && sph.tiltDeg < 179.99) azimuthRef.current.deg = sph.azimuthDeg;
  const minZ = modelBounds.min[2];
  const setOrigin = (i: 0 | 1 | 2, v: number) => {
    if (!selected || !Number.isFinite(v)) return;
    const o: Vec3 = [...selected.origin];
    o[i] = v;
    onUpdateCut(selected.id, { origin: o });
  };
  const setAngles = (tilt: number, az: number) => {
    if (!selected || !Number.isFinite(tilt) || !Number.isFinite(az)) return;
    azimuthRef.current.deg = az;
    onUpdateCut(selected.id, { normal: sphericalDegToNormal(Math.min(180, Math.max(0, tilt)), az) });
  };
  const nudge = (d: number) => {
    if (!selected) return;
    const len = Math.hypot(...selected.normal);
    if (!(len > 1e-9)) return;
    const o = selected.origin.map((v, i) => v + (selected.normal[i] / len) * d) as Vec3;
    onUpdateCut(selected.id, { origin: o });
  };

  return (
    <section className="space-y-4">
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

      {sph && (
        <div className="space-y-2">
          <span className="text-xs font-semibold block" style={{ color: "var(--studio-ink)" }}>
            {sc.transform}
          </span>
          <div className="grid grid-cols-3 gap-1.5">
            <NumField label={sc.xMm} value={selected.origin[0]} onCommit={(v) => setOrigin(0, v)} />
            <NumField label={sc.yMm} value={selected.origin[1]} onCommit={(v) => setOrigin(1, v)} />
            <NumField
              ref={zRef}
              label={sc.zFromBottomMm}
              value={originZToBottomMm(selected.origin[2], minZ)}
              onCommit={(v) => setOrigin(2, bottomMmToOriginZ(v, minZ))}
            />
          </div>
          <div className="grid grid-cols-2 gap-1.5">
            <NumField label={sc.tiltDeg} value={sph.tiltDeg} onCommit={(v) => setAngles(v, azimuthRef.current.deg)} />
            <NumField label={sc.azimuthDeg} value={sph.azimuthDeg} onCommit={(v) => setAngles(sph.tiltDeg, v)} />
          </div>
          <div className="grid grid-cols-2 gap-1.5" title={sc.nudgeNormal}>
            {[-1, 1].map((d) => (
              <button
                key={d}
                type="button"
                onClick={() => nudge(d)}
                className="studio-btn px-2 py-1.5 rounded-lg border text-[11px] font-medium font-mono-num"
                style={{ background: "var(--studio-surface)", borderColor: "var(--studio-border)", color: "var(--studio-ink)" }}
              >
                {d > 0 ? "+1 mm" : "−1 mm"}
              </button>
            ))}
          </div>
        </div>
      )}

      <ToggleSwitch
        checked={selected.radius_mm != null}
        onChange={(on) => onUpdateCut(selected.id, { radius_mm: on ? 20 : null })}
        label={t.zoneOnly}
      />
      {!selected.closed_contour && selected.radius_mm != null && (
        <div className="space-y-1.5">
          <SliderRow
            label={t.zoneRadius}
            valueLabel={`${formatNumber(selected.radius_mm, 0)} mm`}
            min={4}
            max={120}
            step={1}
            value={Math.min(120, Math.max(4, selected.radius_mm))}
            onChange={(radius_mm) => onUpdateCut(selected.id, { radius_mm })}
          />
          <NumField
            label={`${t.zoneRadius} (mm)`}
            value={selected.radius_mm}
            onCommit={(v) => onUpdateCut(selected.id, { radius_mm: Math.min(120, Math.max(4, v)) })}
          />
        </div>
      )}
    </section>
  );
}
