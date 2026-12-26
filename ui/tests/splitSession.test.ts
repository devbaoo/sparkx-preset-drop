import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { CutSpecDto, MultiSplitResponseDto } from '../src/lib/types.ts';
import { createSplitSession, canExport, cutMode, inspectPair, toggleHidden, withSourceStroke, sourceStroke, leavesDraft, openInitialDocument } from '../src/lib/splitSession.ts';

const seam: CutSpecDto = {
  id: 2, label: 'Neck', enabled: true, origin: [0, 0, 0], normal: [0, 0, 1], radius_mm: null,
  stroke_kind: 'seam', joint: 'keyed', closed_contour: true, stroke: [[2,0,0],[0,2,1],[-2,0,0],[0,-2,1]],
  radial_clear: 0.2, axial_clear: 0.25, min_wall: 1.6, chamfer: 0.6,
};
const plane: CutSpecDto = { ...seam, id: 3, stroke_kind: undefined, closed_contour: false, stroke: undefined };
const result = {
  result_id: 7, part_count: 2, all_watertight: true,
  preview_parts: [{part_index: 0}, {part_index: 1}],
  reports: [{ watertight_a: true, watertight_b: true, min_wall_ok: true,
    joints: [{id: 0, depth_mm: 4, radius_mm: 2}], interlock_depth_mm: 4 }],
} as MultiSplitResponseDto;

test('reset keeps the correct source loop across edits and repeated suggestion IDs, out of native payloads', () => {
  const original = withSourceStroke(seam);
  const edited = {...original,stroke:seam.stroke!.slice(1)};
  const other = withSourceStroke({...seam,stroke:edited.stroke});
  assert.deepEqual(sourceStroke(edited), seam.stroke);
  assert.deepEqual(sourceStroke(other), edited.stroke);
  assert.deepEqual(JSON.parse(JSON.stringify(original)), seam);
  assert.equal(sourceStroke(plane), undefined);
});

test('an unfinished brush or surface draft cannot be lost by changing tab, tool or opening another file', () => {
  for (const tool of ['brush','seam'] as const) {
    assert.equal(leavesDraft(true, tool, 'analyze'), true);
    assert.equal(leavesDraft(true, tool, 'open'), true);
    assert.equal(leavesDraft(true, tool, 'orbit'), true);
    assert.equal(leavesDraft(true, tool, tool), false);
    assert.equal(leavesDraft(true, tool, 'split'), false);
    assert.equal(leavesDraft(false, tool, 'analyze'), false);
  }
});

test('Open With ignores an empty path, duplicate mount, or user opening another document first', async () => {
  const opened: string[] = [];
  const onOpen = (path: string) => { opened.push(path); };
  const first = createSplitSession();
  const open = openInitialDocument(first, onOpen);
  await Promise.all([open(async () => 'figure.3mf'),open(async () => 'figure.3mf')]);
  const second = createSplitSession();
  const late = openInitialDocument(second, onOpen)(async () => 'old.stl');
  second.start();
  await late;
  await openInitialDocument(createSplitSession(), onOpen)(async () => null);
  assert.deepEqual(opened,['figure.3mf']);
});

test('late preview and delayed Save As cannot publish after a new edit or newer job', () => {
  const session = createSplitSession();
  const first = session.start();
  const newer = session.start();
  assert.equal(first(), false);
  assert.equal(newer(), true);
  const saving = session.current();
  session.invalidate();
  assert.equal(newer(), false);
  assert.equal(saving(), false);
});

test('disabled cuts are excluded; never mix surface and legacy operations', () => {
  assert.equal(cutMode([seam, plane]), 'mixed');
  assert.equal(cutMode([seam, {...plane,enabled:false}]), 'surface');
  assert.equal(cutMode([{...seam,enabled:false}, plane]), 'legacy');
  assert.equal(cutMode([]), 'empty');
});

test('a closed mesh without both halves of every joint cannot authorize a seam export', () => {
  assert.equal(canExport(result, 1), true);
  assert.equal(canExport(result, 2), false);
  assert.equal(canExport({...result, result_id: 0}, 1), false);
  assert.equal(canExport({...result, all_watertight:false}, 1), false);
  assert.equal(canExport({...result, preview_parts:result.preview_parts.slice(0,1)}, 1), false);
  for (const patch of [{joints:[]}, {min_wall_ok:false}, {watertight_a:false}, {interlock_depth_mm:0}]) {
    assert.equal(canExport({...result,reports:[{...result.reports[0],...patch}]}, 1), false);
  }
  assert.equal(canExport({...result,reports:[]}, 0), true, 'legacy/color workflows do not require a keyed seam');
});

test('joint close-up uses part indices, including socket zero, even in a reordered list', () => {
  assert.deepEqual(inspectPair([3,1,0,2],2), [3,1]);
  assert.equal(inspectPair([0,1],3), null);
  assert.equal(inspectPair([1,2],2), null);
  assert.equal(inspectPair([0,1],0), null);
  assert.deepEqual(toggleHidden([3,1], 1), [3]);
  assert.deepEqual(toggleHidden([3], 0), [3,0]);
  assert.deepEqual(toggleHidden([], 2, 1), [], 'showing a part hidden by solo leaves solo mode and shows that part');
  assert.deepEqual(toggleHidden([], 1, 1), [1]);
});
