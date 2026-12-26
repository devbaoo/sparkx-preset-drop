# Invora Surface Studio Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the figure's misplaced cuts with editable neck-base, shoulder and hip seams and five inspectable, printable peg/socket pairs.

**Architecture:** Rust owns the resolved boundaries, matched seats, connected solids and arrangement. Tauri binds computed geometry to a model/edit revision; React and Three.js show an editable guide, then the corresponding real assembled or exploded result.

**Tech Stack:** Rust 2021, glam, earcutr, Tauri 2, React 19, TypeScript, Three.js, Node 24 built-in tests, Vite.

**Spec:** [Approved design and acceptance contract](../specs/2026-12-26-invora-surface-design.md)

## Global Constraints

- Windows desktop, local 3MF processing, VI/EN. Keep Analyze, Preset, Split, Cost and Install and the existing plane, brush/patch and color workflows.
- Surface mode: one connected source solid, seam-only operations, 4–128 ordered world-mm knots per closed loop. No implicit plane, shallow patch or unjointed fallback.
- Defaults: keyed D-peg, 0.20 mm radial clearance per side, 0.25 mm axial clearance, 0.60 mm chamfer, 1.60 mm minimum socket wall. SPARKX i7 envelope: 260 × 260 × 255 mm.
- Keep the original mesh and pose for editing. Preview assembled coordinates; plate arrangement is an explicit export option. No post-smoothing of seam output.

## Review Focus

- A nearby glove or hair crease must not steal a root or let the neck absorb chest skin (1).
- A valid local socket can intersect another socket or block the next part's insertion (2, 6).
- An older split can resolve after a new model loads, or while its save dialog is open (3, 5).
- Pointer-up before the next animation frame must commit the final point exactly once (4).
- A displayed or hidden part is not a disabled seam; exploded view must not alter export (4, 5).

---

## Preflight and ownership ledger

Checks below record the named owners' reports through integration and desktop review. Unchecked items are separate acceptance steps, not implied by a successful unit test. No physical fit is asserted.

- [x] **references** verified `main` at `d162de2036088fcb74eb2f5ff8ffeb506397c7a0`, backed up the twelve modified and four untracked files outside the repository, and confirmed identical hashes and Git status after `git switch -c feature/invora-surface-studio`. No staging or commits. Check `git branch --show-current` and `git status --short -uall` before edits. Compare pre-existing paths with the saved working files, not only HEAD. During implementation, keep the shared working tree intact. The subsequently approved v0.6.0 release is a separate handoff to **bridge**.
- [x] **verifier** established the old six-shell result fails ownership (802 shoulder and 744 chest vertices on head; deltoids, biceps and thighs on torso). This is a red baseline, not acceptance of the new geometry.
- [x] Owners below run their targeted red/green checks and hand off changed paths, commands and unresolved cases. Coordinate builds: **seams** owns root targeted Cargo runs, **bridge** Tauri, **studio-demo** UI build, **verifier** final suites, **fit-review** sweep implementation and supplemental probes; **references** reviews sweep; **verifier** owns independent approval. Use review checkpoints instead of commits on this shared dirty baseline.

### Task 1 — resolve a surface loop (seams)

**Files:** `src/lib.rs`, `src/splitter.rs`, `src/surface.rs`, `tests/surface_seams.rs`; preserve `src/contour_cut.rs` plane/patch behavior. **Interface:** `SurfaceSeam { spec: CutSpec, points: Vec<Vec3> }`; `suggest_surface_seams(parts: &[PartMesh]) -> Vec<SurfaceSeam>`; `surface_seam_from_points(parts: &[PartMesh], points: &[Vec3]) -> Result<SurfaceSeam, String>`.

- [x] Red baseline for `full_limbs_neck_root_and_five_sockets`: old plane path failed “shoulder skin attached to head”. New tests require `assert_eq!(seams.len(), 5)` and `full_resolution_cut_tracks_a_moved_handle_and_refuses_crossings` checks a moved prism knot within 0.02 mm. The independent task 6 test covers **all** source witnesses, not just representative hits.
- [x] Exercise the real figure, rotated manual prism, skipped arc and multiple-body rejection. Owner reported 5/5, including the real 3MF. Set `INVORA_VEGETA_3MF` (task 6) and `INVORA_SURFACE_OUT` to a fresh scratch output. Targeted run: `cargo test --locked --offline --config 'profile.test.package.invora-print-studio.opt-level=2' --test surface_seams -- --include-ignored --nocapture`. Require fixture execution, not an ignored test.
- [x] Find root neighborhoods, generate editable ordered knots and solve their variable-height rim in the local insertion frame. Use `MultiCutItem::Seam(SurfaceSeam)` rather than the legacy ring classifier. Reject unclear ownership or a bad projection. Clip once and pass the shared oriented rim to task 2.
- [x] Wire `split_multi_ex(parts: &[PartMesh], items: &[MultiCutItem], arrange_plate: bool, build_volume_mm: [f32; 3]) -> Result<MultiSplitResult, String>` and `arrange_surface_parts(result: &mut MultiSplitResult, build_volume_mm: [f32; 3]) -> Result<(), String>`. Re-run targeted tests after task 2; require a nonplanar neck, visible response to the edit and no missing joints. Reject nested manual loops that detach a previous socket from part 0 (two parallel loops above the center, higher first).

