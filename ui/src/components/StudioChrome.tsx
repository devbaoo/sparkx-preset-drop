import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Box, ChevronDown, Crosshair, MousePointer2, PenTool, Plus, Redo2, Search, Spline, Undo2, X } from 'lucide-react';
import type { CameraPreset, Lang, ViewportTool } from '../lib/types';
import { COPY } from '../lib/i18n';
import { SOLIDCRAFT_SHORTCUTS } from '../lib/shortcuts';

interface ToolsProps {
  lang: Lang;
  tool: ViewportTool;
  editing: boolean;
  busy: boolean;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onSetTool: (tool: ViewportTool) => void;
  onCamera: (view: CameraPreset) => void;
  onAddPlane: () => void;
}

export function CanvasTools({lang, tool, editing, busy, canUndo, canRedo, onUndo, onRedo, onSetTool, onCamera, onAddPlane}: ToolsProps) {
  const t = COPY[lang];
  const actions: [ViewportTool, string, ReactNode][] = [
    ['orbit', t.workspace.select, <MousePointer2 />],
    ['seam', t.workspace.seam, <Spline />],
    ['brush', t.split.toolBrush, <PenTool />],
    ['pick', t.split.toolPick, <Crosshair />],
  ];
  return <>
    <div className="canvas-commands">
      {editing && <div className="canvas-palette">
        <button type="button" disabled={!canUndo} title={t.split.undo + ' (Ctrl+Z)'} aria-label={t.split.undo} onClick={onUndo}><Undo2 /></button>
        <button type="button" disabled={!canRedo} title={t.solidcraft.redo} aria-label={t.solidcraft.redo} onClick={onRedo}><Redo2 /></button>
      </div>}
      <label className="canvas-palette camera-select">
        <Box />{t.workspace.views}<ChevronDown />
        <select value="" aria-label={t.workspace.views} onChange={e => onCamera(e.target.value as CameraPreset)}>
          <option value="" disabled>{t.workspace.views}</option>
          {Object.entries(t.workspace.camera).map(([id,label]) => <option key={id} value={id}>{label}</option>)}
        </select>
      </label>
    </div>
    {editing && <div role="group" aria-label={t.workspace.tools} className="canvas-palette cut-tools">
      {actions.map(([id,label,icon]) => <button type="button" key={id} aria-label={label} aria-pressed={tool === id}
        disabled={busy && tool !== id} onClick={() => onSetTool(id)}>{icon}<span>{label}</span></button>)}
      <button type="button" aria-label={t.split.addPlane} disabled={busy} onClick={onAddPlane}><Plus/><span>{t.split.addPlane}</span></button>
    </div>}
  </>;
}

/** Native dialog keeps keyboard focus off the workspace and returns it on close. */
export function ShortcutSearch({lang, onClose}: {lang: Lang; onClose: () => void}) {
  const t = COPY[lang];
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState('');
  useEffect(() => { dialog.current?.showModal(); }, []);
  const normalize = (s: string) => s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, '').replace(/đ/g, 'd');
  const needle = normalize(query.trim());
  const matches = SOLIDCRAFT_SHORTCUTS.filter(s => normalize(`${s.labelVi} ${s.labelEn} ${s.keys}`).includes(needle));
  return <dialog ref={dialog} className="studio-search" aria-labelledby="shortcut-title" onClose={onClose}>
    <div className="flex items-center justify-between">
      <h2 id="shortcut-title" className="text-lg font-semibold">{t.solidcraft.shortcutsCard}</h2>
      <button type="button" className="studio-btn p-2" aria-label={t.workspace.close} onClick={() => dialog.current?.close()}><X size={18}/></button>
    </div>
    <label className="search-field"><Search size={17}/><input autoFocus type="search" aria-label={t.workspace.command}
      placeholder={t.workspace.command} value={query} onChange={e => setQuery(e.target.value)}/></label>
    <div className="studio-scroll" tabIndex={0} role="region" aria-label={t.solidcraft.shortcutsCard}>
      {!matches.length && <p>{t.workspace.noMatch}</p>}
      {matches.map(s => <div key={s.id} className="shortcut-line"><span>{lang === 'vi' ? s.labelVi : s.labelEn}</span><kbd>{s.keys}</kbd></div>)}
    </div>
  </dialog>;
}
