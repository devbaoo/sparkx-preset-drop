# Splitting (R2)

`split` cuts a mesh on a plane (auto, or `--mode z --z <mm>` from the model bottom), caps both halves with manifold caps, adds an interlocking joint, and optionally lays both parts on the plate (`--arrange-plate`, default; `--keep-assembled` to skip). Code: `src/splitter.rs`, `src/mesh.rs`.

## Joints

| Joint | CLI | Behavior |
| :--- | :--- | :--- |
| `TaperedPeg` (default) | `tapered` | Self-centering conical peg + socket |
| `KeyedPeg` | `keyed` | Peg with a D-flat key; fixes rotation |
| `Dovetail` | `dovetail` | Z-undercut **drop-and-slide**: see below |

### Dovetail (drop and slide)

- Part A has the **pocket**: an 8-point outline made of an open **entry bay** (full width, `x ∈ [-L, 0]`) plus a **lock channel** (`x ∈ [0, L]`) whose neck widens with depth, i.e. an undercut.
- Part B has the **rail**: a 4-point rectangle that flares from `0.55 r` to `1.05 r` over the joint height.
- Assembly: drop the rail straight down into the entry bay, then slide it along X into the undercut lock. The undercut stops the parts separating in Z.
- The pocket wall is the rail wall offset by the radial clearance and extended to the pocket floor, so clearance never drops below `rc`.
- Needs more room than a peg: reach is bounded by `DOVE_K = 2.4` × (`r + rc`) (`dove_reach` gives the exact value), so the cap must be larger; otherwise the split fails with "No room for joint".

## Joint-splitting workflow (anatomical)

- **Neck into torso:** angled necks are detected and the cut follows the neck axis; a shoulder-clip check verifies the cut plane does not slice into the shoulders.
- **Multi-joint proposal:** arms and legs are proposed together. A joint is only accepted when `r_max >= r_eq + wall`, so the peg/socket always keeps its wall.
- **Pre-cut gizmo:** the cut plane can be placed and rotated directly in 3D before cutting. The gizmo is synchronized with numeric controls: `mm` (height from the model bottom) and angles (tilt / azimuth). Editing either updates the other.
- **Brush classification:** a stroke is classified as a **ring** (closed loop around the part, defines a cut) or a **surface patch** (region paint, e.g. multicolor). Strokes with `> 150` points are decimated to `1.0 mm` spacing before use (shorter strokes keep `0.1 mm` spacing).
- All geometric invariants below still apply to every resulting cut: `is_watertight`, `min_wall`, `cap_gap < 1e-4 mm` (flat/synthetic) / `< 1e-3 mm` (oblique high-poly), `volume_error <= 0.5%`.

## Plate arrangement (`arrange_for_plate`)

- Part A stays upright (not rotated, only translated to `z_min = 0`) with its socket opening **up**.
- Part B is rotated `180°` (cut normal `n → -n`) so it rests on its body and its peg/rail points **up**: nothing balances on the peg tip, the peg touches no bed, and it needs no support.
- B is placed `12 mm` to A's +X and centered in Y, also at `z_min = 0`.

## Defaults (`SplitParams`)

| Parameter | Value |
| :--- | :--- |
| Radial clearance | `0.20 mm` (`--clearance`) |
| Axial clearance | `0.25 mm` |
| Chamfer | `0.60 mm` |
| Min wall around socket | `1.60 mm` (split errors rather than violate it) |
| Build volume | 260 × 260 × 255 mm |

## Calibration test

Clearances are printer-dependent. Split a small test model (e.g. a 30 mm cube) with each joint, print at your usual layer height, and check that parts seat by hand without tools and without wobble. Too tight: raise `--clearance` by 0.05 mm; too loose: lower it. Axial clearance has no CLI flag yet.

## Verification guarantees (`SplitReport`, Split tab pills, `--json`)

- `watertight_a` / `watertight_b`: `Mesh::is_watertight()` per part.
- `volume_error_pct`: `|(vol_A + vol_B + clearance_void) − original| / original`; tests assert `<= 0.5%`.
- `min_measured_wall_mm` vs `min_wall`.
- `cap_gap_mm`: mating cap distance from the plane; tests assert `< 1e-4` for flat/synthetic cuts and `< 1e-3` for oblique high-poly cuts.
- `interlock_depth_mm`, `measured_radial_clear_mm`, `measured_axial_clear_mm`.

These are geometric mesh checks, not a substitute for a test print.