### Task 2 — provide the matching surfaces (seat; builds via seams)

**File and tests:** `src/seam_seat.rs`. **Interface:** `close_seam(original: &Mesh, a: Mesh, b: Mesh, rim: &[u32], spec: &CutSpec) -> Result<SplitResult, String>`; A = socket, B = peg. Shared vertex indices, rim CCW looking from +normal.

- [x] Red `cargo test --lib seam_seat`: owner reported all three failing as expected (`saddle_mates_with_real_socket_and_peg`, `thin_socket_floor_is_rejected`, `crossed_projection_and_negative_clearance_are_rejected`).
- [x] Build one reversed transition, hidden seat and keyed or tapered profile with actual offset socket. Compact both meshes, check manifold edges, full-depth wall and fit. Return measured `SplitReport` data. Assert `report.cap_gap_mm < 0.001` on the valid pair only; a missing or filtered sample must fail.
- [x] Repeat `cargo test --lib seam_seat`; require valid construction and explicit failures for unsafe fixtures. Hand the unarranged six-part 3MF and axes to task 6. The final torso rechecks all stored socket faces and wall distances with `SocketGuard::recheck` before the sweep.

#### Assembly sweep (fit-review; builds via seams)

**File and tests:** `src/seam_sweep.rs`. **Interface:** `check_assembly(torso: &Mesh, limbs: &[(&Mesh, Vec3)]) -> Result<Vec<usize>, String>`; outward axes, zero-based limb insertion order.

- [x] Run `cargo test --lib seam_sweep` first against blocked torso, two limbs requiring an order, a cycle and an exactly touching valid seat. Require `is_err()` for obstructions, a valid permutation otherwise.
- [x] Cull disjoint projections, test the remaining triangle pairs for collision over the full axial sweep using separating axes, derive precedence constraints and reject cycles. Re-run the same tests. Have **references** review the module and **verifier** independently check blocked controls and successful ordering; the author's separate C++ probe is supplemental.

### Task 3 — make preview and export agree (bridge)

**Files and tests:** `src-tauri/src/lib.rs`, `src-tauri/src/geometry.rs`, `src-tauri/src/surface_tests.rs`, `ui/src/lib/types.ts`, `ui/src/lib/api.ts`. **Interface:** `suggestCuts(true): Promise<CutSpecDto[]>`, `strokeToCut(points, normals, viewDir, true, true): Promise<CutSpecDto>`, `splitMulti(cuts, arrangePlate): Promise<MultiSplitResponseDto>`, `invalidateSplit(): Promise<void>`, `exportSplit(outPath, launchSolidcraft, smooth, resultId): Promise<ActionOutcomeDto>`.

- [x] Add seam conversion and generation tests. Assert `stroke_kind === 'seam'`, ordered `stroke`, `closed_contour === true`, `allow_unjointed === false`. Reject mixed, malformed or unsupported cuts. Reproduce an older result completing after reload. Run `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib`; require an initial failure.
- [x] Pass full source geometry to the cutter and full-resolution single-shell and assembled seam previews via binary IPC. Keep assembled previews with torso index 0; `reports[i].joints` pairs socket 0 with peg `i+1` in enabled order. Convert each zero-based sweep entry once to the one-based detached part index, expose `assembly_order` and show the numbered labels in review. Return `result_id: number`; reject outdated model/edit/result IDs in backend and UI. Arrange only a copy for requested output, never a smoothed seam or a mock success.
- [x] Repeat the Tauri tests and require both stale export rejection and a successful current result. Verify the same guards for legacy export callers and reject paths that overwrite the source. With `INVORA_BRIDGE_OUT` set to an existing scratch directory and task 6's fixture set, run `cargo test --locked --manifest-path src-tauri/Cargo.toml --lib surface_desktop_roundtrip -- --ignored --nocapture`. Require both 3MFs and an unarranged preview. Owner reported 11/11 native tests; both exported archives contain six objects, six build items and 978,282 triangles. SHA-256 prefixes: assembled `cf91e7ec498b2c34`, arranged `96cff8b8d4602e51`. Full native packet: 70,441,278 bytes.

