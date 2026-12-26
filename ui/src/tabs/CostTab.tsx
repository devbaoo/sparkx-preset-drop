import React, { useEffect, useState } from "react";
import { ChevronDown, ChevronUp, Cpu, Save, Zap } from "lucide-react";
import type {
  CatalogItemDto,
  CostBreakdown,
  EvnTariff,
  Lang,
  PowerSettings,
  PresetRequest,
} from "../lib/types";
import { COPY, formatHours, formatNumber, formatVnd } from "../lib/i18n";
import {
  SegmentedControl,
  SliderRow,
  StatusBadge,
  StudioButton,
} from "../components/StudioPrimitives";

interface CostTabProps {
  cost: CostBreakdown;
  req: PresetRequest;
  power: PowerSettings;
  catalog: CatalogItemDto[];
  evnEffective: string;
  slicerName: string | null;
  slicing: boolean;
  lang: Lang;
  onUpdateReq: (patch: Partial<PresetRequest>) => void;
  onUpdatePower: (patch: Partial<PowerSettings>) => void;
  onRunSlicer: () => void;
  onSavePrices: (prices: Record<string, number>) => void;
}

const EVN_TIERS: { id: string; tariff: EvnTariff; n: number | null; rate: string }[] = [
  { id: "Tier1", tariff: "Tier1", n: 1, rate: "1.901" },
  { id: "Tier2", tariff: "Tier2", n: 2, rate: "2.289" },
  { id: "Tier3", tariff: "Tier3", n: 3, rate: "2.894" },
  { id: "Tier4", tariff: "Tier4", n: 4, rate: "3.456" },
  { id: "Tier5", tariff: "Tier5", n: 5, rate: "3.844" },
  { id: "Commercial", tariff: "Commercial", n: null, rate: "3.117" },
];

