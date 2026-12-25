import React, { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Calculator,
  Download,
  FileBox,
  FolderOpen,
  Moon,
  Scissors,
  Settings2,
  Sliders,
  Sparkles,
  Sun,
  Upload,
} from "lucide-react";
import {
  applyUpdate,
  checkForUpdates,
  computeCost,
  exportPreset,
  exportSplit,
  generatePreset,
  getEnvironment,
  installPreset,
  isTauriRuntime,
  loadModel,
  pickModelFile,
  pickSavePath,
  revealPath,
  runSlicer,
  savePrices,
  splitMulti,
  suggestCuts,
} from "./lib/api";
import { COPY } from "./lib/i18n";
import {
  DEFAULT_POWER_SETTINGS,
  DEFAULT_PRESET_REQUEST,
  type CutSpecDto,
  type EnvironmentDto,
  type Lang,
  type LoadModelResponse,
  type PowerSettings,
  type PresetRequest,
  type SplitRequestDto,
  type MultiSplitResponseDto,
  type ThemeMode,
  type UpdateInfoDto,
  type WorkflowTab,
} from "./lib/types";
import { Viewport3D } from "./components/Viewport3D";
import {
  InvoraLogoMark,
  StudioButton,
  ToastStack,
  type ToastItem,
} from "./components/StudioPrimitives";
import { AnalyzeTab } from "./tabs/AnalyzeTab";
import { PresetTab } from "./tabs/PresetTab";
import { SplitTab } from "./tabs/SplitTab";
import { CostTab } from "./tabs/CostTab";
import { InstallTab } from "./tabs/InstallTab";

const DEFAULT_SPLIT_PARAMS: SplitRequestDto = {
  mode: "auto",
  z_mm: 80,
  joint: "tapered",
  radial_clear: 0.2,
  axial_clear: 0.25,
  chamfer: 0.6,
  min_wall: 1.6,
  arrange_plate: true,
};

