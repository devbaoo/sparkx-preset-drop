# SolidCraft hand-off (R2)

Code: `src/solidcraft.rs`.

## Scope

SolidCraft's own CLI only opens `design.sc` or `part.step`. It cannot take a `.3mf` argument, so Invora does not pass one.

## Workflow

1. Invora writes the split parts to a `.3mf` (`write_3mf`).
2. With launch enabled, it reveals the file in Explorer and starts SolidCraft (no file argument).
3. In SolidCraft: drag the `.3mf` in, or **File > Import**.

SolidCraft is located via `INVORA_SOLIDCRAFT`, then `C:\Program Files\SolidCraft\solidcraft.exe`, then `PATH`. If missing, the export still succeeds and the message says to set `INVORA_SOLIDCRAFT`.

## Desktop navigation and surface seams

The reference is SolidCraft **0.51.2**, with its [Fusion mouse preset](https://github.com/tangency-labs/solidcraft/blob/v0.51.2/crates/ui-egui/src/prefs.rs#L269-L283), [view-centre pivot](https://github.com/tangency-labs/solidcraft/blob/v0.51.2/crates/ui-egui/src/navigation.rs#L1797-L1803) and [default keys](https://github.com/tangency-labs/solidcraft/blob/v0.51.2/docs/book/src/guide/shortcuts.md#L33-L105). Invora does not read private settings or emulate every SolidCraft command.

| Gesture | Invora action |
| --- | --- |
| Left click / drag | Select a guide, anchor or part; drag an anchor on the visible surface. Selection is single-item. |
| Right drag / Shift + middle drag | Orbit. The visible model centre stays still; when out of view, use the camera target. Shift + right drag snaps on release. |
| Middle drag / wheel | Pan / zoom at the cursor. A middle double-click goes Home. |
| Right click | Open view actions, including Set front view. It never commits a seam. |
| Home / End or F6 | Return to the home direction / frame the selected guide or part, otherwise all visible geometry, including exploded offsets. |
| Ctrl + 1 … 7 | Front, back, left, right, top, bottom, isometric. For a suggested figure, front is inferred from its shoulders unless set manually. |
| Ctrl + 8 / arrows / Shift + arrows / Ctrl + arrows | With canvas focus: face selected cut / turn 15° / turn 90° / pan. Page Up/Down and +/− zoom. |
| S / V | Search the shortcuts / show or hide the selected guide or part without changing cut settings. |
| Ctrl + Z / Ctrl + Y or Ctrl + Shift + Z | Undo / redo; draft history includes closure. A completed point drag is one edit. |
| Esc | Cancel a drag, clear a draft, leave a tool or deselect according to context. |

### Editing a surface loop

1. On Split, use automatic surface guides or draw **4–128** ordered points directly on the mesh. Orbit between clicks. Click the first point to close deliberately, then Enter or **Add cut**. A failed submission keeps the draft.
2. Select a guide. Drag a point, Shift + click the guide to insert, or select a point and use the inspector for an axial adjustment. With canvas focus Delete removes the selected anchor, down to four. Review its opposite side in the lower-left inset. Release once to commit; lost capture cancels the change.
3. The guide curve and skin colours are estimates. The authoritative geometry comes from the computed split, not from the viewport flood or the display spline. Inspect the assembled and exploded preview and isolate parts to check the full neck, shoulder and hip boundaries.
4. With joints visible, choose a detached part. Two insets render the **actual socket and peg** from their respective meshes, using the paired report's centre and axis. Click either to isolate and frame that mating face. The dashed line is the separation direction, not evidence of fit. A geometric check is not a physical test print.

Invora-specific shortcuts: Ctrl + O opens; Ctrl + S exports the current split (not SolidCraft Save); 1–5 switch tabs. F is a Fit alias, W wireframe, P plate, M place cut, G numeric transform, O select, B legacy brush, E erase, X clear brush. Delete/Backspace removes a selected cut only in edit mode. Keyboard dispatch leaves text, numeric fields, selects and IME composition alone.

Tests: `node --test ui/tests/shortcuts.test.ts ui/tests/studioCamera.test.ts ui/tests/studioGeometry.test.ts`. These check dispatch, math and editing primitives, not native pointer delivery or rendering.

## Verifying with the MCP `open` tool

With the SolidCraft MCP server connected: call `open` on the exported file, then `inspect_design` / `measure` to compare bounding box and volume against the `SplitReport`. If the server is not connected, this step is not available; the unit test `export_roundtrip_without_launch` covers only the export/reload round-trip.

## Verified MCP test (open + measure)

`Goku+bust.3mf` split with `--mode z --z 80 --joint keyed`, exported then loaded with the SolidCraft MCP `open` and `measure` tools: 3 closed watertight bodies, 0 errors.

| Body | Volume (mm³) | Faces |
| :--- | ---: | ---: |
| `single_color (4).stl_A` | 168,624.20 | 890,950 |
| `single_color (4).stl_B` | 104,749.93 | 571,390 |
| `logo_0` | 163.23 | 6,744 |
| **Total** | **273,537.36** | |
