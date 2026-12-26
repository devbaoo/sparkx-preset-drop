import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';

// Load the actual inspector (TSX/CSS imports) without opening a browser or listening on a port.
const vite = await createServer({
  configFile: false, root: resolve(import.meta.dirname, '..'), esbuild: { jsx: 'automatic' },
  server: { middlewareMode: true, hmr: false, ws: false, watch: null },
  optimizeDeps: { noDiscovery: true },
});
after(() => vite.close());
const { SplitTab } = await vite.ssrLoadModule('/src/tabs/SplitTab.tsx');
const seam = {
  id: 7, label: 'Neck', enabled: true, origin: [0,0,0], normal: [0,0,1], radius_mm: null,
  joint: 'keyed', stroke_kind: 'seam', closed_contour: true,
  stroke: [[1,0,0],[0,1,0],[-1,0,1],[0,-1,0]],
};
const plane = { ...seam, id: 12, stroke_kind: undefined, closed_contour: false, stroke: undefined };
const result = {
  result_id: 4, part_count: 2, all_watertight: true, warnings: [],
  preview_parts: [{ part_index: 1, name: 'Head' }, { part_index: 0, name: 'Torso' }],
  reports: [{
    joints: [{ id: 0, kind: 'KeyedPeg', depth_mm: 4, radius_mm: 2 }],
    watertight_a: true, watertight_b: true, min_wall_ok: true, warnings: [],
    interlock_depth_mm: 4, measured_radial_clear_mm: 0.19, measured_axial_clear_mm: 0.24,
    min_measured_wall_mm: 2.5, volume_error_pct: 0.1, cap_gap_mm: 0.001,
  }],
};
const render = (props = {}) => renderToStaticMarkup(createElement(SplitTab, {
  params: { radial_clear: 0.2, axial_clear: 0.25, arrange_plate: false },
  lang: 'vi', tool: 'orbit', modelBounds: { min: [0,0,0], max: [1,1,1] },
  cuts: [seam, { ...plane, enabled: false }], selectedCutId: 7, selectedPointIndex: 2,
  hiddenCutIds: [], hiddenPartIds: [], selectedPartId: 1, isolatedPart: null,
  resultIsSurface: true, canExport: true, explodeMm: 18, ...props,
}));
const text = (html: string) => html.replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');

test('surface editor follows selected seam, counts enabled cuts, excludes planar and dovetail controls', () => {
  const html = render();
  assert.match(text(html), /Gốc cổ.*Đầu và cổ/);
  assert.match(text(html), /Chốt khóa.*Chốt côn/);
  assert.match(text(html), /Xem trước 2 phần/);
  assert.doesNotMatch(text(html), /Đuôi én|Hướng mặt cắt/);
  assert.match(html, /value="0,20"/);
  assert.match(html, /value="0,25"/);
});

test('numeric edits require a selected knot, removal preserves at least four points', () => {
  const buttons = (html: string) => html.match(/<button[^>]+aria-label="Remove point"[^>]*>/)?.[0];
  const html = render({ lang: 'en' });
  assert.match(html, /Move point/);
  assert.match(buttons(html) ?? '', /disabled/);
  const editable = render({ lang: 'en', cuts: [{ ...seam, stroke: [...seam.stroke, [1, -1, 1]] }] });
  assert.ok(buttons(editable) && !buttons(editable)?.includes('disabled'));
  assert.doesNotMatch(render({ lang: 'en', selectedPointIndex: null }), /Move point/);
});

test('live displacement and reset are keyed to the selected seam, not the global undo stack', () => {
  const initialStroke = [...seam.stroke, [1,-1,1]];
  const html = render({ pointDragMm: 1.2, initialStroke });
  assert.match(text(html), /\+1,20 mm/);
  const reset = (html: string) => html.match(/<button[^>]+aria-label="Đặt lại đường cắt"[^>]*>/)?.[0];
  assert.ok(reset(html) && !reset(html)?.includes('disabled'));
  assert.match(reset(render({initialStroke: seam.stroke})) ?? '', /disabled/);
});

test('a mixed or unfinished plan cannot run a preview', () => {
  for (const html of [render({ cuts: [seam, plane] }), render({ draftActive: true })]) {
    assert.ok(html.split('<button').some(button => /disabled/.test(button) && /Xem trước/.test(button)));
  }
});

test('legacy plane retains transform, dovetail, color and patch workflow', () => {
  const html = render({ lang: 'en', cuts: [plane], selectedCutId: plane.id, colorCount: 3 });
  assert.match(text(html), /Dovetail/);
  assert.match(text(html), /Azimuth/);
  assert.match(text(html), /Split by Color/);
});

test('reordered preview uses actual pair, measured clearances and localized visibility', () => {
  const html = render({ showSplit: true, result, hiddenPartIds: [1] });
  assert.match(text(html), /Ghép lại.*Tách rời/);
  assert.match(text(html), /Chốt: Đầu và cổ.*Lỗ: Thân/);
  assert.match(text(html), /Chốt khóa.*2,00 mm.*4,00 mm/);
  assert.match(text(html), /0,19 mm.*0,24 mm/);
  assert.match(html, /aria-label="Hiện Đầu và cổ"/);
  assert.doesNotMatch(text(html), /Gợi ý tự động|Làm mượt/);
});

test('assembly order follows solver part indices rather than list or cut order', () => {
  const preview = {
    ...result, part_count: 3, assembly_order: [2, 1], reports: [...result.reports, ...result.reports],
    preview_parts: [...result.preview_parts, { part_index: 2, name: 'Left arm' }],
  };
  const html = render({ result: preview, showSplit: true });
  assert.match(text(html), /Thứ tự lắp.*1\. Tay trái.*2\. Đầu và cổ/);
});

test('blocked seam result cannot export or claim a ready fit; color results have no paired seam', () => {
  const invalid = render({ showSplit: true, canExport: false, result: { ...result, reports: [] } });
  assert.doesNotMatch(text(invalid), /Chốt:|Lỗ:/);
  assert.ok(invalid.split('<button').every(button => !/Xuất .3mf|Mở trong SolidCraft/.test(button) || /disabled/.test(button)));
  const color = render({ showSplit: true, result, resultIsSurface: false, lang: 'en' });
  assert.doesNotMatch(text(color), /Peg:|Socket:/);
  assert.match(text(color), /Smooth/);
});