export function App() {
  const [lang, setLang] = useState<Lang>("vi");
  const [theme, setTheme] = useState<ThemeMode>(() => {
    const saved = localStorage.getItem("invora_theme");
    return saved === "dark" ? "dark" : "light";
  });
  const [activeTab, setActiveTab] = useState<WorkflowTab>("analyze");
  const [env, setEnv] = useState<EnvironmentDto | null>(null);

  const [req, setReq] = useState<PresetRequest>(DEFAULT_PRESET_REQUEST);
  const [power, setPower] = useState<PowerSettings>(DEFAULT_POWER_SETTINGS);
  const [splitParams, setSplitParams] = useState<SplitRequestDto>(DEFAULT_SPLIT_PARAMS);

  const [model, setModel] = useState<LoadModelResponse | null>(null);
  const [splitResult, setSplitResult] = useState<MultiSplitResponseDto | null>(null);
  const [cutSpecs, setCutSpecs] = useState<CutSpecDto[]>([]);
  const [selectedCutId, setSelectedCutId] = useState<number | null>(null);
  const [pickMode, setPickMode] = useState(false);
  const cutSeq = useRef(1);
  const [showSplitView, setShowSplitView] = useState(false);
  const [explodeMm, setExplodeMm] = useState(0);

  const [loading, setLoading] = useState(false);
  const [splitting, setSplitting] = useState(false);
  const [slicing, setSlicing] = useState(false);
  const [busyAction, setBusyAction] = useState(false);
  const [dragOver, setDragOver] = useState(false);

  const [update, setUpdate] = useState<UpdateInfoDto | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updating, setUpdating] = useState(false);

  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const toastSeq = useRef(1);

  const t = COPY[lang];

  const pushToast = useCallback((tone: ToastItem["tone"], message: string) => {
    const id = toastSeq.current++;
    setToasts((prev) => [...prev.slice(-2), { id, tone, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 4500);
  }, []);

  // Apply light/dark class on <html>
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    localStorage.setItem("invora_theme", theme);
  }, [theme]);

  // Load environment on mount
  useEffect(() => {
    getEnvironment()
      .then((e) => setEnv(e))
      .catch((err) => pushToast("err", String(err)));
  }, [pushToast]);

  // Silent background update check (offline / up-to-date => no UI noise)
  useEffect(() => {
    checkForUpdates()
      .then(setUpdate)
      .catch(() => {});
  }, []);

  const handleCheckUpdates = useCallback(async () => {
    setCheckingUpdate(true);
    try {
      const info = await checkForUpdates();
      setUpdate(info);
      if (!info.has_update) pushToast("ok", COPY[lang].install.upToDate);
    } catch (err) {
      pushToast("err", String(err));
    } finally {
      setCheckingUpdate(false);
    }
  }, [lang, pushToast]);

  const handleApplyUpdate = useCallback(async () => {
    if (!update?.download_url) return;
    setUpdating(true);
    try {
      await applyUpdate(update.download_url, update.asset_name ?? "invora-print-studio.exe");
    } catch (err) {
      pushToast("err", String(err));
      setUpdating(false);
    }
  }, [update, pushToast]);

  const handleOpenPath = useCallback(
    async (filePath: string) => {
      setLoading(true);
      setSplitResult(null);
      setCutSpecs([]);
      setSelectedCutId(null);
      setPickMode(false);
      setShowSplitView(false);
      setExplodeMm(0);
      try {
        const res = await loadModel(filePath, req, power);
        setModel(res);
        const h = res.analysis ? res.analysis.bbox_mm.size_z : res.mesh_summary.bbox_mm[2];
        setSplitParams((p) => ({ ...p, z_mm: Math.max(8, Math.round(h * 0.5)) }));
        if (res.bundle?.effective.preset_name) {
          setReq((prev) => ({ ...prev, preset_name: null }));
        }
        pushToast(
          "ok",
          lang === "vi" ? `Đã nạp ${res.file_name}` : `Loaded ${res.file_name}`,
        );
      } catch (err) {
        pushToast("err", String(err));
      } finally {
        setLoading(false);
      }
    },
    [req, power, lang, pushToast],
  );

  // Native Tauri drag-and-drop listener
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over") {
          setDragOver(true);
        } else if (event.payload.type === "leave") {
          setDragOver(false);
        } else if (event.payload.type === "drop") {
          setDragOver(false);
          const first = event.payload.paths?.[0];
          if (first) {
            void handleOpenPath(first);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [handleOpenPath]);

  const handleBrowse = useCallback(async () => {
    const picked = await pickModelFile();
    if (picked) {
      await handleOpenPath(picked);
    }
  }, [handleOpenPath]);

  // Keyboard shortcuts (Ctrl+O to open, 1-5 to switch tabs)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        void handleBrowse();
        return;
      }
      if (e.key === "Escape") setPickMode(false);
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
      const map: Record<string, WorkflowTab> = {
        "1": "analyze",
        "2": "preset",
        "3": "split",
        "4": "cost",
        "5": "install",
      };
      if (map[e.key]) {
        setActiveTab(map[e.key]);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleBrowse]);

  // Regenerate preset & cost when preset request changes
  const handleUpdateReq = useCallback(
    async (patch: Partial<PresetRequest>) => {
      const next = { ...req, ...patch };
      setReq(next);
      if (!model) return;
      try {
        if (model.is_3mf) {
          const [bundle, cost] = await generatePreset(next, power);
          setModel((prev) => (prev ? { ...prev, bundle, bundle_error: null, cost } : prev));
        } else {
          const cost = await computeCost(next, power, null);
          setModel((prev) => (prev ? { ...prev, cost } : prev));
        }
      } catch (err) {
        setModel((prev) => (prev ? { ...prev, bundle_error: String(err) } : prev));
      }
    },
    [req, model, power],
  );

  // Recalculate cost when power settings change
  const handleUpdatePower = useCallback(
    async (patch: Partial<PowerSettings>) => {
      const next = { ...power, ...patch };
      setPower(next);
      if (!model) return;
      try {
        const cost = await computeCost(req, next, null);
        setModel((prev) => (prev ? { ...prev, cost } : prev));
      } catch (err) {
        pushToast("err", String(err));
      }
    },
    [power, model, req, pushToast],
  );

  const handleInstallPreset = useCallback(
    async (includeFilament: boolean) => {
      setBusyAction(true);
      try {
        const res = await installPreset(req, includeFilament, true);
        pushToast("ok", res.message);
      } catch (err) {
        pushToast("err", String(err));
      } finally {
        setBusyAction(false);
      }
    },
    [req, pushToast],
  );

  const handleExportPreset = useCallback(async () => {
    setBusyAction(true);
    try {
      const res = await exportPreset(req, true, null, true);
      pushToast("ok", res.message);
    } catch (err) {
      pushToast("err", String(err));
    } finally {
      setBusyAction(false);
    }
  }, [req, pushToast]);

  const handlePickCutPoint = useCallback(
    (p: [number, number, number]) => {
      const id = cutSeq.current++;
      const bmin = model?.mesh_summary.bbox_min ?? [0, 0, 0];
      const bmax = model?.mesh_summary.bbox_max ?? [0, 0, 0];
      const halfX = Math.max((bmax[0] - bmin[0]) / 2, 1);
      const lateral = Math.abs(p[0] - (bmin[0] + bmax[0]) / 2) > halfX * 0.45;
      setCutSpecs((prev) => [
        ...prev,
        {
          id,
          label: `${lang === "vi" ? "Vùng cắt" : "Cut"} #${id}`,
          origin: p,
          normal: lateral ? [1, 0, 0] : [0, 0, 1],
          radius_mm: 20,
          joint: splitParams.joint,
          radial_clear: splitParams.radial_clear,
          axial_clear: splitParams.axial_clear,
          chamfer: splitParams.chamfer,
          min_wall: splitParams.min_wall,
          enabled: true,
        },
      ]);
      setSelectedCutId(id);
      setSplitResult(null);
    },
    [model, lang, splitParams],
  );

  const handleAutoSuggest = useCallback(async () => {
    try {
      const cuts = await suggestCuts();
      cutSeq.current = Math.max(cutSeq.current, ...cuts.map((c) => c.id + 1));
      setCutSpecs(cuts);
      setSelectedCutId(cuts[0]?.id ?? null);
      setSplitResult(null);
      setShowSplitView(false);
      setPickMode(false);
    } catch (err) {
      pushToast("err", String(err));
    }
  }, [pushToast]);

  const handleRunMultiSplit = useCallback(async () => {
    if (!model) return;
    setSplitting(true);
    try {
      const cuts = cutSpecs.map((c) => ({
        ...c,
        radial_clear: splitParams.radial_clear,
        axial_clear: splitParams.axial_clear,
      }));
      const res = await splitMulti(cuts, splitParams.arrange_plate);
      setSplitResult(res);
      setShowSplitView(true);
      setPickMode(false);
      setExplodeMm(splitParams.arrange_plate ? 0 : 18);
      pushToast(
        "ok",
        lang === "vi" ? `Đã cắt thành ${res.part_count} mảnh.` : `Split into ${res.part_count} parts.`,
      );
    } catch (err) {
      pushToast("err", String(err));
    } finally {
      setSplitting(false);
    }
  }, [model, cutSpecs, splitParams, lang, pushToast]);

  const handleExportSplit = useCallback(
    async (launchSolidcraft: boolean) => {
      try {
        let outPath: string | null = null;
        if (!launchSolidcraft && model) {
          const stem = model.file_name.replace(/\.[^.]+$/, "");
          outPath = await pickSavePath(`${stem}_split.3mf`, "3mf");
          if (!outPath) return;
        }
        const res = await exportSplit(outPath, launchSolidcraft);
        pushToast("ok", res.message);
      } catch (err) {
        pushToast("err", String(err));
      }
    },
    [model, pushToast],
  );

  const handleRunSlicer = useCallback(async () => {
    if (!model) return;
    setSlicing(true);
    try {
      const [metrics, cost] = await runSlicer(req, power);
      setModel((prev) => (prev ? { ...prev, slicer_metrics: metrics, cost } : prev));
      pushToast("ok", lang === "vi" ? "Đã cập nhật số liệu thực tế từ Slicer CLI." : "Updated from Slicer CLI.");
    } catch (err) {
      pushToast("err", String(err));
    } finally {
      setSlicing(false);
    }
  }, [model, req, power, lang, pushToast]);

  const handleSavePrices = useCallback(
    async (prices: Record<string, number>) => {
      try {
        const res = await savePrices(prices);
        pushToast("ok", res.message);
        const refreshedEnv = await getEnvironment();
        setEnv(refreshedEnv);
        if (model) {
          const cost = await computeCost(req, power, null);
          setModel((prev) => (prev ? { ...prev, cost } : prev));
        }
      } catch (err) {
        pushToast("err", String(err));
      }
    },
    [model, req, power, pushToast],
  );

  const tabItems: { id: WorkflowTab; label: string; icon: React.ReactNode }[] = [
    { id: "analyze", label: t.tabs.analyze, icon: <Sparkles className="w-3.5 h-3.5" /> },
    { id: "preset", label: t.tabs.preset, icon: <Sliders className="w-3.5 h-3.5" /> },
    { id: "split", label: t.tabs.split, icon: <Scissors className="w-3.5 h-3.5" /> },
    { id: "cost", label: t.tabs.cost, icon: <Calculator className="w-3.5 h-3.5" /> },
    { id: "install", label: t.tabs.install, icon: <Settings2 className="w-3.5 h-3.5" /> },
  ];

  const modelHeightMm = model
    ? model.analysis
      ? model.analysis.bbox_mm.size_z
      : model.mesh_summary.bbox_mm[2]
    : 120;

  const modelMinZ = model ? model.mesh_summary.bbox_min[2] : 0;


  return (
    <div className="flex flex-col h-screen w-screen overflow-hidden" style={{ background: "var(--studio-bg)" }}>
      {/* Top Studio Bar */}
      <header
        className="h-13 shrink-0 flex items-center justify-between gap-4 px-4 border-b"
        style={{
          background: "var(--studio-surface)",
          borderColor: "var(--studio-border)",
        }}
      >
        <div className="flex items-center gap-3 min-w-0">
          <div className="flex items-center gap-2.5 shrink-0">
            <InvoraLogoMark className="w-6 h-6" />
            <span className="font-display font-semibold text-[14.5px] tracking-tight">
              {t.appName}
            </span>
          </div>

          <div className="w-px h-5 shrink-0" style={{ background: "var(--studio-border)" }} />

          {model ? (
            <div className="flex items-center gap-2 min-w-0">
              <div
                className="flex items-center gap-2 px-2.5 py-1 rounded-lg border text-xs font-medium min-w-0"
                style={{
                  background: "var(--studio-well)",
                  borderColor: "var(--studio-border)",
                }}
              >
                <FileBox className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--studio-accent)" }} />
                <span className="truncate max-w-[240px]">{model.file_name}</span>
              </div>
              <StudioButton size="sm" variant="secondary" onClick={handleBrowse}>
                <FolderOpen className="w-3.5 h-3.5" />
                {t.changeFile}
              </StudioButton>
            </div>
          ) : (
            <StudioButton size="sm" variant="secondary" onClick={handleBrowse}>
              <FolderOpen className="w-3.5 h-3.5" />
              {t.openFile}
            </StudioButton>
          )}
        </div>

        <div className="flex items-center gap-2.5 shrink-0">
          {update?.has_update && (
            <button
              type="button"
              onClick={() => setActiveTab("install")}
              className="studio-btn flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium border"
              style={{
                background: "rgba(245, 158, 11, 0.14)",
                borderColor: "rgba(245, 158, 11, 0.45)",
                color: "#b45309",
              }}
            >
              <Download className="w-3 h-3" />
              {t.install.updateAvailable} · v{update.latest_version}
            </button>
          )}
          <div
            className="hidden md:flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium"
            style={{
              background: "var(--studio-well)",
              color: "var(--studio-ink-secondary)",
            }}
          >
            <span className="w-1.5 h-1.5 rounded-full" style={{ background: "var(--studio-ok)" }} />
            <span className="font-mono-num">SPARKX i7 · 0.4 mm</span>
          </div>

          {/* VI / EN toggle */}
          <div
            className="flex items-center p-0.5 rounded-lg"
            style={{ background: "var(--studio-well)" }}
          >
            {(["vi", "en"] as Lang[]).map((code) => (
              <button
                key={code}
                type="button"
                onClick={() => setLang(code)}
                className="studio-btn px-2 py-1 rounded-md text-[11.5px] font-semibold uppercase"
                style={{
                  background: lang === code ? "var(--studio-surface)" : "transparent",
                  color: lang === code ? "var(--studio-ink)" : "var(--studio-ink-muted)",
                  boxShadow: lang === code ? "0 1px 2px rgba(0,0,0,0.07)" : "none",
                }}
              >
                {code}
              </button>
            ))}
          </div>

          {/* Light / Dark theme toggle */}
          <button
            type="button"
            onClick={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
            className="studio-btn p-2 rounded-lg border"
            style={{
              background: "var(--studio-surface)",
              borderColor: "var(--studio-border)",
              color: "var(--studio-ink-secondary)",
            }}
            aria-label="Toggle theme"
          >
            {theme === "light" ? <Moon className="w-4 h-4" /> : <Sun className="w-4 h-4" />}
          </button>
        </div>
      </header>

      {/* Main Studio Body: 3D Viewport + Right Inspector */}
      <main className="flex-1 flex min-h-0 overflow-hidden">
        {/* Left/Center 3D Studio Viewport */}
        <Viewport3D
          parts={model?.preview_parts ?? []}
          splitParts={splitResult?.preview_parts ?? null}
          showSplit={showSplitView}
          onToggleSplitView={setShowSplitView}
          joints={splitResult?.reports.flatMap((r) => r.joints) ?? []}
          explodeMm={explodeMm}
          onExplodeChange={setExplodeMm}
          cutPlaneZ={null}
          cutSpecs={activeTab === "split" ? cutSpecs : []}
          selectedCutId={selectedCutId}
          pickMode={pickMode && activeTab === "split"}
          onPickCutPoint={handlePickCutPoint}
          modelMinZ={modelMinZ}
          theme={theme}
          lang={lang}
          loading={loading}
        >
          {/* Welcome Empty State overlaid gently over the live 260mm build plate */}
          {!model && !loading && (
            <div className="absolute inset-0 flex items-center justify-center p-6 pointer-events-none">
              <div
                className="pointer-events-auto w-full max-w-md p-6 rounded-2xl border shadow-xl text-center space-y-5 transition-transform duration-150"
                style={{
                  background: "var(--studio-surface)",
                  borderColor: dragOver ? "var(--studio-accent)" : "var(--studio-border)",
                  transform: dragOver ? "scale(1.015)" : "scale(1)",
                }}
              >
                <div
                  className="mx-auto w-12 h-12 rounded-2xl flex items-center justify-center"
                  style={{
                    background: "var(--studio-accent-soft)",
                    color: "var(--studio-accent)",
                  }}
                >
                  <Upload className="w-5 h-5" />
                </div>

                <div className="space-y-1.5">
                  <h1 className="font-display text-lg font-semibold" style={{ color: "var(--studio-ink)" }}>
                    {t.dropTitle}
                  </h1>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-secondary)" }}>
                    {t.dropSubtitle}
                  </p>
                </div>

                <StudioButton variant="primary" className="w-full py-2.5" onClick={handleBrowse}>
                  <FolderOpen className="w-4 h-4" />
                  {t.browseBtn}
                </StudioButton>

                {env && env.samples.length > 0 && (
                  <div className="pt-3 border-t space-y-2 text-left" style={{ borderColor: "var(--studio-border)" }}>
                    <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
                      {t.quickSamples}
                    </div>
                    <div className="grid grid-cols-1 gap-1.5 max-h-36 overflow-y-auto studio-scroll">
                      {env.samples.slice(0, 4).map((s) => (
                        <button
                          key={s.path}
                          type="button"
                          onClick={() => void handleOpenPath(s.path)}
                          className="studio-btn flex items-center justify-between gap-2 px-3 py-2 rounded-lg border text-xs text-left"
                          style={{
                            background: "var(--studio-well)",
                            borderColor: "var(--studio-border)",
                            color: "var(--studio-ink)",
                          }}
                        >
                          <span className="flex items-center gap-2 min-w-0">
                            <FileBox className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--studio-accent)" }} />
                            <span className="truncate font-medium">{s.name}</span>
                          </span>
                          <span className="font-mono-num text-[11px] shrink-0" style={{ color: "var(--studio-ink-muted)" }}>
                            {s.size_mb} MB
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}
        </Viewport3D>

        {/* Right Studio Inspector */}
        <aside
          className="w-[410px] xl:w-[430px] shrink-0 flex flex-col border-l min-h-0"
          style={{
            background: "var(--studio-surface)",
            borderColor: "var(--studio-border)",
          }}
        >
          {/* Inspector Tab Bar */}
          <nav
            className="grid grid-cols-5 gap-1 p-2 border-b shrink-0"
            style={{ borderColor: "var(--studio-border)" }}
          >
            {tabItems.map((tab) => {
              const active = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveTab(tab.id)}
                  className="studio-btn flex flex-col items-center justify-center gap-1 py-1.5 px-1 rounded-lg text-[11px] font-medium"
                  style={{
                    background: active ? "var(--studio-accent-soft)" : "transparent",
                    color: active ? "var(--studio-accent-ink)" : "var(--studio-ink-secondary)",
                  }}
                >
                  {tab.icon}
                  <span className="truncate max-w-full">{tab.label}</span>
                </button>
              );
            })}
          </nav>

          {/* Inspector Scrollable Content */}
          <div className="flex-1 overflow-y-auto studio-scroll p-4">
            {activeTab === "install" ? (
              <InstallTab
                env={env}
                lang={lang}
                onRevealPath={(p) => void revealPath(p)}
                update={update}
                checking={checkingUpdate}
                updating={updating}
                onCheckUpdates={() => void handleCheckUpdates()}
                onApplyUpdate={() => void handleApplyUpdate()}
              />
            ) : !model ? (
              <div className="h-full flex flex-col items-center justify-center text-center px-4 space-y-3">
                <div
                  className="w-10 h-10 rounded-xl flex items-center justify-center"
                  style={{ background: "var(--studio-well)", color: "var(--studio-ink-muted)" }}
                >
                  <FileBox className="w-5 h-5" />
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold" style={{ color: "var(--studio-ink)" }}>
                    {t.noFile}
                  </div>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
                    {t.dropSubtitle}
                  </p>
                </div>
              </div>
            ) : activeTab === "analyze" ? (
              <AnalyzeTab model={model} lang={lang} onNavigate={setActiveTab} />
            ) : activeTab === "preset" ? (
              <PresetTab
                req={req}
                bundle={model.bundle}
                bundleError={model.bundle_error}
                catalog={env?.catalog ?? []}
                crealityInstalled={env?.creality.installed ?? false}
                lang={lang}
                busy={busyAction}
                onUpdateReq={(p) => void handleUpdateReq(p)}
                onInstall={(inc) => void handleInstallPreset(inc)}
                onExport={() => void handleExportPreset()}
              />
            ) : activeTab === "split" ? (
              <SplitTab
                params={splitParams}
                cuts={cutSpecs}
                selectedCutId={selectedCutId}
                pickMode={pickMode}
                result={splitResult}
                splitting={splitting}
                lang={lang}
                onUpdateParams={(p) => setSplitParams((prev) => ({ ...prev, ...p }))}
                onTogglePick={() => setPickMode((v) => !v)}
                onAutoSuggest={() => void handleAutoSuggest()}
                onSelectCut={setSelectedCutId}
                onUpdateCut={(id, patch) => {
                  setCutSpecs((prev) => prev.map((c) => (c.id === id ? { ...c, ...patch } : c)));
                  setSplitResult(null);
                }}
                onRemoveCut={(id) => {
                  setCutSpecs((prev) => prev.filter((c) => c.id !== id));
                  setSelectedCutId((cur) => (cur === id ? null : cur));
                  setSplitResult(null);
                }}
                onRunMultiSplit={() => void handleRunMultiSplit()}
                onExport3mf={() => void handleExportSplit(false)}
                onOpenSolidcraft={() => void handleExportSplit(true)}
              />
            ) : (
              <CostTab
                cost={model.cost}
                req={req}
                power={power}
                catalog={env?.catalog ?? []}
                evnEffective={env?.evn_effective ?? ""}
                slicerName={env?.slicer_name ?? null}
                slicing={slicing}
                lang={lang}
                onUpdateReq={(p) => void handleUpdateReq(p)}
                onUpdatePower={(p) => void handleUpdatePower(p)}
                onRunSlicer={() => void handleRunSlicer()}
                onSavePrices={(p) => void handleSavePrices(p)}
              />
            )}
          </div>
        </aside>
      </main>

      <ToastStack
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((item) => item.id !== id))}
      />
    </div>
  );
}
