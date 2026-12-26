import React from "react";
import { CheckCircle2, AlertTriangle, FolderOpen, Wrench, Cpu, Box, Download, RefreshCw } from "lucide-react";
import type { EnvironmentDto, Lang, UpdateInfoDto } from "../lib/types";
import { COPY } from "../lib/i18n";
import { StatusBadge, StudioButton } from "../components/StudioPrimitives";

interface InstallTabProps {
  env: EnvironmentDto | null;
  lang: Lang;
  onRevealPath: (path: string) => void;
  update: UpdateInfoDto | null;
  checking: boolean;
  updating: boolean;
  onCheckUpdates: () => void;
  onApplyUpdate: () => void;
}

export const InstallTab: React.FC<InstallTabProps> = ({
  env,
  lang,
  onRevealPath,
  update,
  checking,
  updating,
  onCheckUpdates,
  onApplyUpdate,
}) => {
  const t = COPY[lang].install;
  if (!env) return null;

  return (
    <div className="space-y-4">
      {/* App update */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{
          background: "var(--studio-well)",
          borderColor: update?.has_update ? "rgba(245, 158, 11, 0.55)" : "var(--studio-border)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Download className="w-4 h-4" style={{ color: "var(--studio-accent)" }} />
            <span>{t.updateTitle}</span>
          </div>
          {update && (
            <StatusBadge tone={update.has_update ? "warn" : "ok"}>
              {update.has_update ? t.updateAvailable : t.upToDate}
            </StatusBadge>
          )}
        </div>

        {update && (
          <div className="space-y-1.5 text-xs" style={{ color: "var(--studio-ink-secondary)" }}>
            <div className="flex justify-between gap-3">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.current}</span>
              <span className="font-mono-num">v{update.current_version}</span>
            </div>
            <div className="flex justify-between gap-3">
              <span style={{ color: "var(--studio-ink-muted)" }}>{t.latest}</span>
              <span className="font-mono-num">v{update.latest_version}</span>
            </div>
          </div>
        )}

        {update?.has_update && update.release_notes && (
          <div className="space-y-1">
            <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
              {t.releaseNotes}
            </div>
            <p
              className="text-[11.5px] leading-relaxed whitespace-pre-line max-h-28 overflow-y-auto studio-scroll"
              style={{ color: "var(--studio-ink-secondary)" }}
            >
              {update.release_notes}
            </p>
          </div>
        )}

        {update?.has_update && !update.download_url && (
          <p className="text-[11.5px]" style={{ color: "var(--studio-ink-muted)" }}>
            {t.noInstaller}
          </p>
        )}

        <div className="flex flex-wrap gap-2">
          {update?.has_update && update.download_url && (
            <StudioButton size="sm" variant="primary" disabled={updating} onClick={onApplyUpdate}>
              <Download className="w-3.5 h-3.5" />
              {updating ? t.updating : t.downloadUpdate}
            </StudioButton>
          )}
          <StudioButton size="sm" variant="secondary" disabled={checking || updating} onClick={onCheckUpdates}>
            <RefreshCw className={`w-3.5 h-3.5 ${checking ? "animate-spin" : ""}`} />
            {checking ? t.checking : t.checkUpdates}
          </StudioButton>
        </div>
      </div>

      {/* Creality Print 7.3 */}
      <div
        className="p-4 rounded-xl border space-y-3"
        style={{ background: "var(--studio-well)", borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Wrench className="w-4 h-4" style={{ color: "var(--studio-accent)" }} />
            <span>{t.crealityTitle}</span>
          </div>
          <StatusBadge tone={env.creality.installed ? "ok" : "warn"}>
            {env.creality.installed ? (
              <CheckCircle2 className="w-3 h-3" />
            ) : (
              <AlertTriangle className="w-3 h-3" />
            )}
            {env.creality.installed ? `${t.detected} (${env.creality.version_label})` : t.notFound}
          </StatusBadge>
        </div>

        <div className="space-y-1.5 text-xs" style={{ color: "var(--studio-ink-secondary)" }}>
          <div className="flex justify-between gap-3">
            <span style={{ color: "var(--studio-ink-muted)" }}>{t.presetVer}</span>
            <span className="font-mono-num">{env.creality.preset_version}</span>
          </div>
          <div className="flex justify-between gap-3">
            <span style={{ color: "var(--studio-ink-muted)" }}>{t.userDirs}</span>
            <span className="font-mono-num">{env.creality.user_dirs.length}</span>
          </div>
        </div>

        {env.creality.ver_dir && (
          <StudioButton size="sm" variant="secondary" onClick={() => onRevealPath(env.creality.ver_dir!)}>
            <FolderOpen className="w-3.5 h-3.5" />
            {t.openFolder}
          </StudioButton>
        )}

        <p className="text-[11.5px] leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
          {t.restartNote}
        </p>
      </div>

      {/* SolidCraft */}
      <div
        className="p-4 rounded-xl border space-y-2"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Box className="w-4 h-4" style={{ color: "var(--studio-ink-secondary)" }} />
            <span>{t.solidcraftTitle}</span>
          </div>
          <StatusBadge tone={env.solidcraft_path ? "ok" : "neutral"}>
            {env.solidcraft_path ? t.detected : t.notFound}
          </StatusBadge>
        </div>
        {env.solidcraft_path && (
          <div className="font-mono-num text-[11px] break-all" style={{ color: "var(--studio-ink-muted)" }}>
            {env.solidcraft_path}
          </div>
        )}
      </div>

      {/* Slicer CLI */}
      <div
        className="p-4 rounded-xl border space-y-2"
        style={{ borderColor: "var(--studio-border)" }}
      >
        <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5">
          <div className="flex items-center gap-2 font-semibold text-[13px]">
            <Cpu className="w-4 h-4" style={{ color: "var(--studio-ink-secondary)" }} />
            <span>{t.slicerTitle}</span>
          </div>
          <StatusBadge tone={env.slicer_name ? "ok" : "neutral"}>
            {env.slicer_name ?? t.geometricFallback}
          </StatusBadge>
        </div>
        {env.slicer_path && (
          <div className="font-mono-num text-[11px] break-all" style={{ color: "var(--studio-ink-muted)" }}>
            {env.slicer_path}
          </div>
        )}
      </div>
    </div>
  );
};