### Task 4 — navigate, draw and inspect (solidcraft)

**Files:** `ui/src/components/Viewport3D.tsx`, `ui/src/lib/shortcuts.ts`, `ui/src/lib/studioCamera.ts`, `ui/src/lib/studioGeometry.ts`, `docs/SOLIDCRAFT.md`; tests `ui/tests/shortcuts.test.ts`, `ui/tests/studioCamera.test.ts`, `ui/tests/studioGeometry.test.ts`. **Interface:** `matchShortcut(ev: ShortcutEvent, ctx: ShortcutContext): ShortcutIntent | null`, `onUpdateCut(id: number, patch: Partial<CutSpecDto>): void`, `onBrushStroke(points, normals, viewDir, true, 'seam'): Promise<boolean>`.

- [x] Red: owner reported six shortcut failures and two missing helper modules. Target `node --test ui/tests/shortcuts.test.ts ui/tests/studioCamera.test.ts ui/tests/studioGeometry.test.ts` for Fusion mappings, IME, cursor zoom, center orbit, gesture ownership, knot centroid, exploded pair offsets, selection fit and immediate pointer-up.
- [x] Implement stable controls in every mode. Keep the draft on `false`; cancel on capture loss. A drag updates the guide and numeric delta, then issues one final stroke patch, including the last pending move. Support reverse view, visible/isolated bounds and `jointFocusReq: { partIndex: number; seq: number } | null` for the two real mating faces.
- [x] Repeat targeted tests. Viewport owner reported 28/28 after shrinking inactive knots at whole-model scale while retaining the 11 px picking radius. Draft branch shading is an estimate, not the verification mesh.
- [ ] In desktop manually orbit mid-draft, close via first point, drag with an 800 ms pause, undo once and check the prior loop. Confirm V does not toggle `enabled`.

### Task 5 — integrate the approved workspace (studio-demo and inspector)

**studio-demo:** `ui/src/App.tsx`, `ui/src/index.css`, `ui/src/components/StudioPrimitives.tsx`, `ui/src/components/StudioChrome.tsx`, `ui/src/lib/i18n.ts`, `ui/src/lib/splitSession.ts`, `ui/tests/{splitSession,studioShell}.test.ts`. **inspector:** `ui/src/tabs/SplitTab.tsx`, `ui/src/tabs/split*.{tsx,css}`, `ui/src/lib/splitCopy.ts`, `ui/tests/splitInspector.test.ts`. **Interface:** tasks 3–4, `ThemeMode = 'light' | 'dark'`, `selectedPartId`, `isolatedPart`, `hiddenPartIds`, `hiddenCutIds`, `selectedPointIndex`, `reports` and `showJoints`.

- [x] Run `node --test ui/tests/splitSession.test.ts ui/tests/studioShell.test.ts ui/tests/splitInspector.test.ts` red then green. Check `assert.equal(canExport(result, 2), false)` for one pair, late preview and Save As, disabled vs mixed cuts and visibility-only changes. Inspector owner reported initial red on localization and export guards.
- [x] Inspector: `onAutoSuggest(surface: boolean)`, `onRunMultiSplit(isolateCutId?: number)`, `onFocusJoint(partIndex: number)` and `onMovePoint(deltaMm: number)` return void. Send `pointMoveReq: {seq: number; deltaMm: number}` to the viewport for on-surface projection. Disable preview for drafts/mixed cuts; map Neck → Gốc cổ and Head → Đầu và cổ; unknown labels survive.
- [x] Implement cream/orange light and deep-black dark, persistent theme, VI/EN tools, seam inspector and review. Invalidate on geometry edits including undo/redo. Keep preview, fit status and export distinct. Focus the selected pair, showing actual key type, dimensions and warnings; no green verdict from parameter values.
- [x] Run `npm --prefix ui run build` (TypeScript and Vite exit 0). Initial integrated UI suite: 42/42 before the Open With extension.
- [x] **studio-demo**: consume `getInitialFile(): Promise<string | null>` once on mount in `App.tsx` via `splitSession.ts`. The duplicate/stale startup regression in `splitSession.test.ts` went red → green; owner reported 16/16 targeted checks and rebuilt the UI.
- [x] **bridge**: confirm `initial_file_requires_a_supported_existing_model_path` for a valid local 3MF/STL/OBJ argument and missing/unsupported paths. Rebuild the debug desktop executable with embedded UI and adjacent `WebView2Loader.dll`.
- [x] **studio-demo** verified app-only desktop launch, both themes and persistence, five guided seams, reverse view, six-part preview and changing radial clearance `0.20 → 0.30` after preview. Rear-facing camera still labels the reverse inset “Sau gáy” even when it shows the front.
- [ ] Directly verify Ctrl+S after that edit and a delayed Save As cannot export stale geometry. The guard is unit-tested, not confirmed via native keyboard or dialog.

