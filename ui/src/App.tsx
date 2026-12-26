import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CanvasTools, ShortcutSearch } from "./components/StudioChrome";
import { createSplitSession, canExport, cutMode, inspectPair, toggleHidden, sourceStroke, withSourceStroke, leavesDraft, openInitialDocument } from "./lib/splitSession";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Calculator,
  ChevronDown,
  Download,
  Keyboard,
  Mouse,
  PanelRightOpen,
  Printer,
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
  getInitialFile,
  installPreset,
  invalidateSplit,
  isTauriRuntime,
  loadModel,
  pickModelFile,
  pickSavePath,
  revealPath,
  runSlicer,
  savePrices,
  splitByColor,
  splitMulti,
  strokeToCut,
  suggestCuts,
} from "./lib/api";
import { COPY } from "./lib/i18n";
import { matchShortcut, type BrushAction } from "./lib/shortcuts.ts";
import {
  DEFAULT_POWER_SETTINGS,
  DEFAULT_PRESET_REQUEST,
  type CameraPreset,
  type CutSpecDto,
  type EnvironmentDto,
  type Lang,
  type LoadModelResponse,
  type PowerSettings,
  type PresetRequest,
  type SmallPatchPolicy,
  type SplitRequestDto,
  type MultiSplitResponseDto,
  type ThemeMode,
  type UpdateInfoDto,
  type ViewportTool,
  type WorkflowTab,
} from "./lib/types";
import { Viewport3D } from "./components/Viewport3D";
import { ErrorBoundary } from "./components/ErrorBoundary";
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
  const [searchOpen, setSearchOpen] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const [session] = useState(createSplitSession);
  const [loads] = useState(createSplitSession);
  const [resultIsSurface, setResultIsSurface] = useState(false);
  const [hiddenCutIds, setHiddenCutIds] = useState<number[]>([]);
  const [hiddenPartIds, setHiddenPartIds] = useState<number[]>([]);
  const [isolatedPart, setIsolatedPart] = useState<number | null>(null);
  const [selectedPartId, setSelectedPartId] = useState<number | null>(null);
  const [selectedPointIndex, setSelectedPointIndex] = useState<number | null>(null);
  const [pointDragMm, setPointDragMm] = useState<number | null>(null);
  const [jointFocusReq, setJointFocusReq] = useState<{partIndex:number;seq:number} | null>(null);
  const [pointMoveReq, setPointMoveReq] = useState<{deltaMm:number;seq:number} | null>(null);
  const [showJoints, setShowJoints] = useState(true);
  const [exportSmooth, setExportSmooth] = useState(true);
  const [env, setEnv] = useState<EnvironmentDto | null>(null);

  const [req, setReq] = useState<PresetRequest>(DEFAULT_PRESET_REQUEST);
  const [power, setPower] = useState<PowerSettings>(DEFAULT_POWER_SETTINGS);
  const [splitParams, setSplitParams] = useState<SplitRequestDto>(DEFAULT_SPLIT_PARAMS);

  const [model, setModel] = useState<LoadModelResponse | null>(null);
  const [splitResult, setSplitResult] = useState<MultiSplitResponseDto | null>(null);
  const [smallPatchPolicy, setSmallPatchPolicy] = useState<SmallPatchPolicy>("separate_unjointed");
  const [cutSpecs, setCutSpecs] = useState<CutSpecDto[]>([]);
  const [selectedCutId, setSelectedCutId] = useState<number | null>(null);
  const [tool, setTool] = useState<ViewportTool>("orbit");
  const [cutHistory, setCutHistory] = useState<CutSpecDto[][]>([]);
  const [redoCuts, setRedoCuts] = useState<CutSpecDto[][]>([]);
  const [cameraViewReq, setCameraViewReq] = useState<{ view: CameraPreset; seq: number } | null>(null);
  const [brushActionReq, setBrushActionReq] = useState<{ action: BrushAction; seq: number } | null>(null);
  const [brushDraft, setBrushDraft] = useState({ hasStrokes: false, canUndo: false, canRedo: false });
  const [wireframe, setWireframe] = useState(false);
  const [showPlate, setShowPlate] = useState(false);
  const [focusTransformSeq, setFocusTransformSeq] = useState(0);
  const cutsRef = useRef<CutSpecDto[]>([]);
  cutsRef.current = cutSpecs;
  // Mirrors of the undo/redo stacks so updates never nest inside state updaters (StrictMode-safe).
  const historyRef = useRef<CutSpecDto[][]>([]);
  const redoRef = useRef<CutSpecDto[][]>([]);
  const syncHistory = useCallback((h: CutSpecDto[][], r: CutSpecDto[][]) => {
    historyRef.current = h;
    redoRef.current = r;
    setCutHistory(h);
    setRedoCuts(r);
  }, []);
  const lastEditRef = useRef<{ id: number; at: number } | null>(null);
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
  const reviewing = activeTab === 'split' && showSplitView && splitResult !== null;
  const drawing = tool === 'brush' || tool === 'seam';
  const draftActive = drawing && brushDraft.hasStrokes;
  const joints = useMemo(() => splitResult?.reports.flatMap(r => r.joints) ?? [], [splitResult]);
  const exportReady = !splitting && !loading && !draftActive && canExport(splitResult,
    resultIsSurface ? cutSpecs.filter(c => c.enabled && c.stroke_kind === 'seam').length : 0);

  const resetReview = useCallback(() => {
    setHiddenPartIds([]);
    setIsolatedPart(null);
    setSelectedPartId(null);
    setJointFocusReq(null);
    setShowJoints(true);
  }, []);
  const invalidate = useCallback(() => {
    session.invalidate();
    setSplitResult(null);
    setResultIsSurface(false);
    setShowSplitView(false);
    setSplitting(false);
    resetReview();
    void invalidateSplit().catch(err => pushToast('err', String(err)));
  }, [session, resetReview]);
  const selectCut = useCallback((id: number | null) => {
    setSelectedCutId(id);
    setSelectedPointIndex(null);
  }, []);
  const togglePart = useCallback((id: number) => {
    setIsolatedPart(null);
    setHiddenPartIds(ids => toggleHidden(ids, id, isolatedPart));
  }, [isolatedPart]);
  const toggleCut = useCallback((id: number) => setHiddenCutIds(ids => toggleHidden(ids, id)), []);
  const requestView = useCallback((view: CameraPreset) => {
    setCameraViewReq(r => ({view, seq: (r?.seq ?? 0) + 1}));
  }, []);
  const showAll = () => {
    if (!reviewing) { setHiddenCutIds([]); return; }
    setHiddenPartIds([]);
    setIsolatedPart(null);
    setSelectedPartId(null);
    setJointFocusReq(null);
    requestView('fit');
  };
  const focusJoint = (partIndex: number) => {
    if (!resultIsSurface || !splitResult) return;
    const rest = inspectPair(splitResult.preview_parts.map(p => p.part_index), partIndex);
    if (!rest) return;
    setSelectedPartId(partIndex);
    setHiddenPartIds(rest);
    setIsolatedPart(null);
    setShowJoints(true);
    setExplodeMm(mm => Math.max(mm, 18));
    setJointFocusReq(req => ({partIndex, seq: (req?.seq ?? 0) + 1}));
  };

  // Single entry point for every cutSpecs mutation so Undo covers all of them.
  const mutateCuts = useCallback((fn: (prev: CutSpecDto[]) => CutSpecDto[], coalesceId?: number) => {
    const prev = cutsRef.current;
    const now = Date.now();
    const last = lastEditRef.current;
    const coalesce = coalesceId != null && last?.id === coalesceId && now - last.at < 800;
    lastEditRef.current = coalesceId != null ? { id: coalesceId, at: now } : null;
    const next = fn(prev);
    cutsRef.current = next;
    syncHistory(coalesce ? historyRef.current : [...historyRef.current.slice(-49), prev], []);
    setCutSpecs(next);
    invalidate();
  }, [syncHistory, invalidate]);

  // The viewport emits a single patch per finished gesture. Only numeric fields coalesce.
  const commitGesture = useCallback((id: number, patch: Partial<CutSpecDto>) => {
    mutateCuts(prev => prev.map(c => c.id === id ? {...c, ...patch} : c));
  }, [mutateCuts]);

  const pushToast = useCallback((tone: ToastItem["tone"], message: string) => {
    const id = toastSeq.current++;
    setToasts((prev) => [...prev.slice(-2), { id, tone, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 4500);
  }, []);

  const leavingDraft = useCallback((next: WorkflowTab | ViewportTool | 'open') => {
    if (!leavesDraft(draftActive, tool, next)) return false;
    pushToast('info', t.workspace.draft);
    return true;
  }, [draftActive, tool, t, pushToast]);
  const navigate = useCallback((tab: WorkflowTab) => {
    if (leavingDraft(tab)) return;
    setActiveTab(tab);
    setCollapsed(false);
  }, [leavingDraft]);

  // Apply light/dark class on <html>
  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    localStorage.setItem("invora_theme", theme);
  }, [theme]);
  useEffect(() => { document.documentElement.lang = lang; }, [lang]);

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
      if (leavingDraft('open')) return;
      const current = loads.start();
      setLoading(true);
      invalidate();
      setModel(null);
      setHiddenCutIds([]);
      setCollapsed(false);
      setPointMoveReq(null);
      setSelectedPointIndex(null);
      setBrushActionReq(null);
      setBrushDraft({hasStrokes:false, canUndo:false, canRedo:false});
      lastEditRef.current = null;
      cutsRef.current = [];
      setCutSpecs([]);
      syncHistory([], []);
      setSelectedCutId(null);
      setTool("orbit");
      setShowSplitView(false);
      setExplodeMm(0);
      try {
        const res = await loadModel(filePath, req, power);
        if (!current()) return;
        setModel(res);
        const h = res.analysis
          ? (res.analysis.bbox_mm?.z ?? res.analysis.bbox_mm?.size_z ?? res.mesh_summary.bbox_mm[2])
          : res.mesh_summary.bbox_mm[2];
        setSplitParams((p) => ({ ...p, z_mm: Math.max(8, Math.round(h * 0.5)) }));
        if (res.bundle?.effective.preset_name) {
          setReq((prev) => ({ ...prev, preset_name: null }));
        }
        pushToast("ok", COPY[lang].loaded(res.file_name));
      } catch (err) {
        if (current()) pushToast("err", String(err));
      } finally {
        if (current()) setLoading(false);
      }
    },
    [req, power, lang, pushToast, loads, invalidate, syncHistory, leavingDraft],
  );

  // Windows Open With: run once, including development StrictMode effect replay.
  const [openInitial] = useState(() => openInitialDocument(loads, handleOpenPath));
  useEffect(() => {
    if (isTauriRuntime()) void openInitial(getInitialFile).catch(err => pushToast('err', String(err)));
  }, [openInitial, pushToast]);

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
    if (leavingDraft('open')) return;
    const picked = await pickModelFile();
    if (picked) {
      await handleOpenPath(picked);
    }
  }, [handleOpenPath, leavingDraft]);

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
    (p: [number, number, number], n?: [number, number, number]) => {
      const id = cutSeq.current++;
      const bmin = model?.mesh_summary.bbox_min ?? [0, 0, 0];
      const bmax = model?.mesh_summary.bbox_max ?? [0, 0, 0];
      const halfX = Math.max((bmax[0] - bmin[0]) / 2, 1);
      const halfY = Math.max((bmax[1] - bmin[1]) / 2, 1);
      const dx = Math.abs(p[0] - (bmin[0] + bmax[0]) / 2);
      const dy = Math.abs(p[1] - (bmin[1] + bmax[1]) / 2);
      const lateral = dx > halfX * 0.45 || dy > halfY * 0.45;
      // Cut across the limb: normal along the dominant lateral offset (surface normal as tiebreak).
      let axis: [number, number, number] = [0, 0, 1];
      if (lateral) {
        const byX = dx / halfX >= dy / halfY;
        axis = byX ? [1, 0, 0] : [0, 1, 0];
        if (n && Math.abs(Math.abs(n[0]) - Math.abs(n[1])) > 0.5) {
          axis = Math.abs(n[0]) > Math.abs(n[1]) ? [1, 0, 0] : [0, 1, 0];
        }
      }
      const radius = lateral ? Math.max(12, Math.min(halfX, halfY) * 0.25) : 20;
      mutateCuts((prev) => [
        ...prev,
        {
          id,
          label: `${COPY[lang].cutLabel.zone} #${id}`,
          origin: p,
          normal: axis,
          radius_mm: radius,
          joint: splitParams.joint,
          radial_clear: splitParams.radial_clear,
          axial_clear: splitParams.axial_clear,
          chamfer: splitParams.chamfer,
          min_wall: splitParams.min_wall,
          enabled: true,
        },
      ]);
      selectCut(id);
    },
    [model, lang, splitParams, mutateCuts, selectCut],
  );

  const handleSetTool = useCallback((next: ViewportTool) => {
    if (leavingDraft(next)) return;
    setTool(next);
    if (next !== 'orbit') setShowSplitView(false);
  }, [leavingDraft]);

  const handleRedoCuts = useCallback(() => {
    const r = redoRef.current;
    if (r.length === 0) return;
    const next = r[r.length - 1];
    syncHistory([...historyRef.current.slice(-49), cutsRef.current], r.slice(0, -1));
    cutsRef.current = next;
    setCutSpecs(next);
    setSelectedCutId((cur) => (next.some((c) => c.id === cur) ? cur : null));
    setSelectedPointIndex(null);
    setHiddenCutIds([]);
    invalidate();
    lastEditRef.current = null;
  }, [syncHistory, invalidate]);

  const handleUndoCuts = useCallback(() => {
    const h = historyRef.current;
    if (h.length === 0) return;
    const prev = h[h.length - 1];
    syncHistory(h.slice(0, -1), [...redoRef.current.slice(-19), cutsRef.current]);
    cutsRef.current = prev;
    setCutSpecs(prev);
    setSelectedCutId((cur) => (prev.some((c) => c.id === cur) ? cur : null));
    setSelectedPointIndex(null);
    setHiddenCutIds([]);
    invalidate();
    lastEditRef.current = null;
  }, [syncHistory, invalidate]);

  const handleClearCuts = useCallback(() => {
    mutateCuts(() => []);
    selectCut(null);
    setHiddenCutIds([]);
  }, [mutateCuts, selectCut]);

  const handleAddPlane = useCallback(() => {
    const id = cutSeq.current++;
    const bmin = model?.mesh_summary.bbox_min ?? [0, 0, 0];
    const bmax = model?.mesh_summary.bbox_max ?? [0, 0, 0];
    mutateCuts((prev) => [
      ...prev,
      {
        id,
        label: `${COPY[lang].cutLabel.plane} #${id}`,
        origin: [(bmin[0] + bmax[0]) / 2, (bmin[1] + bmax[1]) / 2, (bmin[2] + bmax[2]) / 2],
        normal: [0, 0, 1],
        radius_mm: null,
        joint: splitParams.joint,
        radial_clear: splitParams.radial_clear,
        axial_clear: splitParams.axial_clear,
        chamfer: splitParams.chamfer,
        min_wall: splitParams.min_wall,
        enabled: true,
      },
    ]);
    selectCut(id);
    setShowSplitView(false);
  }, [model, lang, splitParams, mutateCuts, selectCut]);

  const handleBrushStroke = useCallback(
    async (
      points: [number, number, number][],
      normals: [number, number, number][],
      viewDir: [number, number, number],
      closedContour: boolean | null = null,
      kind?: 'seam',
    ): Promise<boolean> => {
      const surface = kind === 'seam' || tool === 'seam';
      if (splitting) return false;
      const current = session.start();
      try {
        const spec = await strokeToCut(points, normals, viewDir, closedContour, surface);
        if (!current()) return false;
        const id = cutSeq.current++;
        mutateCuts((prev) => [
          ...prev,
          withSourceStroke({
            ...spec,
            id,
            label: surface ? spec.label : `${COPY[lang].cutLabel.brush} #${id}`,
            stroke: surface ? spec.stroke ?? points : points,
            stroke_normals: normals,
            closed_contour: closedContour ?? spec.closed_contour ?? false,
            joint: surface ? 'keyed' : splitParams.joint,
            radial_clear: splitParams.radial_clear,
            axial_clear: splitParams.axial_clear,
            chamfer: splitParams.chamfer,
            min_wall: splitParams.min_wall,
            enabled: true,
          }),
        ]);
        selectCut(id);
        if (surface) setTool('orbit');
        return true;
      } catch (err) {
        if (current()) pushToast("err", String(err));
        return false;
      }
    },
    [lang, splitParams, mutateCuts, pushToast, selectCut, tool, session, splitting],
  );

  const handleBrushTooShort = useCallback(() => {
    pushToast("err", COPY[lang].toast.strokeTooShort);
  }, [lang, pushToast]);

  const handleAutoSuggest = async (surface: boolean) => {
    if (draftActive || !model || splitting) return;
    const current = session.start();
    setSplitting(true);
    try {
      const cuts = await suggestCuts(surface);
      if (!current()) return;
      if (surface && cutMode(cuts) !== 'surface') { pushToast('info', t.workspace.noSeams); return; }
      cutSeq.current = Math.max(cutSeq.current, ...cuts.map(c => c.id + 1));
      mutateCuts(() => cuts.map(withSourceStroke));
      setHiddenCutIds([]);
      selectCut(cuts[0]?.id ?? null);
      setTool('orbit');
    } catch (err) {
      if (current()) pushToast('err', String(err));
    } finally {
      if (current()) setSplitting(false);
    }
  };

  const runPreview = async (byColor: boolean, isolateCutId?: number) => {
    if (!model || draftActive || splitting) return;
    const mode = cutMode(cutSpecs);
    if (!byColor && mode === 'empty') return;
    if (!byColor && mode === 'mixed') { pushToast('err', t.workspace.mixed); return; }
    const surface = !byColor && mode === 'surface';
    const cuts = cutSpecs.filter(c => c.enabled).map(c => ({
      ...c, radial_clear: splitParams.radial_clear, axial_clear: splitParams.axial_clear,
      chamfer: splitParams.chamfer, min_wall: splitParams.min_wall,
    }));
    const current = session.start();
    resetReview();
    setSplitResult(null);
    setShowSplitView(false);
    setResultIsSurface(false);
    setSplitting(true);
    try {
      const res = byColor ? await splitByColor({
        joint: splitParams.joint,
        radial_clear: splitParams.radial_clear,
        axial_clear: splitParams.axial_clear,
        chamfer: splitParams.chamfer,
        min_wall: splitParams.min_wall,
        arrange_plate: splitParams.arrange_plate,
        small_patch_policy: smallPatchPolicy,
      }) : await splitMulti(cuts, splitParams.arrange_plate);
      if (!current()) return;
      const index = cuts.findIndex(c => c.id === isolateCutId);
      if (surface && index >= 0) {
        setIsolatedPart(index + 1);
        setSelectedPartId(index + 1);
      }
      setResultIsSurface(surface);
      setSplitResult(res);
      setShowSplitView(true);
      setTool('orbit');
      setExplodeMm(surface ? 30 : splitParams.arrange_plate ? 0 : 18);
      if (!canExport(res, surface ? cuts.length : 0)) pushToast('err', t.workspace.blocked);
    } catch (err) {
      if (current()) pushToast('err', String(err));
    } finally {
      if (current()) setSplitting(false);
    }
  };

  const handleExportSplit = useCallback(
    async (launchSolidcraft: boolean) => {
      if (!splitResult || !exportReady) { pushToast('err', t.solidcraft.exportNeedsSplit); return; }
      const current = session.current();
      try {
        let outPath: string | null = null;
        if (!launchSolidcraft && model) {
          const stem = model.file_name.replace(/\.[^.]+$/, "");
          outPath = await pickSavePath(`${stem}_split.3mf`, ["3mf", "stl"]);
          if (!outPath) return;
        }
        if (!current()) return;
        const res = await exportSplit(outPath, launchSolidcraft, !resultIsSurface && exportSmooth, splitResult.result_id);
        if (current()) pushToast(res.ok ? 'ok' : 'err', res.message);
      } catch (err) {
        if (current()) pushToast('err', String(err));
      }
    },
    [model, pushToast, exportSmooth, resultIsSurface, splitResult, exportReady, t, session],
  );

  // Single-owner keyboard dispatcher (SolidCraft-aligned); see lib/shortcuts.ts.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || searchOpen) return;
      const el = e.target as HTMLElement | null;
      const intent = matchShortcut(
        {
          key: e.key,
          code: e.code,
          ctrlKey: e.ctrlKey,
          metaKey: e.metaKey,
          shiftKey: e.shiftKey,
          altKey: e.altKey,
          isComposing: e.isComposing,
          targetTag: el?.tagName,
          isContentEditable: el?.isContentEditable,
        },
        {
          hasModel: model != null,
          activeTab,
          tool,
          showSplit: showSplitView,
          hasSplitResult: splitResult != null,
          hasSelectedCut: !reviewing && selectedCutId != null,
          brushDraft,
        },
      );
      if (!intent) return;
      const brushActive = drawing && !showSplitView;
      if (intent.type !== "tab") e.preventDefault();
      switch (intent.type) {
        case 'search':
          setSearchOpen(true);
          break;
        case 'toggleVisibility':
          if (reviewing && selectedPartId !== null) togglePart(selectedPartId);
          else if (!reviewing && selectedCutId !== null) toggleCut(selectedCutId);
          break;
        case "open":
          void handleBrowse();
          break;
        case "exportSplit":
          if (splitResult) void handleExportSplit(false);
          else pushToast("err", COPY[lang].solidcraft.exportNeedsSplit);
          break;
        case "tab":
          navigate(intent.tab);
          break;
        case "camera":
          setCameraViewReq((r) => ({ view: intent.view, seq: (r?.seq ?? 0) + 1 }));
          break;
        case "wireframe":
          setWireframe((v) => !v);
          break;
        case "plate":
          setShowPlate((v) => !v);
          break;
        case "toggleView":
          if (splitResult && !draftActive) setShowSplitView((v) => !v);
          break;
        case "toggleCutEnabled":
          mutateCuts((prev) => prev.map((c) => (c.id === selectedCutId ? { ...c, enabled: !c.enabled } : c)));
          break;
        case "tool":
          handleSetTool(intent.tool);
          break;
        case "focusTransform":
          if (tool !== "orbit") handleSetTool("orbit");
          if (selectedCutId != null) setFocusTransformSeq((n) => n + 1);
          break;
        case "undo":
          handleUndoCuts();
          break;
        case "redo":
          handleRedoCuts();
          break;
        case "deleteCut":
          mutateCuts((prev) => prev.filter((c) => c.id !== selectedCutId));
          setSelectedCutId(null);
          break;
        case "escape":
          if (reviewing) { setSelectedPartId(null); setIsolatedPart(null); setHiddenPartIds([]); }
          else if (selectedPointIndex !== null) setSelectedPointIndex(null);
          else if (!brushActive) { setTool('orbit'); selectCut(null); }
          break;
        case "brush":
          setBrushActionReq((r) => ({ action: intent.action, seq: (r?.seq ?? 0) + 1 }));
          break;
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    model,
    activeTab,
    tool,
    showSplitView,
    splitResult,
    selectedCutId,
    brushDraft, drawing, draftActive, searchOpen, reviewing, selectedPartId, selectedPointIndex,
    togglePart, toggleCut, selectCut, navigate,
    lang,
    handleBrowse,
    handleExportSplit,
    handleSetTool,
    handleUndoCuts,
    handleRedoCuts,
    mutateCuts,
    pushToast,
  ]);

  const handleRunSlicer = useCallback(async () => {
    if (!model) return;
    setSlicing(true);
    try {
      const [metrics, cost] = await runSlicer(req, power);
      setModel((prev) => (prev ? { ...prev, slicer_metrics: metrics, cost } : prev));
      pushToast("ok", COPY[lang].toast.slicerDone);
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

  const modelHeightMm = model?.mesh_summary.bbox_mm[2];
  const splitActive = activeTab === 'split' && !!model;
  const draftAction = (action: BrushAction) => setBrushActionReq(req => ({action, seq: (req?.seq ?? 0) + 1}));

  const modelMinZ = model ? model.mesh_summary.bbox_min[2] : 0;


  return (
    <div className="studio-app flex flex-col h-screen w-screen overflow-hidden">
      <header className="studio-header">
        <div className="studio-file">
          <div className="studio-brand"><InvoraLogoMark className="w-8 h-8" /><span>{t.appName}</span></div>
          <button type="button" className="studio-open" onClick={handleBrowse}
            aria-label={model ? `${t.changeFile}: ${model.file_name}` : t.openFile} title={model?.file_name ?? t.openFile}>
            <FolderOpen/><span>{model?.file_name ?? t.openFile}</span>{model && <ChevronDown/>}
          </button>
        </div>
        <nav aria-label={t.workspace.chooseTab} className="studio-nav">
          {tabItems.map(tab => <button key={tab.id} type="button" title={tab.label} aria-label={tab.label}
            aria-current={activeTab === tab.id ? 'page' : undefined} onClick={() => navigate(tab.id)}>
            {tab.icon}<span>{tab.label}</span>
          </button>)}
        </nav>
        <div className="studio-controls">
          {update?.has_update && <button type="button" className="studio-update" onClick={() => navigate('install')}
            title={`${t.install.updateAvailable} · v${update.latest_version}`} aria-label={t.install.updateAvailable}><Download/></button>}
          <button type="button" onClick={() => setSearchOpen(true)} aria-label={t.solidcraft.shortcutsCard} title={t.solidcraft.shortcutsCard + ' (S)'}><Keyboard/></button>
          <button type="button" className="studio-locale" onClick={() => setLang(lang === 'vi' ? 'en' : 'vi')}
            aria-label={lang === 'vi' ? 'Switch to English' : 'Chuyển sang Tiếng Việt'} title={lang === 'vi' ? 'English' : 'Tiếng Việt'}>{lang.toUpperCase()}</button>
          <button type="button" aria-label={t.toggleTheme} title={t.toggleTheme} aria-pressed={theme === 'dark'}
            onClick={() => setTheme(prev => prev === 'light' ? 'dark' : 'light')}>{theme === 'light' ? <Moon/> : <Sun/>}</button>
        </div>
      </header>

      {/* Main Studio Body: 3D Viewport + Right Inspector */}
      <main className="studio-body flex-1 flex min-h-0 overflow-hidden">
        {/* Left/Center 3D Studio Viewport */}
        <div className="relative flex-1 flex min-w-0 min-h-0">
        <ErrorBoundary lang={lang} compact>
        <Viewport3D
          parts={model?.preview_parts ?? []}
          splitParts={splitResult?.preview_parts ?? null}
          showSplit={reviewing}
          onToggleSplitView={setShowSplitView}
          splitActive={splitActive}
          resultIsSurface={resultIsSurface}
          reports={splitResult?.reports}
          hiddenCutIds={hiddenCutIds}
          hiddenPartIds={reviewing ? hiddenPartIds : undefined}
          selectedPointIndex={selectedPointIndex}
          onSelectPoint={setSelectedPointIndex}
          selectedPartId={reviewing ? selectedPartId : null}
          onSelectPart={setSelectedPartId}
          isolatedPart={reviewing ? isolatedPart : null}
          onIsolatePart={setIsolatedPart}
          showJoints={reviewing && showJoints}
          jointFocusReq={reviewing ? jointFocusReq : null}
          pointMoveReq={pointMoveReq}
          onPointDragMm={setPointDragMm}
          joints={joints}
          explodeMm={explodeMm}
          onExplodeChange={setExplodeMm}
          cutPlaneZ={null}
          cutSpecs={activeTab === "split" ? cutSpecs : []}
          selectedCutId={selectedCutId}
          tool={activeTab === "split" ? tool : "orbit"}
          onPickCutPoint={handlePickCutPoint}
          onSelectCut={selectCut}
          onUpdateCut={commitGesture}
          cameraViewReq={cameraViewReq}
          wireframe={wireframe}
          onToggleWireframe={() => setWireframe((v) => !v)}
          showPlate={showPlate}
          onTogglePlate={() => setShowPlate((v) => !v)}
          brushActionReq={brushActionReq}
          onBrushDraftState={setBrushDraft}
          onBrushStroke={handleBrushStroke}
          onBrushTooShort={handleBrushTooShort}
          modelMinZ={modelMinZ}
          theme={theme}
          lang={lang}
          loading={loading}
        />
        </ErrorBoundary>
          {model && <CanvasTools lang={lang} tool={tool} editing={splitActive && !reviewing}
            busy={splitting || draftActive} onSetTool={handleSetTool} onAddPlane={handleAddPlane} onCamera={requestView}
            canUndo={draftActive ? brushDraft.canUndo : cutHistory.length > 0}
            canRedo={drawing && brushDraft.canRedo || !draftActive && redoCuts.length > 0}
            onUndo={draftActive ? () => draftAction('undo') : handleUndoCuts}
            onRedo={drawing && brushDraft.canRedo ? () => draftAction('redo') : handleRedoCuts}/>}

          {/* Welcome Empty State: sibling of the viewport so a WebGL/viewport failure never hides it */}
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
        </div>

        {/* Right Studio Inspector */}
        {splitActive && collapsed ? (
          <button className="studio-restore" title={t.workspace.openPanel} aria-label={t.workspace.openPanel}
            type="button" onClick={() => setCollapsed(false)}><PanelRightOpen size={18}/></button>
        ) : <aside className={`studio-inspector${splitActive ? ' inspector-split' : ''}`}>
          <div className={splitActive ? 'flex flex-1 flex-col min-h-0' : 'flex-1 overflow-y-auto studio-scroll p-4'}>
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
              <div className="h-full flex flex-col items-center justify-center text-center px-2 space-y-4">
                <div
                  className="w-10 h-10 rounded-xl flex items-center justify-center"
                  style={{ background: "var(--studio-well)", color: "var(--studio-ink-muted)" }}
                >
                  {tabItems.find((x) => x.id === activeTab)?.icon ?? <FileBox className="w-5 h-5" />}
                </div>
                <div className="space-y-1">
                  <div className="text-sm font-semibold" style={{ color: "var(--studio-ink)" }}>
                    {t.noFile}
                  </div>
                  <p className="text-xs leading-relaxed" style={{ color: "var(--studio-ink-muted)" }}>
                    {t.emptyGuide[activeTab] || t.dropSubtitle}
                  </p>
                </div>
                <StudioButton variant="primary" className="w-full py-2" onClick={handleBrowse}>
                  <FolderOpen className="w-4 h-4" />
                  {t.browseBtn}
                </StudioButton>
                {env && env.samples.length > 0 && (
                  <div className="w-full space-y-1.5 text-left">
                    <div className="text-[11.5px] font-medium" style={{ color: "var(--studio-ink-muted)" }}>
                      {t.quickSamples}
                    </div>
                    {env.samples.slice(0, 3).map((s) => (
                      <button
                        key={s.path}
                        type="button"
                        onClick={() => void handleOpenPath(s.path)}
                        className="studio-btn w-full flex items-center justify-between gap-2 px-3 py-2 rounded-lg border text-xs text-left"
                        style={{
                          background: "var(--studio-well)",
                          borderColor: "var(--studio-border)",
                          color: "var(--studio-ink)",
                        }}
                      >
                        <span className="truncate font-medium">{s.name}</span>
                        <span className="font-mono-num text-[11px] shrink-0" style={{ color: "var(--studio-ink-muted)" }}>
                          {s.size_mb} MB
                        </span>
                      </button>
                    ))}
                  </div>
                )}
              </div>
            ) : activeTab === "analyze" ? (
              <AnalyzeTab model={model} lang={lang} onNavigate={navigate} />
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
                tool={tool}
                modelBounds={{ min: model.mesh_summary.bbox_min, max: model.mesh_summary.bbox_max }}
                canUndo={cutHistory.length > 0}
                result={splitResult}
                splitting={splitting}
                colorCount={model.color_count}
                smallPatchPolicy={smallPatchPolicy}
                onChangeSmallPatchPolicy={policy => { invalidate(); setSmallPatchPolicy(policy); }}
                onSplitByColor={() => void runPreview(true)}
                lang={lang}
                onUpdateParams={patch => { invalidate(); setSplitParams(prev => ({ ...prev, ...patch })); }}
                onCollapse={() => setCollapsed(true)}
                showSplit={reviewing}
                onToggleSplitView={setShowSplitView}
                draftActive={draftActive}
                canExport={exportReady}
                resultIsSurface={resultIsSurface}
                hiddenCutIds={hiddenCutIds}
                onToggleCutVisibility={toggleCut}
                selectedPointIndex={selectedPointIndex}
                onSelectPoint={setSelectedPointIndex}
                pointDragMm={pointDragMm}
                initialStroke={sourceStroke(cutSpecs.find(c => c.id === selectedCutId))}
                onMovePoint={deltaMm => setPointMoveReq(r => ({deltaMm, seq: (r?.seq ?? 0) + 1}))}
                isolatedPart={isolatedPart}
                onIsolatePart={id => {
                  setIsolatedPart(id);
                  setHiddenPartIds([]);
                  setSelectedPartId(id);
                  requestView('fit');
                }}
                hiddenPartIds={hiddenPartIds}
                onTogglePartVisibility={togglePart}
                selectedPartId={selectedPartId}
                onSelectPart={setSelectedPartId}
                onFocusJoint={focusJoint}
                showJoints={showJoints}
                onShowJoints={setShowJoints}
                explodeMm={explodeMm}
                onExplodeChange={setExplodeMm}
                onShowAll={showAll}
                onSetTool={handleSetTool}
                onAddPlane={handleAddPlane}
                onUndo={handleUndoCuts}
                canRedo={redoCuts.length > 0}
                onRedo={handleRedoCuts}
                focusTransformSeq={focusTransformSeq}
                onClearCuts={handleClearCuts}
                onAutoSuggest={handleAutoSuggest}
                onSelectCut={selectCut}
                onUpdateCut={(id, patch) =>
                  mutateCuts(prev => prev.map(c => c.id === id ? { ...c, ...patch } : c), patch.stroke ? undefined : id)
                }
                onRemoveCut={(id) => {
                  mutateCuts((prev) => prev.filter((c) => c.id !== id));
                  setSelectedCutId((cur) => (cur === id ? null : cur));
                }}
                onRunMultiSplit={id => void runPreview(false, id)}
                exportSmooth={exportSmooth}
                onChangeExportSmooth={setExportSmooth}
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
        </aside>}
      </main>
      <footer className="studio-footer">
        <span className="mouse-hints"><Mouse size={15}/>{t.viewport.hint}</span>
        {model && <>
          <span className="triangle-label">{model.mesh_summary.total_triangles.toLocaleString(lang)} {t.analyze.triangles.toLowerCase()}</span>
          <span className="height-label">{t.workspace.height} {modelHeightMm?.toLocaleString(lang, {maximumFractionDigits: 2})} mm</span>
        </>}
        <span className="printer-label"><Printer size={15}/>{req.printer} · {req.nozzle} mm</span>
        <span>{!isTauriRuntime() ? t.workspace.demo : reviewing ? t.workspace.preview : model ? t.workspace.original : t.noFile}</span>
      </footer>
      {searchOpen && <ShortcutSearch lang={lang} onClose={() => setSearchOpen(false)}/>}
      <ToastStack
        toasts={toasts}
        onDismiss={(id) => setToasts((prev) => prev.filter((item) => item.id !== id))}
      />
    </div>
  );
}