export const CostTab: React.FC<CostTabProps> = ({
  cost,
  req,
  power,
  catalog,
  evnEffective,
  slicerName,
  slicing,
  lang,
  onUpdateReq,
  onUpdatePower,
  onRunSlicer,
  onSavePrices,
}) => {
  const t = COPY[lang].cost;
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [draftPrices, setDraftPrices] = useState<Record<string, number>>(() =>
    Object.fromEntries(catalog.map((c) => [c.id, c.current_vnd_per_kg])),
  );
  useEffect(() => {
    setDraftPrices(Object.fromEntries(catalog.map((c) => [c.id, c.current_vnd_per_kg])));
  }, [catalog]);

  const filRatio = cost.total_vnd > 0 ? Math.round((cost.filament_vnd / cost.total_vnd) * 100) : 85;
  const activeTierId = typeof power.tariff === "string" ? power.tariff : "Custom";

  return (
    <div className="space-y-5">
      {/* Primary Cost Summary — clean typographic hierarchy */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{
          background: "var(--studio-well)",
          borderColor: "var(--studio-border)",
        }}
      >
        <div className="flex items-start justify-between gap-2">
          <div>
            <div className="text-xs font-medium" style={{ color: "var(--studio-ink-secondary)" }}>
              {t.totalCost}
            </div>
            <div
              className="font-mono-num text-2xl font-bold tracking-tight mt-0.5"
              style={{ color: "var(--studio-ink)" }}
            >
              {formatVnd(cost.total_vnd)}
            </div>
          </div>
          <StatusBadge tone={cost.source === "Slicer" || cost.source === "SlicerMetadata3mf" ? "ok" : "accent"}>
            {cost.source === "Slicer"
              ? t.sourceSlicer
              : cost.source === "SlicerMetadata3mf"
                ? t.source3mf
                : cost.source === "Calibrated"
                  ? t.sourceCalibrated
                  : t.sourceEstimate}
          </StatusBadge>
        </div>

        {/* Filament vs Electricity proportion bar */}
        <div className="space-y-1.5">
          <div className="h-2 rounded-full overflow-hidden flex" style={{ background: "var(--studio-border)" }}>
            <div style={{ width: `${filRatio}%`, background: "var(--studio-accent)" }} />
            <div style={{ width: `${100 - filRatio}%`, background: "#52779b" }} />
          </div>
          <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 text-[11.5px]">
            <span className="flex items-center gap-1.5" style={{ color: "var(--studio-ink-secondary)" }}>
              <span className="w-2 h-2 rounded-full" style={{ background: "var(--studio-accent)" }} />
              {t.filament}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(cost.filament_vnd)}</strong>
            </span>
            <span className="flex items-center gap-1.5" style={{ color: "var(--studio-ink-secondary)" }}>
              <span className="w-2 h-2 rounded-full" style={{ background: "#52779b" }} />
              {t.electricity}: <strong className="font-mono-num text-[var(--studio-ink)]">{formatVnd(cost.power_vnd)}</strong>
            </span>
          </div>
        </div>

        {/* 3 crisp inline metrics */}
        <div
          className="grid grid-cols-3 gap-2 pt-2.5 border-t text-xs"
          style={{ borderColor: "var(--studio-border)" }}
        >
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.filament}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatNumber(cost.filament_g, 1)} g</div>
          </div>
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.printTime}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatHours(cost.print_hours, lang)}</div>
          </div>
          <div>
            <div className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
              {t.electricity}
            </div>
            <div className="font-mono-num font-semibold mt-0.5">{formatNumber(cost.kwh, 2)} kWh</div>
          </div>
        </div>
      </div>

      {/* Batch quantity */}
      <SliderRow
        label={t.batch}
        valueLabel={`${req.batch_qty}× (${formatVnd(cost.per_unit_vnd)} ${t.perUnitSuffix})`}
        min={1}
        max={20}
        step={1}
        value={req.batch_qty}
        onChange={(batch_qty) => onUpdateReq({ batch_qty })}
      />

      {/* Slicer CLI status */}
      <div
        className="flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-xl border text-xs"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <Cpu className="w-4 h-4 shrink-0" style={{ color: "var(--studio-ink-muted)" }} />
          <span className="truncate" style={{ color: "var(--studio-ink-secondary)" }}>
            {slicerName ? `${slicerName} CLI` : t.noSlicerCli}
          </span>
        </div>
        {slicerName && (
          <StudioButton size="sm" variant="secondary" disabled={slicing} onClick={onRunSlicer}>
            {slicing ? t.slicing : t.runSlicer}
          </StudioButton>
        )}
      </div>

      {/* EVN Electricity settings */}
      <div className="space-y-3.5 pt-1 border-t" style={{ borderColor: "var(--studio-border)" }}>
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-0.5">
          <span className="text-xs font-semibold flex items-center gap-1.5" style={{ color: "var(--studio-ink)" }}>
            <Zap className="w-3.5 h-3.5" style={{ color: "var(--studio-accent)" }} />
            {t.powerTitle}
          </span>
          <span className="text-[11px]" style={{ color: "var(--studio-ink-muted)" }}>
            {evnEffective}
          </span>
        </div>

        <SliderRow
          label={t.watts}
          valueLabel={`${Math.round(power.printer_watts)} W`}
          min={60}
          max={450}
          step={10}
          value={power.printer_watts}
          onChange={(printer_watts) => onUpdatePower({ printer_watts })}
        />

        {/* Clean 3x2 EVN tier grid — zero orphan wrap */}
        <div className="grid grid-cols-3 gap-1.5">
          {EVN_TIERS.map((tier) => {
            const active = activeTierId === tier.id;
            return (
              <button
                key={tier.id}
                type="button"
                onClick={() => onUpdatePower({ tariff: tier.tariff })}
                aria-pressed={active}
                className="studio-btn min-w-0 px-2 py-1.5 rounded-lg border text-left"
                style={{
                  background: active ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                  borderColor: active ? "var(--studio-accent)" : "var(--studio-border)",
                }}
              >
                <div
                  className="text-[11.5px] font-semibold leading-tight"
                  style={{ color: active ? "var(--studio-accent-ink)" : "var(--studio-ink)" }}
                >
                  {tier.n == null ? t.commercial : t.tier(tier.n)}
                </div>
                <div className="font-mono-num text-[10.5px] leading-tight break-words" style={{ color: "var(--studio-ink-muted)" }}>
                  {tier.rate} ₫/kWh
                </div>
              </button>
            );
          })}
        </div>

        <div className="space-y-1.5">
          <span className="text-xs font-medium block" style={{ color: "var(--studio-ink-secondary)" }}>
            {t.vat}
          </span>
          <SegmentedControl<string>
            compact
            options={[
              { value: "8", label: t.vat8 },
              { value: "10", label: t.vat10 },
              { value: "0", label: t.vat0 },
            ]}
            value={String(Math.round(power.vat_pct))}
            onChange={(v) => onUpdatePower({ vat_pct: Number(v) })}
          />
        </div>
      </div>

      {/* Collapsible 13-material VN filament price table */}
      <div className="border rounded-xl overflow-hidden" style={{ borderColor: "var(--studio-border)" }}>
        <button
          type="button"
          onClick={() => setCatalogOpen((o) => !o)}
          className="studio-btn w-full flex items-center justify-between px-3.5 py-2.5 text-xs font-semibold"
          style={{ background: "var(--studio-well)", color: "var(--studio-ink)" }}
        >
          <span>{t.catalogTitle}</span>
          {catalogOpen ? <ChevronUp className="w-4 h-4" /> : <ChevronDown className="w-4 h-4" />}
        </button>

        {catalogOpen && (
          <div className="p-3 space-y-2">
            {catalog.map((c) => (
              <div key={c.id} className="flex items-center justify-between gap-2 text-xs">
                <div className="min-w-0">
                  <div className="font-medium truncate">{c.name}</div>
                  <div className="font-mono-num text-[10.5px]" style={{ color: "var(--studio-ink-muted)" }}>
                    {(c.min_vnd_per_kg / 1000).toFixed(0)}k–{(c.max_vnd_per_kg / 1000).toFixed(0)}k ₫
                  </div>
                </div>
                <input
                  type="number"
                  step={5000}
                  value={draftPrices[c.id] ?? c.current_vnd_per_kg}
                  onChange={(e) =>
                    setDraftPrices((prev) => ({
                      ...prev,
                      [c.id]: Number(e.target.value) || c.default_vnd_per_kg,
                    }))
                  }
                  className="font-mono-num w-28 px-2.5 py-1 rounded-md border text-right text-xs"
                  style={{
                    background: "var(--studio-surface)",
                    borderColor: "var(--studio-border-strong)",
                    color: "var(--studio-ink)",
                  }}
                />
              </div>
            ))}
            <div className="pt-2">
              <StudioButton
                variant="secondary"
                size="sm"
                className="w-full"
                onClick={() => onSavePrices(draftPrices)}
              >
                <Save className="w-3.5 h-3.5" />
                {t.savePrices}
              </StudioButton>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
