import {
  ArrowRight, ChevronDown, Eye, Focus, Palette, PanelRightClose, PenTool, Plus,
  RotateCcw, Scan, Sparkles, Spline, Trash2,
} from 'lucide-react';
import type {
  CutSpecDto, Lang, MultiSplitResponseDto, SmallPatchPolicy, SplitRequestDto, ViewportTool,
} from '../lib/types';
import { COPY, formatNumber } from '../lib/i18n';
import { seamName, seamPart, splitCopy, splitNumber } from '../lib/splitCopy';
import { cutMode } from '../lib/splitSession';
import { changeKnot } from '../lib/studioGeometry';
import { SOLIDCRAFT_SHORTCUTS } from '../lib/shortcuts';
import { SegmentedControl, ToggleSwitch } from '../components/StudioPrimitives';
import { IconButton, Millimeters, Visibility } from './splitControls';
import { PlaneEditor } from './splitPlane';
import { SplitReview } from './splitReview';
import './splitInspector.css';

export interface SplitTabProps {
  params: SplitRequestDto;
  cuts: CutSpecDto[];
  selectedCutId: number | null;
  tool: ViewportTool;
  modelBounds: { min: [number, number, number]; max: [number, number, number] };
  canUndo: boolean;
  result: MultiSplitResponseDto | null;
  splitting: boolean;
  colorCount?: number;
  smallPatchPolicy: SmallPatchPolicy;
  onChangeSmallPatchPolicy: (p: SmallPatchPolicy) => void;
  onSplitByColor: () => void;
  lang: Lang;
  onUpdateParams: (patch: Partial<SplitRequestDto>) => void;
  onSetTool: (t: ViewportTool) => void;
  onAddPlane: () => void;
  onUndo: () => void;
  onClearCuts: () => void;
  onAutoSuggest: (surface: boolean) => void;
  onSelectCut: (id: number) => void;
  onUpdateCut: (id: number, patch: Partial<CutSpecDto>) => void;
  onRemoveCut: (id: number) => void;
  onRunMultiSplit: (isolateCutId?: number) => void;
  exportSmooth: boolean;
  onChangeExportSmooth: (v: boolean) => void;
  onExport3mf: () => void;
  onOpenSolidcraft: () => void;
  canRedo: boolean;
  onRedo: () => void;
  focusTransformSeq?: number;
  showSplit: boolean;
  onToggleSplitView: (v: boolean) => void;
  hiddenCutIds: number[];
  onToggleCutVisibility: (id: number) => void;
  selectedPointIndex: number | null;
  onSelectPoint: (i: number | null) => void;
  onMovePoint: (deltaMm: number) => void;
  initialStroke?: CutSpecDto['stroke'];
  pointDragMm?: number | null;
  isolatedPart: number | null;
  onIsolatePart: (id: number | null) => void;
  hiddenPartIds: number[];
  onTogglePartVisibility: (id: number) => void;
  selectedPartId: number | null;
  onSelectPart: (id: number | null) => void;
  onFocusJoint: (partIndex: number) => void;
  showJoints: boolean;
  onShowJoints: (v: boolean) => void;
  explodeMm: number;
  onExplodeChange: (mm: number) => void;
  canExport: boolean;
  onCollapse: () => void;
  draftActive: boolean;
  onShowAll: () => void;
  resultIsSurface: boolean;
}

export function SplitTab(p: SplitTabProps) {
  const t = splitCopy(p.lang);
  const review = p.showSplit && p.result;
  return <div className="split-inspector" lang={p.lang}>
    <header>
      <h2>{review ? t.preview : t.title}</h2>
      <IconButton label={t.collapse} onClick={p.onCollapse}><PanelRightClose /></IconButton>
    </header>
    {review ? <SplitReview {...p} result={review} /> : <SplitEditor {...p} />}
  </div>;
}

