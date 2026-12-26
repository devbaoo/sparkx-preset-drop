import { ArrowLeft, Box, ChevronDown, Download, ExternalLink, Eye, Focus, Scan } from 'lucide-react';
import { COPY } from '../lib/i18n';
import { partName, splitCopy, splitNumber } from '../lib/splitCopy';
import type { Lang, MultiSplitResponseDto, SplitReportDto } from '../lib/types';
import { ToggleSwitch } from '../components/StudioPrimitives';
import type { SplitTabProps } from './SplitTab';
import { IconButton, Visibility } from './splitControls';

export function SplitReview(p: SplitTabProps & { result: MultiSplitResponseDto }) {
  const { result, lang, explodeMm, resultIsSurface: surface, selectedPartId, isolatedPart } = p;
  const { preview_parts: parts, reports } = result;
  const t = splitCopy(lang);
  const s = COPY[lang].split;
  const names = new Map(parts.map(({part_index: id, name}) => [id, surface ? partName(name, lang) : name]));
  // Part zero carries every socket. Keep a peg selectable when the torso itself is picked.
  const peg = selectedPartId && selectedPartId > 0 ? selectedPartId : 1;
  const report = surface && names.has(0) && names.has(peg) ? reports[peg - 1] : null;
  const pair = !!report && report.joints.length > 0;
  const joints = reports.reduce((n, r) => n + r.joints.length, 0);
  const warnings = [...new Set([...result.warnings, ...reports.flatMap(r => r.warnings)])];
  const blocked = p.splitting || !p.canExport;
  return <>
    <div className="si-scroll">
      <section>
        <div className="si-segments">
          <button aria-pressed={explodeMm === 0} onClick={() => p.onExplodeChange(0)}>{t.assembled}</button>
          <button aria-pressed={explodeMm > 0} onClick={() => p.onExplodeChange(explodeMm || 18)}>{t.apart}</button>
        </div>
        <label className="si-range">
          <span className="si-line">{t.distance}<strong>{explodeMm} mm</strong></span>
          <input type="range" min={0} max={100} step={1} value={explodeMm} aria-valuetext={`${explodeMm} mm`}
            onChange={e => p.onExplodeChange(e.target.valueAsNumber)} />
        </label>
      </section>
      <section>
        <div className="si-line">
          <h3>{t.parts(result.part_count)}</h3>
          <IconButton label={t.showAll} onClick={p.onShowAll} disabled={!p.hiddenPartIds.length && isolatedPart === null}><Eye /></IconButton>
        </div>
        <div className="si-list">
          {parts.map(({ part_index: id, color_hex }) => {
            const name = names.get(id)!;
            const solo = isolatedPart === id;
            const hidden = p.hiddenPartIds.includes(id) || (isolatedPart !== null && !solo);
            return <div key={id} className="si-row" data-active={id === selectedPartId}>
              <button className="si-item" aria-pressed={id === selectedPartId} onClick={() => p.onSelectPart(id)}>
                <Box style={{ color: color_hex ?? undefined }} /><span>{name}</span>
              </button>
              <IconButton label={solo ? t.exitSolo : `${t.isolate} ${name}`} aria-pressed={solo} onClick={() => p.onIsolatePart(solo ? null : id)}><Focus /></IconButton>
              <Visibility lang={lang} name={name} hidden={hidden} toggle={() => p.onTogglePartVisibility(id)} />
            </div>;
          })}
        </div>
      </section>
      <section>
        <div className="si-line"><h3>{t.joint}</h3><small>{joints} {s.jointsPlaced}</small></div>
        {pair && <>
          <div className="si-line">
            <strong>{t.peg}: {names.get(peg)}</strong><span>{t.socket}: {names.get(0)}</span>
          </div>
          {report.joints.map(j => <p key={j.id}>
            {j.kind === 'KeyedPeg' || j.kind === 'keyed' ? s.keyed : j.kind === 'TaperedPeg' || j.kind === 'tapered' ? s.tapered : j.kind}
            {` · R ${splitNumber(j.radius_mm, lang)} mm · ${t.depth} ${splitNumber(j.depth_mm, lang)} mm`}
          </p>)}
          <button className="si-button" onClick={() => p.onFocusJoint(peg)}><Scan />{t.pair}</button>
          <p>{t.fitNote}</p>
        </>}
        {surface && p.canExport && !!result.assembly_order?.length && <div>
          <strong>{t.order}</strong>
          <p>{result.assembly_order.map((id, i) => `${i + 1}. ${names.get(id)}`).join(' · ')}</p>
        </div>}
        {joints > 0 && <ToggleSwitch label={t.markers} checked={p.showJoints} onChange={p.onShowJoints} />}
        {reports.length > 0 && <details>
          <summary>{pair ? t.measured : s.verifyTitle}<ChevronDown /></summary>
          <Measurements reports={pair ? [report] : reports} lang={lang} />
        </details>}
        <p className={result.all_watertight ? '' : 'si-warning'}>{result.all_watertight ? s.allWatertight : t.openMesh}</p>
        {warnings.map(w => <p key={w} className="si-warning">{w}</p>)}
        {!surface && <ToggleSwitch label={s.exportSmooth} checked={p.exportSmooth} onChange={p.onChangeExportSmooth} />}
      </section>
    </div>
    <footer>
      {!p.canExport && <p role="alert">{t.blocked}</p>}
      <button className="si-button" onClick={() => p.onToggleSplitView(false)}><ArrowLeft />{t.back}</button>
      <div className="si-actions">
        <button className="si-button" disabled={blocked} onClick={p.onOpenSolidcraft}><ExternalLink />{s.openSolidcraft}</button>
        <button className="si-button si-primary" disabled={blocked} onClick={p.onExport3mf}><Download />{s.export3mf}</button>
      </div>
    </footer>
  </>;
}

function Measurements({ reports, lang }: { reports: SplitReportDto[]; lang: Lang }) {
  const s = COPY[lang].split;
  const joined = reports.filter(r => r.joints.length);
  const metrics = [
    [s.mVolErr, Math.max(...reports.map(r => Math.abs(r.volume_error_pct))), 2, '%'],
    [s.mMinWall, Math.min(...joined.map(r => r.min_measured_wall_mm)), 2, 'mm'],
    [s.mCapGap, Math.max(...reports.map(r => r.cap_gap_mm)), 3, 'mm'],
    [s.mInterlock, Math.min(...joined.map(r => r.interlock_depth_mm)), 2, 'mm'],
    [s.mRadial, Math.min(...joined.map(r => r.measured_radial_clear_mm)), 2, 'mm'],
    [s.mAxial, Math.min(...joined.map(r => r.measured_axial_clear_mm)), 2, 'mm'],
  ] as const;
  return <dl>
    {metrics.map(([label, n, digits, unit]) => <div className="si-line" key={label}>
      <dt>{label}</dt><dd>{Number.isFinite(n) ? `${splitNumber(n, lang, digits)} ${unit}` : '—'}</dd>
    </div>)}
  </dl>;
}
