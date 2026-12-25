# Invora Print Studio

[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11-0EA5E9?style=flat-square&logo=windows)](https://github.com/devbaoo/invora-print-studio)
[![Built with Rust](https://img.shields.io/badge/Rust-2021%20Edition-F97316?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Creality Print 7.3](https://img.shields.io/badge/Creality%20Print-7.3%20Schema-10B981?style=flat-square)](https://www.creality.com/)
[![License: MIT](https://img.shields.io/badge/License-MIT-A78BFA?style=flat-square)](LICENSE)

Native Windows desktop app and headless CLI (Rust + `egui`, binary `invora-studio`) for the **Creality SPARKX i7** (`0.4 mm` nozzle, 260 × 260 × 255 mm). It analyzes `.3mf` models, generates schema-validated **Creality Print 7.3** Process + Easy-Peel Filament presets, splits oversized models into two printable halves with an interlocking joint, and estimates cost in VND.

> **Tiếng Việt:** Ứng dụng Windows native: kéo & thả `.3mf` để phân tích hình học, sinh preset Creality Print 7.3, chia model thành hai nửa có khớp ghép, và tính chi phí (VND).

> Formerly *SPARKX i7 Preset Drop*. Rename: `sparkx-preset-drop` -> `invora-print-studio` (binary `invora-studio.exe`). Screenshots below are from 0.3.0 Invora Print Studio.

| Studio Workspace | Welcome Screen |
| :---: | :---: |
| ![Workspace](docs/screenshots/ui-workspace.png) | ![Welcome](docs/screenshots/ui-welcome.png) |
| **Split + 3D Preview** | **Cost** |
| ![Split](docs/screenshots/ui-split.png) | ![Cost](docs/screenshots/ui-cost.png) |
| **Preset** | **Install** |
| ![Preset](docs/screenshots/ui-preset.png) | ![Install](docs/screenshots/ui-install.png) |
| **Narrow (&lt; 1100 px, bottom drawer)** | |
| ![Narrow](docs/screenshots/ui-narrow.png) | |

All 7 screenshots are in `docs/screenshots/`: `ui-welcome`, `ui-workspace`, `ui-preset`, `ui-split`, `ui-cost`, `ui-install`, `ui-narrow`.

## Features (R1–R5)

- **R1 – Preset engine**: 3MF analysis (8 archetypes), height-adaptive tree supports, tall-bedslinger anti-snap throttling, underside-HD overhang tuning, safe ironing/scarf gates, CFS multi-color policy. Rules: [docs/PRESET_RULES.md](docs/PRESET_RULES.md).
- **R2 – Split & joints**: exact plane split with manifold caps, `TaperedPeg` / `KeyedPeg` / `Dovetail` joints, measured verification report, plate arrangement, 3D preview (explode, wireframe, joint markers). See [docs/SPLITTING.md](docs/SPLITTING.md).
- **R3 – Cost**: filament catalog (VND/kg), EVN 5-tier electricity, real slice via Orca/Bambu/Prusa CLI when found, learned calibration. See [docs/SLICER_COST.md](docs/SLICER_COST.md).
- **R2 – SolidCraft hand-off**: export split parts as `.3mf`, reveal in Explorer, open SolidCraft. See [docs/SOLIDCRAFT.md](docs/SOLIDCRAFT.md).
- **R4 – UI**: VI/EN tabbed UI. See [docs/UI_AUDIT_RUBRIC.md](docs/UI_AUDIT_RUBRIC.md).
- **R5 – Workflow**: `/opus` architecture sign-off -> `/sonnet` + `/ponytail` small-task execution via `claude-auto-switcher` -> Gate 1 and Gate 2 verification ([docs/PLAN.md](docs/PLAN.md)).
- **Validation & install**: every preset is checked against the embedded Creality Print 7.3 schema; one-click install of `.json` + `.info` into `%APPDATA%\Creality\Creality Print\`. Restart Creality Print afterwards.

Docs index: [PLAN](docs/PLAN.md) · [AUDIT](docs/AUDIT_REPORT.md) · [SOURCES](docs/RESEARCH_SOURCES.md) · [CHANGELOG](CHANGELOG.md).

## GUI

Run `invora-studio.exe` (or drop a `.3mf` on it). Drop a file anywhere in the window, then use the tabs: Analyze, Preset, Split, Cost, Install.

## CLI reference

```powershell
# Analyze a model (geometry report)
invora-studio.exe analyze model.3mf --json

# Preset generation (headless); `preset <file>` is the same as `--cli <file>`
invora-studio.exe preset model.3mf --material petg-cf --lh 0.20
invora-studio.exe --cli model.3mf --material ender-pla --lh 0.12 --export-next --json
invora-studio.exe --cli model.3mf --material pla --install --install-filament --overwrite

# Validate an existing Process preset
invora-studio.exe --validate "My Preset.json" --json

# Split into two halves (model.3mf|stl|obj)
invora-studio.exe split model.3mf --mode z --z 60 --joint dovetail --out model_split.3mf

# Cost breakdown (filament + EVN electricity)
invora-studio.exe cost model.3mf --material pla-plus --batch 2 --tariff tier3 --vat 8 --json
```

| Command / flag | Description |
| :--- | :--- |
| `analyze <file.3mf> [--json]` | Geometry/archetype report only |
| `preset <file.3mf> [options]` | Alias of `--cli`: analyze + generate preset |
| `--cli <file.3mf>` | Analyze + generate preset |
| `--material <mat>` | `ender-pla` (default), `pla`, `pla-plus`, `hyper-pla`, `pla-matte`, `pla-silk`, `petg`, `petg-silk`, `petg-matte`, `petg-cf`, `abs`, `asa`, `tpu` |
| `--lh <mm>` | `auto` (default), `0.08`, `0.12`, `0.16`, `0.20`, `0.24`, `0.28` |
| `--archetype`, `--orientation`, `--support`, `--interface`, `--interface-slot`, `--light-colors`, `--name` | Overrides; see `--help` |
| `--batch <N>`, `--price-per-kg <VND>` | Cost inputs |
| `--install`, `--install-filament`, `--export-next`, `--out`, `--overwrite`, `--json` | Output control |
| `--validate <preset.json>` | Schema + print-safety check |
| `split <file> [--mode auto\|z] [--z <mm>] [--joint tapered\|keyed\|dovetail] [--clearance <mm>] [--arrange-plate \| --keep-assembled] [--out] [--json]` | Split; `--z` is measured from the model bottom; default out `<stem>_split.3mf` |
| `cost <file.3mf> [--material] [--lh] [--batch] [--price-per-kg] [--watts] [--tariff tier1..tier5\|commercial\|custom] [--rate <VND/kWh>] [--vat <pct>] [--slicer <path>] [--json]` | Defaults: 150 W, tier3, 8% VAT; `--rate` implies custom tariff |
| `-h`, `-V` | Help, version |

## Build & test

Requires stable Rust on Windows.

```powershell
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release     # target\release\invora-studio.exe
```

Environment: `INVORA_SLICER` (slicer exe), `INVORA_SOLIDCRAFT` (SolidCraft exe). Stores: `%APPDATA%\Invora\prices.json`, `calibration.json`.

## License

[MIT](LICENSE) © 2026 `devbaoo`.
