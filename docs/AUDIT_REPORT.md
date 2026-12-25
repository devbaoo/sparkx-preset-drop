# Audit report: v0.2.0 → v0.3.0

Scope: process/filament preset generation for Creality SPARKX i7 (Creality Print 7.3). Regression coverage: `tests/preset_golden.rs`, fixtures in `tests/fixtures/`. Source keys: see [RESEARCH_SOURCES.md](RESEARCH_SOURCES.md) (§1 Creality, §2 Orca/Bambu, §3 Prusa/Ellis).

## Per-parameter audit

| # | Parameter | Old v0.2.0 behavior | Audit finding / defect | Updated v0.3.0 | Cited source | Golden check |
| :-: | :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `resolution` | Never emitted | Very dense meshes never simplified | `0.012` when `mesh_bloat` (≥500k tris) | Creality 7.3 presets (§1) | `figurine_hair_golden`, `no_resolution_without_mesh_bloat` |
| 2 | `enable_support` | Duplicate override block fought the analyzer | Two sources of truth | Analyzer decision only | Orca/Bambu (§2) | `comb_thin_golden` (`0`), `figurine_hair_golden` (`1`) |
| 3 | Layer height | `0.16` on tall intricate figurines | Under-resolves fine features | Snap to `0.12` | Creality `0.12mm Fine` (§1) | `figurine_hair_golden` |
| 4 | `scarf_joint_speed` | `80%` | Too fast for a ramped seam | `50%` | Orca/Bambu scarf (§2) | `figurine_hair_golden` |
| 5 | `seam_slope_inner_walls` | `0` | Inner-wall seams left visible | `1` | Orca/Bambu scarf (§2) | `figurine_hair_golden` |
| 6 | Filament cooling keys | Missing; no filament validator | Cooling inherited blindly | Cooling keys emitted; `validate_filament_preset` checks array wrapper and key allowlist | Ellis / Prusa cooling (§3) | `run()` helper, `validate_filament_negatives` |
| 7 | Price per kg | Hardcoded `350k` VND | Wrong for every material | `Material::default_price_per_kg_vnd`; override via `PresetRequest.price_per_kg_vnd` | User market data (§4) | not covered by golden tests |
| 8 | `bridge_flow` / `thick_bridges` | Unset | Sagging bridges on fine models | `0.95` / `0` on figurine and fine archetypes | Ellis flow (§3) | locked in golden |
| 9 | Support Z gap, interface | Fixed values | Not tied to layer height | `support_top_z_distance` = 1.25–1.5 × LH, 2–3 interface layers, spacing `0.22–0.36`, `z_overrides_xy`, `tree_support_adaptive_layer_height=0` | Orca/Bambu (§2) | support golden asserts |
| 10 | Overhang | Basic slowdown | Curl on thin overhangs | `slowdown_for_curled_perimeters=1`, `overhang_reverse=1` | Orca/Bambu (§2) | preset goldens |

Items 9 and 10 are listed from the v0.3.0 emitted values in `src/preset.rs`; their old v0.2.0 values are described qualitatively because the v0.2.0 baseline is only recorded in git history (`e7008ce`), not re-diffed here.

## Fixtures

Synthetic, under 2 KB each: `figurine_hair.3mf` (150 mm tower, shelf, upper spikes), `comb_thin.3mf` (spine and 16 teeth of 1.6 × 26 mm), `bracket_flat.3mf` (L-bracket, run with a `StructuralBracket` hint).

## Limits

- `mesh_bloat` needs ≥500k triangles, which cannot fit a tiny fixture. The test sets `report.mesh_bloat = true` by hand and checks only the preset side.
- The bracket fixture is classified through the archetype hint, not by geometry alone.
- Negative `validate_preset` tests assert `valid == false` only, not which error fired.
