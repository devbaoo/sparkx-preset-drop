import React, { useEffect, useRef, useState } from "react";
import { CheckCircle2, AlertTriangle, Download, HardDriveDownload } from "lucide-react";
import type {
  CatalogItemDto,
  GeneratedPresetBundle,
  Lang,
  LayerHeightChoice,
  Material,
  PresetRequest,
  SupportInterfaceMaterial,
  SupportModeOverride,
} from "../lib/types";
import { COPY } from "../lib/i18n";
import {
  SegmentedControl,
  StatusBadge,
  StudioButton,
  ToggleSwitch,
} from "../components/StudioPrimitives";

interface PresetTabProps {
  req: PresetRequest;
  bundle: GeneratedPresetBundle | null;
  bundleError: string | null;
  catalog: CatalogItemDto[];
  crealityInstalled: boolean;
  lang: Lang;
  busy: boolean;
  onUpdateReq: (patch: Partial<PresetRequest>) => void;
  onInstall: (includeFilament: boolean) => void;
  onExport: () => void;
}

const LAYER_OPTIONS: { value: LayerHeightChoice; label: string }[] = [
  { value: "Auto", label: "Auto" },
  { value: "Lh008", label: "0.08" },
  { value: "Lh012", label: "0.12" },
  { value: "Lh016", label: "0.16" },
  { value: "Lh020", label: "0.20" },
  { value: "Lh024", label: "0.24" },
];

const SUPPORT_OPTIONS: { value: SupportModeOverride; label: string }[] = [
  { value: "Auto", label: "Auto" },
  { value: "Off", label: "Off" },
  { value: "TreeSlim", label: "Tree Slim" },
  { value: "TreeOrganic", label: "Organic" },
  { value: "TreeHybrid", label: "Hybrid" },
  { value: "NormalSnug", label: "Snug" },
];