### Task 6 — independent release checks (verifier)

**Inputs:** `tests/vegeta_joint_split_e2e.rs` for legacy coverage, new seam tests and actual exports. `write_3mf(path: &Path, parts: &[(&str, &Mesh)]) -> Result<(), String>` → `load_parts(path: &Path) -> Result<Vec<PartMesh>, String>`.

- [x] Set `INVORA_VEGETA_3MF` to the authorized local model. In PowerShell require `if (!(Test-Path -LiteralPath $env:INVORA_VEGETA_3MF -PathType Leaf)) { throw 'Real fixture unavailable' }`. A missing or skipped input never counts as a pass. Confirm negative controls: archived wrong ownership, shifted cap and blocked socket.
- [x] Run `cargo test` and `node --test ui/tests/*.test.ts` once after integration. UI 44/44 including startup and whole-model knot sizing. Both ignored real surface tests ran separately and passed. Historical default Rust baseline before correcting the Goku assertion: 132 passed, 4 ignored, 1 failure in `probe_gate2_goku_3part_emblem_alignment_and_smooth_surface`.
- [x] Run the failing legacy probe in isolation and against the saved baseline. Verifier reproduced the identical `tests/challenger_probes.rs:1006` torso height discrepancy (64.483444 vs 58.60903 mm, 720,080 faces) on an independently compiled pre-change copy. The old assertion compared total height, including three robe folds above the neck, with the distance between cut planes.
- [x] **v0.6.0 test correction:** measure both oppositely facing torso caps at the expected separation within 0.001 mm, require one connected torso, and retain all three original fold tips within 0.01 mm. No production geometry change. Owner reported `cargo test --test challenger_probes`: 15 passed including Goku, 0 failed, 2 ignored diagnostics. This targeted rerun does not replace the full pre-push gates.
- [x] Initial assembled 3MF (SHA-256 prefix `cf91e7ec498b2c34`): verifier reported six closed bodies, all skin witnesses, nonplanar rims (RMS 0.49–0.93 mm), 25 sampled directed checks at 0.05 mm grid spacing, order `[1, 2, 3, 4, 5]` feasible. Negative controls detected all five overlong pegs (+0.40 mm) and displaced caps (+0.10 mm). The engine reported minimum wall 4.275 mm and maximum mating gap 0.0000118 mm on this fixture only. Supplemental C++ clipping confirmed 25/25 directed checks, matching reversed transition triangles, minimum wall 4.275024 mm including adjacent sockets and seat residual ≤0.000015 mm.
- [x] Reload final bridge outputs independently. Verifier reported all 978,282 preview triangles match assembled export within 0.000008 mm. Five sampled key profiles: radial 0.19998–0.20001 mm, axial 0.249998–0.250002 mm, 180° reversal blocked by ≥1.31 mm each. Arranged: six welded single closed solids at Z0, no XY overlap, bounds 219.13 × 136.36 × 116.25 mm; rigid alignment residual ≤0.000047 mm. This is a layout for slicing, not a print-ready plate: each part rests on only one or two vertices within 0.001 mm of Z0; none has a flat contact triangle. Recheck orientation, supports and brim in the slicer, particularly the inverted head resting on hair tips.
- [x] Native Windows desktop, 1380 × 860: Open With → Cắt khớp → Gợi ý tự động → Xem trước 6 phần → Xem chốt và lỗ → Hiện tất cả → Chỉ xem Đầu và cổ → Sửa đường cắt. Reviewed actual dark exploded, neck pair and isolated head captures. The neck value “sâu 4,54 mm” denotes socket depth, not the 4.29 mm peg length.
- [ ] Check manual edit → undo → review → desktop export → reopen and stale Ctrl+S rejection in the desktop itself. Engine round-trip, UI tests and native preview inspection are distinct evidence; none establishes physical fit.
