// Pure keyboard shortcut dispatch (SolidCraft-aligned). Erasable TypeScript only: no DOM / Tauri / three imports.
import type { CameraPreset, WorkflowTab, ViewportTool } from "./types.ts";

export type { CameraPreset } from "./types.ts";
export type BrushAction = "draw" | "erase" | "undo" | "redo" | "clear" | "confirm";

export interface ShortcutSpec {
  id: string;
  keys: string;
  solidcraftCmd: string;
  scope: "global" | "split" | "brush";
  labelEn: string;
  labelVi: string;
}

export const SOLIDCRAFT_SHORTCUTS: readonly ShortcutSpec[] = [
  { id: "view.home", keys: "Home", solidcraftCmd: "view.home", scope: "global", labelEn: "Home view", labelVi: "Về góc nhìn gốc" },
  { id: "view.fit", keys: "End / F6", solidcraftCmd: "view.fit", scope: "global", labelEn: "Fit selection or visible parts", labelVi: "Vừa vùng chọn hoặc các phần đang hiện" },
  { id: "view.normal_to", keys: "Ctrl+8", solidcraftCmd: "view.normal_to", scope: "split", labelEn: "Face the selected cut", labelVi: "Nhìn vuông góc với đường cắt" },
  { id: "ui.search", keys: "S", solidcraftCmd: "ui.search", scope: "global", labelEn: "Command search", labelVi: "Tìm lệnh" },
  { id: "view.front", keys: "Ctrl+1", solidcraftCmd: "view.front", scope: "global", labelEn: "Front view", labelVi: "Nhìn trước" },
  { id: "view.back", keys: "Ctrl+2", solidcraftCmd: "view.back", scope: "global", labelEn: "Back view", labelVi: "Nhìn sau" },
  { id: "view.left", keys: "Ctrl+3", solidcraftCmd: "view.left", scope: "global", labelEn: "Left view", labelVi: "Nhìn trái" },
  { id: "view.right", keys: "Ctrl+4", solidcraftCmd: "view.right", scope: "global", labelEn: "Right view", labelVi: "Nhìn phải" },
  { id: "view.top", keys: "Ctrl+5", solidcraftCmd: "view.top", scope: "global", labelEn: "Top view", labelVi: "Nhìn trên" },
  { id: "view.bottom", keys: "Ctrl+6", solidcraftCmd: "view.bottom", scope: "global", labelEn: "Bottom view", labelVi: "Nhìn dưới" },
  { id: "view.isometric", keys: "Ctrl+7", solidcraftCmd: "view.isometric", scope: "global", labelEn: "Isometric view", labelVi: "Nhìn iso" },
  { id: "edit.undo", keys: "Ctrl+Z", solidcraftCmd: "edit.undo", scope: "split", labelEn: "Undo", labelVi: "Hoàn tác" },
  { id: "edit.redo", keys: "Ctrl+Y / Ctrl+Shift+Z", solidcraftCmd: "edit.redo", scope: "split", labelEn: "Redo", labelVi: "Làm lại" },
  { id: "timeline.delete", keys: "Delete / Backspace", solidcraftCmd: "timeline.delete", scope: "split", labelEn: "Delete cut / clear brush", labelVi: "Xóa mặt cắt / nét vẽ" },
  { id: "doc.open", keys: "Ctrl+O", solidcraftCmd: "doc.open", scope: "global", labelEn: "Open model", labelVi: "Mở mô hình" },
  { id: "file.save", keys: "Ctrl+S", solidcraftCmd: "file.save", scope: "global", labelEn: "Export split .3mf", labelVi: "Xuất .3mf đã cắt" },
  { id: "solid.move", keys: "M", solidcraftCmd: "solid.move", scope: "split", labelEn: "Click-3D place cut", labelVi: "Đặt mặt cắt trên 3D" },
  { id: "sketch.transform", keys: "G", solidcraftCmd: "sketch.transform", scope: "split", labelEn: "Gizmo / numeric transform", labelVi: "Gizmo / nhập số" },
  { id: "appearance.paint", keys: "B", solidcraftCmd: "appearance.paint", scope: "split", labelEn: "3D pen brush", labelVi: "Bút vẽ 3D" },
  { id: "brush.erase", keys: "E", solidcraftCmd: "appearance.erase", scope: "brush", labelEn: "Erase stroke", labelVi: "Xóa nét" },
  { id: "brush.clear", keys: "X", solidcraftCmd: "appearance.clear", scope: "brush", labelEn: "Clear brush draft", labelVi: "Xóa nháp" },
  { id: "brush.confirm", keys: "Enter", solidcraftCmd: "appearance.confirm", scope: "brush", labelEn: "Confirm stroke", labelVi: "Xác nhận nét vẽ" },
  { id: "ui.toggle_visibility", keys: "V", solidcraftCmd: "ui.toggle_visibility", scope: "split", labelEn: "Show or hide selection", labelVi: "Ẩn hoặc hiện vùng chọn" },
  { id: "view.visual_style", keys: "W", solidcraftCmd: "view.visual_style", scope: "global", labelEn: "Wireframe", labelVi: "Khung dây" },
  { id: "view.grid", keys: "P", solidcraftCmd: "view.grid", scope: "global", labelEn: "Build plate", labelVi: "Bàn in" },
  { id: "ui.cancel", keys: "Escape", solidcraftCmd: "ui.cancel", scope: "split", labelEn: "Cancel brush / back to orbit", labelVi: "Hủy / về xoay" },
  { id: "ui.orbit", keys: "O", solidcraftCmd: "ui.orbit", scope: "split", labelEn: "Orbit tool", labelVi: "Công cụ xoay" },
  { id: "ui.tabs", keys: "1-5", solidcraftCmd: "ui.tabs", scope: "global", labelEn: "Switch tab", labelVi: "Chuyển tab" },
];

