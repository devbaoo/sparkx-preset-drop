# UI/UX audit rubric

Used on the running app screenshots. Three lenses; each item is pass/fail with a screenshot reference.

## Taste Skill (design-taste-frontend)
- Clear hierarchy: one primary action per tab; secondary text uses `TEXT_SECONDARY`.
- Consistent spacing tokens (`S8`, `S12`) and cards via `panel_card`; no generic default-looking widgets.
- Plain-language labels; VI/EN both complete.

## Emil Kowalski (design engineering)
- Hover/press states on every clickable; transitions short and purposeful (`ui/anim.rs`).
- No layout shift on state change; animations never block input.

## Impeccable, Operate mode
- No clipped or overflowing text at the minimum window width and at the 340 px Split left column.
- Responsive: layout switches at 1100 px (`src/ui/mod.rs`): side-by-side at `>= 1100 px`, bottom drawer below.
- Empty, error and loading states exist; status is not colour-only.
- Keyboard reachable controls; sufficient contrast.

## Verified checks

| Check | Result |
| :--- | :--- |
| Split 3D Preview column (explode, wireframe, shaded parts, joint dots, plate grid, hint) | Reference: `docs/screenshots/ui-split.png` (0.3.0) |
| Split Verification pills at `left_w = 340` | Failed before: `Volume err` clipped. Fix: `ui.set_max_width(ui.available_width())` before `horizontal_wrapped` in `verification()`. Verified in `ui-split.png`. |
| `docs/screenshots/ui-*.png` inventory (0.3.0 Invora Print Studio) | All 7 present: `ui-welcome`, `ui-workspace`, `ui-preset`, `ui-split`, `ui-cost`, `ui-install`, `ui-narrow` (< 1100 px responsive bottom drawer) |

## Per-screenshot verdicts (0.3.0)

| Screenshot | Verdict | Notes |
| :--- | :---: | :--- |
| `ui-welcome.png` | PASS | Single primary drop action, VI/EN labels, no clipping |
| `ui-workspace.png` | PASS | Tabs and cards aligned, clear hierarchy |
| `ui-preset.png` | PASS | Options readable, status not colour-only |
| `ui-split.png` | PASS | 3D preview column and wrapped verification pills, no clipped `Volume err` |
| `ui-cost.png` | PASS | Filament/power/total breakdown legible |
| `ui-install.png` | PASS | Install target and restart notice visible |
| `ui-narrow.png` | PASS | `< 1100 px` bottom drawer, no overflow |