function SplitEditor(p: SplitTabProps) {
  const { cuts, lang, params, tool, onUpdateCut, onUpdateParams } = p;
  const t = splitCopy(lang);
  const { split: s, solidcraft: sc, cutLabel } = COPY[lang];
  const selected = cuts.find(c => c.id === p.selectedCutId);
  const enabled = cuts.filter(c => c.enabled).length;
  const mode = cutMode(cuts);
  const blocked = p.splitting || p.draftActive || mode === 'mixed' || mode === 'empty';
  const surface = selected?.stroke_kind === 'seam';
  const busy = p.splitting || p.draftActive;
  const multicolor = (p.colorCount ?? 0) >= 2;

  return <>
    <div className="si-scroll">
      <section>
        <div className="si-actions">
          <button className="si-button" disabled={busy} onClick={() => p.onAutoSuggest(true)}><Sparkles />{t.suggest}</button>
          <button className="si-button" disabled={busy} aria-pressed={tool === 'seam'} onClick={() => p.onSetTool(tool === 'seam' ? 'orbit' : 'seam')}><PenTool />{t.draw}</button>
        </div>
        {tool === 'seam' ? <p>{t.drawing}</p> : !cuts.length && <p>{t.empty}</p>}
        {cuts.length > 0 && <>
          <div className="si-line si-count">
            {t.count(cuts.length, cuts.every(c => c.stroke_kind === 'seam'))}
            <div>
              {p.hiddenCutIds.length > 0 && <IconButton label={t.showAll} onClick={p.onShowAll}><Eye /></IconButton>}
              <IconButton label={s.clear} onClick={p.onClearCuts} disabled={busy}><Trash2 /></IconButton>
            </div>
          </div>
          <div className="si-list">
            {cuts.map(c => {
              const seam = c.stroke_kind === 'seam';
              const label = (seam ? seamName(c.label, lang) : c.label) || `${cutLabel.zone} #${c.id}`;
              const detail = seam ? seamPart(c.label, lang) || `#${c.id}` : c.stroke_kind === 'patch' ? sc.surfacePatch : c.stroke_kind === 'ring' ? sc.ring : c.closed_contour ? s.contour : c.radius_mm != null ? `R ${formatNumber(c.radius_mm, 0)} mm` : s.full;
              return <div key={c.id} className="si-row" data-active={c.id === p.selectedCutId}>
                <button className="si-item" aria-pressed={c.id === p.selectedCutId} onClick={() => p.onSelectCut(c.id)}>
                  {seam ? <Spline /> : <Scan />}<span>{label}</span><small>{c.enabled ? detail : t.off}</small>
                </button>
                <Visibility lang={lang} name={label} hidden={p.hiddenCutIds.includes(c.id)} toggle={() => p.onToggleCutVisibility(c.id)} />
              </div>;
            })}
          </div>
        </>}
      </section>
      {selected && <section className="si-selection">
        <div className="si-line">
          <label><input type="checkbox" checked={selected.enabled} onChange={e => onUpdateCut(selected.id, { enabled: e.target.checked })} />{t.include}</label>
          <IconButton label={`${s.remove} ${surface ? seamName(selected.label, lang) : selected.label}`} onClick={() => p.onRemoveCut(selected.id)}><Trash2 /></IconButton>
        </div>
        {surface ? <SeamEditor {...p} cut={selected} blocked={blocked} /> : <PlaneEditor {...p} selected={selected} />}
      </section>}
      <section>
        <h3>{t.joint}</h3>
        {selected && <label className="si-line">{t.style}
          <select value={selected.joint} onChange={e => onUpdateCut(selected.id, { joint: e.target.value as CutSpecDto['joint'] })}>
            <option value="keyed">{s.keyed}</option>
            <option value="tapered">{s.tapered}</option>
            {!surface && <option value="dovetail">{s.dovetail}</option>}
          </select>
        </label>}
        <Millimeters label={t.radial} lang={lang} value={params.radial_clear} min={0.1} max={0.45} onChange={radial_clear => onUpdateParams({ radial_clear })} />
        <Millimeters label={t.axial} lang={lang} value={params.axial_clear} min={0.1} max={0.5} onChange={axial_clear => onUpdateParams({ axial_clear })} />
        {enabled > 1 && <p>{t.shared}</p>}
        <ToggleSwitch checked={params.arrange_plate} onChange={arrange_plate => onUpdateParams({ arrange_plate })} label={mode === 'surface' ? t.arrange : s.arrangeParts} />
      </section>
      {multicolor && <section>
        <button className="si-button" disabled={busy} onClick={p.onSplitByColor}><Palette />{s.splitByColor} ({p.colorCount})</button>
        <label className="si-line">{s.smallPatchPolicy}
          <select value={p.smallPatchPolicy} onChange={e => p.onChangeSmallPatchPolicy(e.target.value as SmallPatchPolicy)}>
            <option value="separate_unjointed">{s.separateUnjointed}</option>
            <option value="merge_adjacent">{s.mergeAdjacent}</option>
          </select>
        </label>
      </section>}
      <details>
        <summary>{t.legacy}<ChevronDown /></summary>
        <div className="si-actions">
          <button className="si-button" disabled={busy} onClick={() => p.onAutoSuggest(false)}>{t.planar}</button>
          <button className="si-button" disabled={busy} onClick={p.onAddPlane}><Plus />{s.addPlane}</button>
        </div>
        <SegmentedControl value={tool} onChange={p.onSetTool} options={[
          { value: 'orbit', label: s.toolOrbit }, { value: 'pick', label: s.toolPick }, { value: 'brush', label: s.toolBrush },
        ]} />
      </details>
      <details>
        <summary>{sc.shortcutsCard}<ChevronDown /></summary>
        {SOLIDCRAFT_SHORTCUTS.map(key => <div key={key.id} className="si-line"><small>{lang === 'vi' ? key.labelVi : key.labelEn}</small><kbd>{key.keys}</kbd></div>)}
      </details>
    </div>
    <footer>
      {mode === 'mixed' && <p role="alert">{t.mixed}</p>}
      <button className="si-button si-primary" disabled={blocked} onClick={() => p.onRunMultiSplit()}>
        {p.splitting ? s.splitting : mode === 'surface' ? t.previewN(enabled + 1) : mode === 'legacy' ? s.runSplitN(enabled) : t.preview}<ArrowRight />
      </button>
    </footer>
  </>;
}

