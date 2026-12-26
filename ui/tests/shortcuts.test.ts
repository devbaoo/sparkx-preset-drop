import { test } from "node:test";
import assert from "node:assert/strict";
import {
  SOLIDCRAFT_SHORTCUTS,
  matchShortcut,
  isTextEntryTarget,
  normalToSphericalDeg,
  sphericalDegToNormal,
  originZToBottomMm,
  bottomMmToOriginZ,
} from "../src/lib/shortcuts.ts";
import type { ShortcutContext, ShortcutEvent } from "../src/lib/shortcuts.ts";

const ctx = (over: Partial<ShortcutContext> = {}): ShortcutContext => ({
  hasModel: true,
  activeTab: "split",
  tool: "orbit",
  showSplit: false,
  hasSplitResult: false,
  hasSelectedCut: false,
  brushDraft: { hasStrokes: false, canUndo: false, canRedo: false },
  ...over,
});
const brushCtx = (over: Partial<ShortcutContext["brushDraft"]> = {}) =>
  ctx({ tool: "brush", brushDraft: { hasStrokes: true, canUndo: true, canRedo: true, ...over } });
const ev = (key: string, over: Partial<ShortcutEvent> = {}): ShortcutEvent => ({ key, ...over });
const ctrl = (key: string, over: Partial<ShortcutEvent> = {}) => ev(key, { ctrlKey: true, ...over });

test("registry covers every documented shortcut id", () => {
  const ids = SOLIDCRAFT_SHORTCUTS.map((s) => s.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ["view.home", "view.fit", "view.isometric", "edit.undo", "edit.redo", "doc.open", "file.save", "ui.tabs"]) {
    assert.ok(ids.includes(id), id);
  }
});

test("Ctrl+1..7 are camera views, never tab switches", () => {
  const views = ["front", "back", "left", "right", "top", "bottom", "iso"];
  views.forEach((view, i) => {
    assert.deepEqual(matchShortcut(ctrl(String(i + 1)), ctx()), { type: "camera", view });
  });
  assert.equal(matchShortcut(ctrl("8"), ctx()), null);
  assert.equal(matchShortcut(ctrl("1", { targetTag: "INPUT" }), ctx()), null);
});

test("Home / End / F camera views", () => {
  assert.deepEqual(matchShortcut(ev("Home"), ctx()), { type: "camera", view: "home" });
  assert.deepEqual(matchShortcut(ev("End"), ctx()), { type: "camera", view: "fit" });
  assert.deepEqual(matchShortcut(ev("F6"), ctx()), { type: "camera", view: "fit" });
  assert.deepEqual(matchShortcut(ev("f"), ctx()), { type: "camera", view: "fit" });
  assert.equal(matchShortcut(ev("Home"), ctx({ hasModel: false })), null);
});

test("plain 1..5 switch tabs", () => {
  const tabs = ["analyze", "preset", "split", "cost", "install"];
  tabs.forEach((tab, i) => assert.deepEqual(matchShortcut(ev(String(i + 1)), ctx()), { type: "tab", tab }));
  assert.equal(matchShortcut(ev("6"), ctx()), null);
});

test("text entry guard: no hijack in INPUT/TEXTAREA/SELECT/contentEditable/IME", () => {
  for (const t of [{ targetTag: "INPUT" }, { targetTag: "textarea" }, { targetTag: "SELECT" }, { isContentEditable: true }, { isComposing: true }]) {
    for (const k of ["1", "5", "m", "g", "b", "w", "p", "f", "e", "x", "Enter", "Delete", "Backspace", "Escape", "Home"]) {
      assert.equal(matchShortcut(ev(k, t), brushCtx()), null, `${k} ${JSON.stringify(t)}`);
    }
    for (const k of ["o", "s", "1", "z"]) assert.equal(matchShortcut(ctrl(k, t), ctx()), null);
    assert.ok(isTextEntryTarget(t));
  }
  assert.equal(isTextEntryTarget({ targetTag: "CANVAS" }), false);
  assert.equal(isTextEntryTarget({}), false);
});

