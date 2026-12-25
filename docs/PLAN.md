# Plan summary

Architecture: a library (`src/lib.rs`) holds all logic; `src/main.rs` routes CLI and launches the `egui` GUI (`src/ui/`). Modules: `analyzer` (3MF), `preset` + `validator` (R1), `mesh` + `splitter` + `preview3d` (R2), `slicer` + `costing` (R3), `solidcraft` (R2), `installer`.

Small tasks, grouped by roadmap item (R5 = quality gate):

| Group | Tasks | Roadmap | Scope | Status |
| :--- | :--- | :--- | :--- | :---: |
| A | A1 | all | Audit existing code → `docs/AUDIT_REPORT.md` | Done |
| R1 | R1-1..R1-7 | R1 | Preset rule fixes, golden fixtures/tests, sources (`docs/RESEARCH_SOURCES.md`) | Done |
| M | M1..M2 | R2 | `Mesh` core (load/write 3MF/STL/OBJ, watertight check), part model | Done |
| S | S1..S5 | R2 | Plane split + caps, joints, clearances, verification, plate arrange | Done |
| P | P1..P2 | R2 | 3D preview viewport, explode/wireframe/joint selection | Done |
| SC | SC1 | R2 | SolidCraft export + launch | Done |
| C | C1..C4 | R3 | Slicer discovery/CLI, catalog + EVN tariff, calibration, `cost` command | Done |
| U | U1..U5 | R4 | Tabbed UI, i18n VI/EN, theme, widgets, animation | Done |
| D | D1 | R1–R4 | This documentation set | Done |
| Q | Q1..Q2 | R5 | `cargo test`, `cargo clippy -D warnings`, release build | Done |

## R5 workflow

1. `/opus`: architecture and alignment sign-off.
2. `/sonnet` + `/ponytail`: small-task execution, switched via `claude-auto-switcher`.
3. Gate 1 and Gate 2 verification (`cargo test`, `cargo clippy --all-targets -- -D warnings`, release build, screenshot audit).

All tasks above are complete. Task IDs are taken from the project brief.