function SeamEditor(p: SplitTabProps & {cut: CutSpecDto; blocked: boolean}) {
  const { cut, lang, selectedPointIndex: i, onSelectPoint } = p;
  const t = splitCopy(lang);
  const knots = cut.stroke ?? [];
  const active = i !== null && !!knots[i];
  const part = seamPart(cut.label, lang);
  const initial = p.initialStroke;
  const changed = initial && (initial.length !== knots.length || initial.some((k, j) => k.some((v, axis) => v !== knots[j][axis])));
  const reset = () => {
    if (!initial?.length) return;
    // Recompute the centroid from the original ordered loop, even after insertions or removals.
    const patch = changeKnot(initial, 0, initial[0]);
    if (!patch) return;
    p.onUpdateCut(cut.id, { ...patch, stroke_normals: undefined });
    onSelectPoint(null);
  };
  const remove = () => {
    if (!active) return;
    const patch = changeKnot(knots, i, null);
    if (!patch) return;
    p.onUpdateCut(cut.id, { ...patch, stroke_normals: cut.stroke_normals?.filter((_, j) => j !== i) });
    onSelectPoint(null);
  };
  return <>
    <div className="si-line">
      <h3>{seamName(cut.label, lang)}</h3>
      <div>
        <select aria-label={t.point} value={active ? i : ''} onChange={e => onSelectPoint(e.target.value === '' ? null : Number(e.target.value))}>
          <option value="">{t.point}</option>
          {knots.map((_, j) => <option key={j} value={j}>{t.point} {j + 1} / {knots.length}</option>)}
        </select>
        <IconButton label={t.removePoint} onClick={remove} disabled={!active || knots.length <= 4}><Trash2 /></IconButton>
        {initial && <IconButton label={t.reset} onClick={reset} disabled={!changed}><RotateCcw /></IconButton>}
      </div>
    </div>
    {p.pointDragMm != null ? <div className="si-line">
      {t.movePoint}<output className="si-mm">{p.pointDragMm > 0 ? '+' : ''}{splitNumber(p.pointDragMm, lang)} mm</output>
    </div> : active && !p.hiddenCutIds.includes(cut.id) && cut.enabled && !p.draftActive ? <div title={t.moveHint}>
      <Millimeters key={`${cut.id}-${i}`} label={t.movePoint} lang={lang} value={0} min={-5} max={5} displacement onChange={p.onMovePoint} />
    </div> : <p>{t.pointHint}</p>}
    <button className="si-button" disabled={p.blocked || !cut.enabled} onClick={() => p.onRunMultiSplit(cut.id)}>
      <Focus />{part ? `${t.isolate} ${lang === 'vi' ? part.toLowerCase() : part}` : t.isolateCut}
    </button>
  </>;
}