export type ShortcutIntent =
  | { type: "open" }
  | { type: "exportSplit" }
  | { type: "tab"; tab: WorkflowTab }
  | { type: "camera"; view: CameraPreset }
  | { type: "wireframe" }
  | { type: "plate" }
  | { type: "search" }
  | { type: "toggleVisibility" }
  | { type: "toggleView" }
  | { type: "toggleCutEnabled" }
  | { type: "tool"; tool: ViewportTool }
  | { type: "focusTransform" }
  | { type: "undo" }
  | { type: "redo" }
  | { type: "deleteCut" }
  | { type: "escape" }
  | { type: "brush"; action: BrushAction };

export interface ShortcutEvent {
  key: string;
  code?: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
  isComposing?: boolean;
  targetTag?: string;
  isContentEditable?: boolean;
}

export interface ShortcutContext {
  hasModel: boolean;
  activeTab: WorkflowTab;
  tool: ViewportTool;
  showSplit: boolean;
  hasSplitResult: boolean;
  hasSelectedCut: boolean;
  brushDraft: { hasStrokes: boolean; canUndo: boolean; canRedo: boolean };
}

const TABS: readonly WorkflowTab[] = ["analyze", "preset", "split", "cost", "install"];
const CTRL_VIEWS: readonly CameraPreset[] = ["front", "back", "left", "right", "top", "bottom", "iso"];

export function isTextEntryTarget(ev: Pick<ShortcutEvent, "targetTag" | "isContentEditable" | "isComposing">): boolean {
  const tag = (ev.targetTag ?? "").toUpperCase();
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || !!ev.isContentEditable || !!ev.isComposing;
}

