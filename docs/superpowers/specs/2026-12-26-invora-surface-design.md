# Invora Print Studio — editable seams and reassembly

**Approved direction, 2026-12-26.** This is a design and acceptance contract, not a list of passed tests. The approved neck-base mockup shows the intended part boundaries; the delivered review must additionally show the actual peg and matching socket. [Implementation plan](../plans/2026-12-26-invora-surface-plan.md)

## Outcome and scope

A print operator can load the original figure, adjust a suggested seam on the surface, inspect both sides and export six parts that can be joined back in the original pose. No source file is overwritten. A watertight part with the wrong anatomy is a failure.

- Windows desktop, local 3MF processing, VI/EN. Keep Analyze, Preset, Split, Cost and Install and the existing plane, brush/patch and color workflows.
- Surface mode: one connected source solid, seam-only operations, 4–128 ordered world-mm knots per closed loop. No implicit plane, shallow patch or unjointed fallback.
- Defaults: keyed D-peg, 0.20 mm radial clearance per side, 0.25 mm axial clearance, 0.60 mm chamfer, 1.60 mm minimum socket wall. SPARKX i7 envelope: 260 × 260 × 255 mm.
- Keep the original mesh and pose for editing. Preview assembled coordinates; plate arrangement is an explicit export option. No post-smoothing of seam output.

## Approaches

1. **Reject an infinite or radius-limited plane as the anatomical tool.** The old head captured shoulder and chest inside the *same* section as the neck. Restricting other sections cannot remove them. Choosing the roomiest limb cross-section rewards cuts near cuffs and boots.
2. **Use automatic branch roots plus editable surface loops.** Track branches to where they join the torso. Protect torso landmarks, prefer smooth concavities or clothing edges near each root, and seed each complete limb. Let the operator draw or correct uncertain loops manually. A manual-only approach would require tracing five loops every time.
3. **Limit the first cutter to a single-valued transition in a local insertion frame.** Vary the cut height through knots rather than fitting their positions to a plane. Reject an ambiguous projection or an obstructed pull direction and suggest editing the path/axis. This is deliberately narrower than arbitrary interlocking freeform shells.

| Surface seam | Detached piece | Must stay with the torso |
|---|---|---|
| Gốc cổ | Head, throat and nape down to the base of the neck, **not** just above the chin | Trapezius, shoulder tops adjoining the neck, chest |
| Vai phải / Vai trái | Each deltoid around the front and rear armpit folds through biceps, elbow and hand | Pectoral and back surfaces between the arm roots |
| Hông phải / Hông trái | Each full thigh through knee and boot; follow the corresponding trouser fold | Pelvis, waistband and a bridge between the two inner thigh rims |

Do not mirror asymmetric poses blindly. A glove, hair spike, hem or strap must not redirect a root search to a distant crease. Automatic suggestions target upright figures. Weak confidence means request manual guidance, not an invented result.

## Desktop flow

1. **Edit.** Open a local model in the app or launch Invora with a valid 3MF, OBJ or STL file as its first argument. Keep the large canvas, compact left tool strip, top navigation, undo/redo, view selector, axes/Home, zoom controls and contextual right inspector. Light uses cream with orange accents; dark uses deep near-black with legible surfaces. Persist selection under `invora_theme`. Text, focus and shape supplement color for active, hidden, unverified and blocked states.
2. **Suggest or draw.** Show five named paths for the sample. Click to add surface points; click the first to close. Right-click opens view actions, never silently closing a gap. Drag one point on the same patch; show displacement in mm next to it and in the inspector. Support insert, erase, numeric adjustment, reset, undo and redo. Losing capture or Esc cancels the current gesture. Preserve the draft on validation failure. Distinguish a moving guide from the computed surface boundary.
3. **Inspect ownership.** Show estimated skin coverage while editing, a reverse/nape view, isolate and hide without disabling cuts. Before export, show the actual computed parts in assembled and adjustable exploded views. Focus a joint to see its protruding peg, receiving hole and axis together. Report type, dimensions, per-side and axial gaps, minimum wall and any failed check. Keep an edit path back. Never label a marker, cached preview or requested clearance as a verified fit.
4. **Navigate consistently.** SolidCraft 0.51.2 Fusion defaults are the reference, not a claim about personal settings: left select/drag, right drag orbit about view center, middle drag pan, Shift+middle orbit, wheel zoom around cursor, middle double-click Home. Right drag never opens a menu. Fit selection or visible exploded bounds with End/F6. Keep Ctrl+1…7 views, Ctrl+8 normal, S search, V visibility, Esc cancel then deselect. Respect focused inputs, IME and lists. CAD front is −Y; allow setting front for other models.