export const PresetTab: React.FC<PresetTabProps> = ({
  req,
  bundle,
  bundleError,
  catalog,
  crealityInstalled,
  lang,
  busy,
  onUpdateReq,
  onInstall,
  onExport,
}) => {
  const [includeFilament, setIncludeFilament] = useState(true);
  const t = COPY[lang].preset;
  const eff = bundle?.effective;

  // Local draft so typing doesn't fire a generatePreset IPC per keystroke.
  const externalName = req.preset_name ?? eff?.preset_name ?? "";
  const [nameDraft, setNameDraft] = useState(externalName);
  const nameTimer = useRef<number | null>(null);
  const latest = useRef({ externalName, onUpdateReq });
  latest.current = { externalName, onUpdateReq };

  useEffect(() => {
    setNameDraft(externalName);
  }, [externalName]);

  const flushName = (value: string) => {
    if (nameTimer.current != null) {
      window.clearTimeout(nameTimer.current);
      nameTimer.current = null;
    }
    if (value !== latest.current.externalName) latest.current.onUpdateReq({ preset_name: value || null });
  };
  useEffect(
    () => () => {
      if (nameTimer.current != null) window.clearTimeout(nameTimer.current);
    },
    [],
  );

  const issues = bundle
    ? [
        ...bundle.validation.errors.map((m) => ({ tone: "err" as const, m })),
        ...bundle.validation.warnings.map((m) => ({ tone: "warn" as const, m })),
        ...bundle.warnings.map((m) => ({ tone: "warn" as const, m })),
      ]
    : [];

  return (
    <div className="space-y-5">
      {/* Preset name input */}
      <div className="space-y-1.5">
        <label className="text-xs font-medium block" style={{ color: "var(--studio-ink-secondary)" }}>
          {t.name}
        </label>
        <input
          type="text"
          value={nameDraft}
          onChange={(e) => {
            const v = e.target.value;
            setNameDraft(v);
            if (nameTimer.current != null) window.clearTimeout(nameTimer.current);
            nameTimer.current = window.setTimeout(() => flushName(v), 250);
          }}
          onBlur={() => flushName(nameDraft)}
          placeholder="0.12mm Model @SPARKX i7"
          className="w-full px-3 py-2 rounded-lg border text-[13px] font-medium"
          style={{
            background: "var(--studio-surface)",
            borderColor: "var(--studio-border-strong)",
            color: "var(--studio-ink)",
          }}
        />
      </div>

      {/* Filament selector */}
      <div className="space-y-1.5">
        <label className="text-xs font-medium block" style={{ color: "var(--studio-ink-secondary)" }}>
          {t.material}
        </label>
        <select
          value={req.material}
          onChange={(e) => onUpdateReq({ material: e.target.value as Material })}
          className="w-full px-3 py-2 rounded-lg border text-[13px] font-medium cursor-pointer"
          style={{
            background: "var(--studio-surface)",
            borderColor: "var(--studio-border-strong)",
            color: "var(--studio-ink)",
          }}
        >
          {catalog.map((c) => (
            <option key={c.id} value={c.material}>
              {c.name}
            </option>
          ))}
        </select>
      </div>

      {/* Layer height segmented */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <span className="text-xs font-medium" style={{ color: "var(--studio-ink-secondary)" }}>
            {t.layerHeight}
          </span>
          {eff && (
            <span className="font-mono-num text-[11.5px]" style={{ color: "var(--studio-accent-ink)" }}>
              {eff.layer_height_mm} mm
            </span>
          )}
        </div>
        <SegmentedControl
          compact
          options={LAYER_OPTIONS}
          value={req.layer_height}
          onChange={(layer_height) => onUpdateReq({ layer_height })}
        />
      </div>

      {/* Support mode 2x3 clean pill grid */}
      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <span className="text-xs font-medium" style={{ color: "var(--studio-ink-secondary)" }}>
            {t.support}
          </span>
          {eff && (
            <span className="font-mono-num text-[11.5px]" style={{ color: "var(--studio-ink-muted)" }}>
              {eff.support_mode}
            </span>
          )}
        </div>
        <div className="grid grid-cols-3 gap-1.5">
          {SUPPORT_OPTIONS.map((opt) => {
            const active = req.support_mode === opt.value;
            return (
              <button
                key={opt.value}
                type="button"
                onClick={() => onUpdateReq({ support_mode: opt.value })}
                className="studio-btn px-2.5 py-1.5 rounded-lg border text-xs font-medium truncate"
                style={{
                  background: active ? "var(--studio-accent-soft)" : "var(--studio-surface)",
                  borderColor: active ? "var(--studio-accent)" : "var(--studio-border)",
                  color: active ? "var(--studio-accent-ink)" : "var(--studio-ink-secondary)",
                }}
              >
                {opt.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Support interface material */}
      <div className="space-y-1.5">
        <span className="text-xs font-medium block" style={{ color: "var(--studio-ink-secondary)" }}>
          {t.interface}
        </span>
        <SegmentedControl<SupportInterfaceMaterial>
          compact
          options={[
            { value: "Same", label: t.sameMat },
            { value: "PetgForPla", label: "PETG / PLA" },
            { value: "PlaForPetg", label: "PLA / PETG" },
          ]}
          value={req.support_interface_material}
          onChange={(support_interface_material) => onUpdateReq({ support_interface_material })}
        />
      </div>

      {/* Light colors toggle */}
      <ToggleSwitch
        checked={req.light_colors}
        onChange={(light_colors) => onUpdateReq({ light_colors })}
        label={t.lightColors}
      />

      {/* Effective Summary & Schema validation */}
      {bundleError && (
        <div
          className="p-3 rounded-xl text-xs"
          style={{ background: "var(--studio-err-soft)", color: "var(--studio-err)" }}
        >
          {bundleError}
        </div>
      )}

      {eff && bundle && (
        <div
          className="p-3.5 rounded-xl border space-y-2.5"
          style={{
            background: "var(--studio-well)",
            borderColor: "var(--studio-border)",
          }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-semibold" style={{ color: "var(--studio-ink)" }}>
              {t.effectiveTitle}
            </span>
            <StatusBadge tone={bundle.validation.valid ? "ok" : "err"}>
              {bundle.validation.valid ? (
                <CheckCircle2 className="w-3 h-3" />
              ) : (
                <AlertTriangle className="w-3 h-3" />
              )}
              {bundle.validation.valid ? t.schemaOk : t.schemaErr}
            </StatusBadge>
          </div>

          <div className="grid grid-cols-2 gap-x-4 gap-y-1.5 text-xs">
            <div className="flex justify-between">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.walls}</span>
              <span className="font-mono-num font-medium">{eff.wall_loops} ({eff.wall_sequence})</span>
            </div>
            <div className="flex justify-between">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.infill}</span>
              <span className="font-mono-num font-medium">
                {eff.infill_density_pct}% {eff.infill_pattern}
              </span>
            </div>
            <div className="flex justify-between">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.seam}</span>
              <span className="font-mono-num font-medium">{eff.enable_scarf ? t.on : t.off}</span>
            </div>
            <div className="flex justify-between">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.brim}</span>
              <span className="font-mono-num font-medium">
                {eff.brim_type} ({eff.brim_width_mm} mm)
              </span>
            </div>
          </div>

          {issues.length > 0 && (
            <ul
              className="space-y-1 pt-2 border-t text-[11.5px] leading-snug"
              style={{ borderColor: "var(--studio-border)" }}
              aria-label={t.warningsTitle}
            >
              {issues.map((it, i) => (
                <li
                  key={i}
                  className="flex items-start gap-1.5 break-words"
                  style={{ color: it.tone === "err" ? "var(--studio-err)" : "var(--studio-warn)" }}
                >
                  <AlertTriangle className="w-3 h-3 shrink-0 mt-0.5" aria-hidden="true" />
                  <span className="min-w-0">
                    <strong className="font-semibold">
                      {it.tone === "err" ? t.errorPrefix : t.warnPrefix}:
                    </strong>{" "}
                    {it.m}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      {/* Install & Export Actions */}
      <div className="space-y-2.5 pt-1 border-t" style={{ borderColor: "var(--studio-border)" }}>
        <ToggleSwitch
          checked={includeFilament}
          onChange={setIncludeFilament}
          label={t.installWithFil}
        />
        <div className="grid grid-cols-3 gap-2">
          <StudioButton
            variant="primary"
            className="col-span-2"
            disabled={busy || !bundle || !crealityInstalled}
            onClick={() => onInstall(includeFilament)}
          >
            <HardDriveDownload className="w-4 h-4" />
            {t.installBtn}
          </StudioButton>
          <StudioButton variant="secondary" disabled={busy || !bundle} onClick={onExport}>
            <Download className="w-4 h-4" />
            {t.exportBtn}
          </StudioButton>
        </div>
      </div>
    </div>
  );
};
