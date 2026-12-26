import { useState, type ComponentProps } from 'react';
import { ArrowRight, Eye, EyeOff } from 'lucide-react';
import { splitCopy, splitNumber } from '../lib/splitCopy';
import type { Lang } from '../lib/types';

export function IconButton({ label, ...button }: ComponentProps<'button'> & { label: string }) {
  return <button type="button" className="si-icon" aria-label={label} title={label} {...button} />;
}

export function Visibility({ lang, name, hidden, toggle }: {
  lang: Lang; name: string; hidden: boolean; toggle: () => void;
}) {
  const t = splitCopy(lang);
  return <IconButton label={`${hidden ? t.show : t.hide} ${name}`} onClick={toggle}>
    {hidden ? <EyeOff /> : <Eye />}
  </IconButton>;
}

// Keep partial decimals local. Displacements require explicit submission so clicking another
// point can never accidentally move it. Clearances also commit on blur.
export function Millimeters({ lang, label, value, min, max, onChange, displacement = false }: {
  lang: Lang; label: string; value: number; min: number; max: number;
  onChange: (value: number) => void; displacement?: boolean;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const raw = draft ?? splitNumber(value, lang);
  const num = Number(raw.trim().replace(',', '.'));
  const valid = /^[+-]?(?:\d+(?:[.,]\d{0,2})?|[.,]\d{1,2})$/.test(raw.trim()) && num >= min && num <= max;
  const commit = () => {
    if (valid && num !== value) onChange(num);
    setDraft(null);
  };
  const hint = `${splitNumber(min, lang)} – ${splitNumber(max, lang)} mm`;
  return <div className="si-field">
    <label>
      {label}
      <span className="si-mm" title={hint}>
        <input inputMode="decimal" value={raw} aria-invalid={!valid} onFocus={e => e.target.select()}
          onChange={e => setDraft(e.target.value)} onBlur={displacement ? undefined : commit}
          onKeyDown={e => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'Escape') setDraft(null);
            if (e.key === 'Enter') { e.preventDefault(); commit(); }
          }} />
        mm
      </span>
    </label>
    {displacement && <IconButton label={label} onClick={commit} disabled={!valid || num === 0}><ArrowRight /></IconButton>}
    {!valid && <small role="alert">{hint}</small>}
  </div>;
}