test("Ctrl+O / Ctrl+S / Meta variants", () => {
  assert.deepEqual(matchShortcut(ctrl("o"), ctx({ hasModel: false, activeTab: "analyze" })), { type: "open" });
  assert.deepEqual(matchShortcut(ctrl("S"), ctx()), { type: "exportSplit" });
  assert.deepEqual(matchShortcut(ev("s", { metaKey: true }), ctx()), { type: "exportSplit" });
  assert.equal(matchShortcut(ctrl("o", { targetTag: "INPUT" }), ctx()), null);
  assert.equal(matchShortcut(ctrl("s", { isComposing: true }), ctx()), null);
  assert.equal(matchShortcut(ctrl("o", { altKey: true }), ctx()), null);
});

test("tool / view letters on split tab", () => {
  assert.deepEqual(matchShortcut(ev("m"), ctx()), { type: "tool", tool: "pick" });
  assert.deepEqual(matchShortcut(ev("G"), ctx()), { type: "focusTransform" });
  assert.deepEqual(matchShortcut(ev("b"), ctx()), { type: "tool", tool: "brush" });
  assert.deepEqual(matchShortcut(ev("b"), brushCtx()), { type: "brush", action: "draw" });
  assert.deepEqual(matchShortcut(ev("o"), ctx()), { type: "tool", tool: "orbit" });
  assert.deepEqual(matchShortcut(ev("w"), ctx()), { type: "wireframe" });
  assert.deepEqual(matchShortcut(ev("p"), ctx()), { type: "plate" });
  assert.equal(matchShortcut(ev("i"), ctx()), null);
  assert.equal(matchShortcut(ev("m"), ctx({ activeTab: "cost" })), null);
});

test("V never modifies manufacturing settings; S searches commands", () => {
  for (const over of [{ hasSplitResult: true }, { hasSelectedCut: true }]) {
    assert.deepEqual(matchShortcut(ev("v"), ctx(over)), { type: "toggleVisibility" });
  }
  assert.deepEqual(matchShortcut(ev("s"), ctx()), { type: "search" });
  assert.deepEqual(matchShortcut(ev("Escape"), ctx({ hasSelectedCut: true })), { type: "escape" });
});

test("surface knots have their own undo/redo, confirm and cancel; Delete cannot remove a whole seam mid-draw", () => {
  const s = { ...brushCtx(), tool: "seam" as const };
  assert.deepEqual(matchShortcut(ctrl("z"), s), { type: "brush", action: "undo" });
  assert.deepEqual(matchShortcut(ctrl("y"), s), { type: "brush", action: "redo" });
  assert.deepEqual(matchShortcut(ev("Enter"), s), { type: "brush", action: "confirm" });
  assert.deepEqual(matchShortcut(ev("Escape"), s), { type: "brush", action: "clear" });
  assert.deepEqual(matchShortcut(ev("Delete"), s), { type: "brush", action: "undo" });
  assert.equal(matchShortcut(ev("Delete"), ctx({ tool: "seam", hasSelectedCut: true })), null);
});

test("brush keys: E erase, X clear, Enter confirm", () => {
  assert.deepEqual(matchShortcut(ev("e"), brushCtx()), { type: "brush", action: "erase" });
  assert.deepEqual(matchShortcut(ev("x"), brushCtx()), { type: "brush", action: "clear" });
  assert.equal(matchShortcut(ev("x"), brushCtx({ hasStrokes: false })), null);
  assert.deepEqual(matchShortcut(ev("Enter"), brushCtx()), { type: "brush", action: "confirm" });
  assert.equal(matchShortcut(ev("e"), ctx()), null);
  assert.equal(matchShortcut(ev("Enter"), ctx()), null);
});

