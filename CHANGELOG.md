# Changelog

## 0.3.0

Rebrand to **Invora Print Studio** (crate `invora-print-studio`, binary `invora-studio`).

### R1 – Presets
- Golden-fixture tests (`tests/preset_golden.rs`, `tests/fixtures/*.3mf`).
- Tall-bedslinger anti-snap (>=120 / >=160 mm), underside-HD overhangs, safe ironing and scarf gates. See `docs/PRESET_RULES.md`.
- Materials extended to 13 (PLA+, Hyper PLA, PETG variants, PETG-CF, ABS, ASA).

### R2 – Split
- `split` command and Split tab: `TaperedPeg`, `KeyedPeg`, `Dovetail` joints; 0.20 mm radial / 0.25 mm axial clearance, 1.60 mm min wall.
- Verification report: watertight A/B, volume error, min wall, cap gap, interlock, measured clearances.
- 3D preview: explode, wireframe, joint markers, build-plate grid.
- Split tab: verification pills now wrap inside the left column instead of clipping.
- SolidCraft export + Explorer reveal; verified with MCP `open` + `measure` on a `Goku+bust.3mf` split (3 watertight bodies, 0 errors). See `docs/SOLIDCRAFT.md`.

### R3 – Cost
- `cost` command and Cost tab: VND filament catalog, EVN 5-tier tariff (Decision 2892/QD-BCT, effective 2026-11-01), VAT, printer watts.
- Orca/Bambu/Prusa CLI slicing when installed; 3MF slice metadata fallback; EMA-calibrated estimate otherwise.

### R4 – UI
- VI/EN i18n, theme, animation and widget modules.

### R5 – Workflow & quality gate
- `/opus` architecture sign-off, `/sonnet` + `/ponytail` small-task execution via `claude-auto-switcher`, Gate 1 and Gate 2 verification.
- Docs polish: deep source links, UI audit verdicts for all 7 screenshots.

## 0.2.0
- Tall bedslinger anti-snap supports and Underside-HD overhangs.

## 0.1.0
- Initial release: 3MF analyzer and Creality Print 7.3 preset generator.