export function matchShortcut(ev: ShortcutEvent, ctx: ShortcutContext): ShortcutIntent | null {
  const mod = !!ev.ctrlKey || !!ev.metaKey;
  const key = ev.key.length === 1 ? ev.key.toLowerCase() : ev.key;
  if (isTextEntryTarget(ev)) return null;
  if (ev.targetTag?.toUpperCase() === "BUTTON" && (key === "Enter" || key === " ")) return null;
  const seamActive = ctx.tool === "seam" && !ctx.showSplit;
  const brushActive = ctx.tool === "brush" && !ctx.showSplit;
  const onSplit = ctx.activeTab === "split" && ctx.hasModel;

  if (mod && !ev.altKey) {
    if (key === "o") return { type: "open" };
    if (key === "s" && !ev.shiftKey) return { type: "exportSplit" };
    if (key >= "1" && key <= "7" && ctx.hasModel) return { type: "camera", view: CTRL_VIEWS[Number(key) - 1] };
    if (!onSplit) return null;
    const redo = key === "y" || (key === "z" && !!ev.shiftKey);
    if (key === "z" && !ev.shiftKey) return (brushActive || seamActive) && ctx.brushDraft.canUndo ? { type: "brush", action: "undo" } : { type: "undo" };
    if (redo) return (brushActive || seamActive) && ctx.brushDraft.canRedo ? { type: "brush", action: "redo" } : { type: "redo" };
    return null;
  }
  if (mod || ev.altKey) return null;
  if (key === "s") return { type: "search" };

  if (key >= "1" && key <= "5") return { type: "tab", tab: TABS[Number(key) - 1] };
  if (ctx.hasModel) {
    if (key === "Home") return { type: "camera", view: "home" };
    if (key === "End" || key === "F6" || key === "f") return { type: "camera", view: "fit" };
    if (key === "w") return { type: "wireframe" };
    if (key === "p") return { type: "plate" };
  }
  if (!onSplit) return null;

  if (seamActive) {
    if (key === "Enter") return { type: "brush", action: "confirm" };
    if (key === "Delete" || key === "Backspace") return ctx.brushDraft.canUndo ? { type: "brush", action: "undo" } : null;
    if (key === "Escape" && ctx.brushDraft.hasStrokes) return { type: "brush", action: "clear" };
  }
  if (brushActive) {
    if (key === "Enter") return { type: "brush", action: "confirm" };
    if (key === "e") return { type: "brush", action: "erase" };
    if (key === "x") return ctx.brushDraft.hasStrokes ? { type: "brush", action: "clear" } : null;
  }
  switch (key) {
    case "m": return { type: "tool", tool: "pick" };
    case "b": return brushActive ? { type: "brush", action: "draw" } : { type: "tool", tool: "brush" };
    case "g": return { type: "focusTransform" };
    case "o": return { type: "tool", tool: "orbit" };
    case "v": return { type: "toggleVisibility" };
    case "Delete":
    case "Backspace":
      if (brushActive && ctx.brushDraft.hasStrokes) return { type: "brush", action: "clear" };
      return !ctx.showSplit && ctx.hasSelectedCut ? { type: "deleteCut" } : null;
    case "Escape":
      if (brushActive && ctx.brushDraft.hasStrokes) return { type: "brush", action: "clear" };
      if (ctx.tool !== "orbit") return { type: "tool", tool: "orbit" };
      return ctx.hasSelectedCut || ctx.showSplit ? { type: "escape" } : null;
    default: return null;
  }
}

export function normalToSphericalDeg(
  n: readonly [number, number, number],
  fallbackAzimuthDeg?: number,
): { tiltDeg: number; azimuthDeg: number } {
  const fb = fallbackAzimuthDeg ?? 0;
  const len = Math.hypot(n[0], n[1], n[2]);
  if (!Number.isFinite(len) || len < 1e-9) return { tiltDeg: 0, azimuthDeg: fb };
  const tiltDeg = (Math.acos(Math.max(-1, Math.min(1, n[2] / len))) * 180) / Math.PI;
  const horiz = Math.hypot(n[0], n[1]) / len;
  const azimuthDeg = horiz < 1e-6 ? fb : (Math.atan2(n[1], n[0]) * 180) / Math.PI;
  return { tiltDeg, azimuthDeg };
}

export function sphericalDegToNormal(tiltDeg: number, azimuthDeg: number): [number, number, number] {
  if (!Number.isFinite(tiltDeg) || !Number.isFinite(azimuthDeg)) return [0, 0, 1];
  const t = (Math.max(0, Math.min(180, tiltDeg)) * Math.PI) / 180;
  const a = (((((azimuthDeg + 180) % 360) + 360) % 360) - 180) * (Math.PI / 180);
  return [Math.sin(t) * Math.cos(a), Math.sin(t) * Math.sin(a), Math.cos(t)];
}

export function originZToBottomMm(originZ: number, modelMinZ: number): number {
  return Number.isFinite(originZ) && Number.isFinite(modelMinZ) ? originZ - modelMinZ : 0;
}

export function bottomMmToOriginZ(zFromBottomMm: number, modelMinZ: number): number {
  return Number.isFinite(zFromBottomMm) && Number.isFinite(modelMinZ) ? zFromBottomMm + modelMinZ : 0;
}