test("Delete / Backspace / Escape", () => {
  for (const k of ["Delete", "Backspace"]) {
    assert.deepEqual(matchShortcut(ev(k), ctx({ hasSelectedCut: true })), { type: "deleteCut" });
    assert.deepEqual(matchShortcut(ev(k), brushCtx()), { type: "brush", action: "clear" });
    assert.equal(matchShortcut(ev(k), ctx()), null);
  }
  assert.deepEqual(matchShortcut(ev("Escape"), ctx({ tool: "pick" })), { type: "tool", tool: "orbit" });
  assert.deepEqual(matchShortcut(ev("Escape"), brushCtx()), { type: "brush", action: "clear" });
  assert.equal(matchShortcut(ev("Escape"), ctx()), null);
});

test("review never deletes a hidden source cut; draft mode protects against shortcut collisions", () => {
  const review = ctx({ showSplit: true, hasSelectedCut: true, hasSplitResult: true });
  assert.equal(matchShortcut(ev("Delete"), review), null);
  assert.equal(matchShortcut(ev("Backspace"), review), null);
  assert.equal(matchShortcut(ev("Enter", {targetTag:"BUTTON"}),brushCtx()),null);
  assert.equal(matchShortcut(ctrl("s", {shiftKey:true}),ctx()),null);
});

test("undo / redo", () => {
  assert.deepEqual(matchShortcut(ctrl("z"), ctx()), { type: "undo" });
  assert.deepEqual(matchShortcut(ctrl("y"), ctx()), { type: "redo" });
  assert.deepEqual(matchShortcut(ctrl("z", { shiftKey: true }), ctx()), { type: "redo" });
  assert.deepEqual(matchShortcut(ctrl("z"), brushCtx()), { type: "brush", action: "undo" });
  assert.deepEqual(matchShortcut(ctrl("y"), brushCtx()), { type: "brush", action: "redo" });
  assert.deepEqual(matchShortcut(ctrl("z"), brushCtx({ canUndo: false })), { type: "undo" });
  assert.equal(matchShortcut(ctrl("z"), ctx({ activeTab: "cost" })), null);
});

test("normal <-> spherical round-trip", () => {
  for (const [tilt, az] of [[30, 45], [90, -120], [150, 170], [10, 0], [60, -179]]) {
    const n = sphericalDegToNormal(tilt, az);
    assert.ok(Math.abs(Math.hypot(...n) - 1) < 1e-9);
    const s = normalToSphericalDeg(n);
    assert.ok(Math.abs(s.tiltDeg - tilt) < 1e-6, `tilt ${tilt}`);
    assert.ok(Math.abs(s.azimuthDeg - az) < 1e-6, `az ${az}`);
  }
  assert.deepEqual(sphericalDegToNormal(NaN, 0), [0, 0, 1]);
});

test("azimuth fallback preserved when tilt ~ 0 or 180", () => {
  assert.deepEqual(normalToSphericalDeg([0, 0, 1], 77), { tiltDeg: 0, azimuthDeg: 77 });
  const down = normalToSphericalDeg([0, 0, -1], -33);
  assert.ok(Math.abs(down.tiltDeg - 180) < 1e-9);
  assert.equal(down.azimuthDeg, -33);
  assert.equal(normalToSphericalDeg([0, 0, 1]).azimuthDeg, 0);
  assert.deepEqual(normalToSphericalDeg([0, 0, 0], 12), { tiltDeg: 0, azimuthDeg: 12 });
  const tiny = sphericalDegToNormal(1e-6, 99);
  assert.equal(normalToSphericalDeg(tiny, 99).azimuthDeg, 99);
});

test("originZ <-> bottom mm round-trip", () => {
  for (const [z, min] of [[10, -5], [0, 0], [-3.25, -20], [123.456, 1.5]]) {
    const b = originZToBottomMm(z, min);
    assert.ok(Math.abs(b - (z - min)) < 1e-12);
    assert.ok(Math.abs(bottomMmToOriginZ(b, min) - z) < 1e-12);
  }
  assert.equal(originZToBottomMm(NaN, 0), 0);
  assert.equal(bottomMmToOriginZ(1, Infinity), 0);
});