## Geometry and reliability

- Solve on full source geometry. Split crossed triangles once at the accepted closed curve and separate by seeded connectivity. Require one simple separating rim per joint. Reject extra loops, crossings, missing sides, self-intersections, foldovers, thin slivers and non-manifold results. Independent rims must not share the crotch vertex.
- Generate one shared transition from the outer rim to a hidden flat annular seat. Reverse its winding for the mate. Use one frame: outward normal points torso → detached part, socket in torso, peg toward torso. The D-flat prevents rotation; an explicit tapered alternative does not. Dovetail is not a seam joint. Do not enlarge or move the exterior seam just to fit a key.
- Validate all five pairs together. Keep all sockets on the final torso, disjoint and thick enough after later cuts. Reject nested cuts that would move a socket into a different parent. Verify a collision-free order of axial insertion against the torso and already seated parts and show the numbered part names in that order. If no order works, block rather than claiming fit. Changes to geometry, enabled cuts, model, tolerances or arrangement invalidate preview/export immediately; stale jobs and outstanding save dialogs cannot resurrect results. Camera, isolation, explode and theme are display-only.

## Acceptance on the real figure

Use local `INVORA_VEGETA_3MF` (962,120 triangles; 481,060 source vertices). No upload or redistribution. These are **fixture-only** tests in the original transformed world frame, before bed placement, front +X. Match original skin within 0.001 mm, exclude newly generated seats/keys, require each witness set nonempty. Ranges below are open intervals in mm.

| Witness | Required owner |
|---|---|
| Throat: X 131–134, Y 122–133, Z 183–185 (291); nape: X < 116, Y 123–132, Z 190–193 (204) | All on head/neck |
| Shoulder: Z 172–180, Y < 100; chest: Z 172–177, Y 110–117, X > 140 | Zero on head; old result leaked 802 and 744 respectively |
| Deltoid Z 161–170 and biceps Z 145–156; test Y < 91 and Y > 165 separately | Same-side hand and arm, not torso |
| Thigh Z 85–95; test Y 99–115 and 141–157 separately | Same-side knee and boot, not torso |

Check the neck rim departs from its best-fit plane beyond numerical noise and follows an edited knot; tilt alone does not count. Compare front, back, isolated neck, both hips and exploded joints in the actual app, not a cube or the mockup.

Reload the exported 3MF. Require six positive-volume connected solids, five distinct paired joints, two opposing incident faces per edge, no degenerates or overlaps, volume error including clearance void ≤ 0.5%, and maximum paired cap gap outside connectors < 0.001 mm. Measure full-depth wall, D-flat orientation, opening, engagement and radial/axial clearance on the geometry, including after edits. Empty samples, threshold-filtered maxima and configuration echoes are not measurements. For arranged output also check bed contact, bounds and non-overlap. Missing model, untested sweep or unavailable desktop evidence must be reported as such. Geometric checks are not a physical test print.

## Evidence behind the choices

[i-MAKER's neck construction](https://i-maker.jp/blog/3dprinter-figure-data-zbrush-neck-14634.html) treats collar, neck and shoulder as distinct surfaces. Its [arm joint](https://i-maker.jp/blog/3dprinter-figure-data-zbrush-arms-14095.html) uses a positive arm key and larger receiving cut. [A seated figure build](https://emotionaldesign.jp/service/note/n104calnear.html) shows why insertion can be blocked by nearby clothing. These are precedents, not a six-part template or calibration data. [Cross-boundary brushes](https://doi.org/10.1111/j.1467-8659.2009.01622.x) and [Easy Mesh Cutting](https://doi.org/10.1111/j.1467-8659.2006.00947.x) motivate guided segmentation; they do not establish printability.
