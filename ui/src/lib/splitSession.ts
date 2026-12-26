import type { CutSpecDto, MultiSplitResponseDto, ViewportTool, WorkflowTab } from './types.ts';

export function leavesDraft(active: boolean, tool: ViewportTool, next: ViewportTool | WorkflowTab | 'open') {
  return active && next !== tool && next !== 'split';
}

/** Check the same revision after every await, including native Save As. */
export function createSplitSession() {
  let revision = 0;
  const current = () => {
    const ticket = revision;
    return () => ticket === revision;
  };
  return {
    start() { revision++; return current(); },
    current,
    invalidate() { revision++; },
  };
}

export function openInitialDocument(loads: ReturnType<typeof createSplitSession>, onOpen: (path: string) => void) {
  let started = false;
  return async (readPath: () => Promise<string | null>) => {
    if (started) return;
    started = true;
    const current = loads.current();
    const path = await readPath();
    if (path && current()) onOpen(path);
  };
}

export function cutMode(cuts: CutSpecDto[]) {
  const enabled = cuts.filter(c => c.enabled);
  const seams = enabled.filter(c => c.stroke_kind === 'seam');
  if (!enabled.length) return 'empty';
  if (!seams.length) return 'legacy';
  return seams.length === enabled.length ? 'surface' : 'mixed';
}

/** The bridge owns geometric checks. Never authorize an incomplete preview client-side. */
export function canExport(result: MultiSplitResponseDto | null, seamCount: number) {
  if (!result || !Number.isSafeInteger(result.result_id) || result.result_id <= 0) return false;
  if (!seamCount) return true;
  const ids = new Set(result.preview_parts.map(p => p.part_index));
  return result.all_watertight && result.part_count === seamCount + 1 &&
    ids.size === result.part_count && ids.has(0) && result.reports.length === seamCount &&
    result.reports.every((r, i) => ids.has(i + 1) && r.watertight_a && r.watertight_b && r.min_wall_ok &&
      r.interlock_depth_mm > 0 && r.joints.length > 0 && r.joints.every(j => j.radius_mm > 0 && j.depth_mm > 0));
}

/** Seam reports pair the socket on part zero with the peg on the selected part. */
export function inspectPair(ids: number[], index: number) {
  if (index <= 0 || !ids.includes(index) || !ids.includes(0)) return null;
  return ids.filter(i => i !== 0 && i !== index);
}

// Object spread retains this through immutable history edits. JSON IPC never sees it.
const source = Symbol('initial stroke');
type EditableCut = CutSpecDto & { [source]?: CutSpecDto['stroke'] };
export function withSourceStroke(cut: CutSpecDto): EditableCut {
  return cut.stroke_kind === 'seam' ? {...cut, [source]:cut.stroke} : cut;
}
export function sourceStroke(cut?: EditableCut) { return cut?.[source]; }

export function toggleHidden(ids: number[], index: number, isolated?: number | null) {
  const hidden = ids.includes(index) || (isolated != null && index !== isolated);
  return hidden ? ids.filter(i => i !== index) : [...ids, index];
}
