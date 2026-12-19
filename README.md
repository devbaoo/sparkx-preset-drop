# SPARKX i7 Preset Drop

[![Platform: Windows](https://img.shields.io/badge/Platform-Windows%2010%2F11-0EA5E9?style=flat-square&logo=windows)](https://github.com/devbaoo/sparkx-preset-drop)
[![Built with Rust](https://img.shields.io/badge/Rust-2021%20Edition-F97316?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Creality Print 7.3](https://img.shields.io/badge/Creality%20Print-7.3%20Schema-10B981?style=flat-square)](https://www.creality.com/)
[![License: MIT](https://img.shields.io/badge/License-MIT-A78BFA?style=flat-square)](LICENSE)

A native Windows desktop utility and headless CLI (Rust + `egui`) that analyzes any `.3mf` 3D model in milliseconds and generates **strictly schema-validated Creality Print 7.3 Process & Easy-Peel Filament presets** tailored for the **Creality SPARKX i7** (`0.4 mm` nozzle, Textured PEI plate, CFS Lite).

> **Tiếng Việt:** Ứng dụng Windows native giúp **kéo & thả bất kỳ file `.3mf` nào** để tự động phân tích hình học 3D và sinh **Process Preset + Filament Easy-Peel chuẩn Creality Print 7.3** cho máy in **Creality SPARKX i7**.

---

## Screenshots

| Studio Workspace (Live 3MF Analysis & Preset Engine) | Drag-and-Drop Welcome Screen |
| :---: | :---: |
| ![SPARKX i7 Preset Drop Studio Workspace](docs/screenshots/ui-workspace.png) | ![SPARKX i7 Preset Drop Welcome Screen](docs/screenshots/ui-welcome.png) |

---

## Features

- **Instant Native `.3mf` Geometry Analyzer**:
  - Parses both standard 3MF and **3MF Production Extension** (`<components>` + 3×4 affine transforms) directly from ZIP/XML with zero external runtime dependencies.
  - Filters multi-body mating faces so stacked multicolor text/badges never trigger false supports.
  - Measures bounding box (`260 × 260 × 255 mm` build-plate headroom), volume, bed contact ratio, overhang distribution (`45–55°`, `55–65°`, `≥65°`), floating overhangs over model, thin teeth/fins, and CFS color swap complexity.
  - Classifies models across **8 print archetypes**: `Figurine / Trophy`, `Keychain / Flat Badge`, `3D Puffy Charm`, `Comb / Thin Teeth`, `Functional Case / Enclosure`, `Mechanism / Clicker`, `Structural Bracket`, and `Fine Detail / Mini`.
- **Three Engineering Pillars Built-In**:
  1. **#1 Ultra-Smooth Surface & Underside-HD**: Tuned outer wall speeds & accelerations, wider `0.45 mm` outer walls at `≤0.12 mm` LH for sharper undersides, progressive overhang slowdown (`35/20/10/10 mm/s`, `bridge_speed 18 mm/s`, `bridge_flow 0.92`), height-based speed limiting, optional scarf seam & zig-zag ironing.
  2. **#2 Tall-Safe, Easy-Breakaway Supports**: Height-adaptive Organic/Slim/Hybrid tree supports — lightweight `1W / 0.30 mm` for small parts (`<120 mm`), and **Auto Double-Wall lower trunks (`0.36–0.38 mm`) + Y-axis travel throttling (`200–240 mm/s`, `2200–2800 mm/s²`) + `7–8 mm` tree brim** for tall bedslinger prints (`≥120–160 mm`) so tall hair/top supports never snap! Uses cross-grain `rectilinear` 3-layer interfaces (`0.22–0.26 mm` spacing, `1.25–1.35× LH` Z-gap with 100% fan) for crisp, non-stringy undersides, plus optional dissimilar **CFS PETG↔PLA 0 mm Z-gap** interface guards.
  3. **#3 Material & Time Savings**: Lightning/Gyroid/Cubic infill selection (never legacy `grid`), smart prime tower & flush optimization, and real-time filament weight / print time / VND cost estimation.
- **Strict Creality Print 7.3 Schema Validation**:
  - Every generated JSON is validated against the embedded Creality Print 7.3 schema before export or installation (string-typed values, valid enum choices, forbidden legacy keys rejected).
- **1-Click Install + Companion Easy-Peel Filament**:
  - Automatically discovers `%APPDATA%\Creality\Creality Print\` user profiles and installs paired `.json` + `.info` files for both Process and Easy-Peel Filament presets (`support_material_interface_fan_speed = 100%`).
- **Studio-Grade Dark Desktop UI & Full Headless CLI**:
  - Modern Obsidian dark UI with drag-and-drop anywhere on the window (or drag `.3mf` directly onto `sparkx-preset-drop.exe`), instant live regeneration, visual overhang/build-plate telemetry, actionable Filament-Tab checklist, searchable JSON viewer, and `--cli` / `--validate` automation flags.

---

## Quick Start (GUI)

1. Launch `sparkx-preset-drop.exe` (or drag a `.3mf` file directly onto the `.exe` in File Explorer).
2. **Drag & drop any `.3mf` file** anywhere onto the window, or click **Chọn file `.3mf`...**.
3. Adjust **Material** (`Ender-PLA`, `PLA`, `PLA-Matte`, `PLA-Silk`, `PETG`, `TPU`), **Layer Height** (`Auto`, `0.08`, `0.12`, `0.16`, `0.20`), or expand **Tùy chỉnh nâng cao** for Archetype, Orientation, Support style, CFS Interface, and Batch quantity.
4. Click:
   - **Cài vào Creality Print 7.3** — installs Process Preset (`.json` + `.info`) directly into Creality Print 7.3.
   - **Cài Filament Easy-Peel** — installs the matching companion Easy-Peel Filament preset.
   - **Xuất cạnh `.3mf`** or **Lưu `.json`...** — exports a standalone validated `.json` preset.

> **Note:** Restart Creality Print 7.3 after installing a new Process or Filament preset so the slicer reloads user profiles.

---

## Headless CLI Reference

```powershell
# Analyze a .3mf model and emit structured JSON to stdout
sparkx-preset-drop.exe --cli "model.3mf" --material ender-pla --lh 0.12 --json

# Export a validated .json preset right next to the source .3mf
sparkx-preset-drop.exe --cli "model.3mf" --material pla --export-next --overwrite

# Install both Process preset and companion Easy-Peel Filament preset into Creality Print 7.3
sparkx-preset-drop.exe --cli "model.3mf" --material ender-pla --install --install-filament --overwrite

# Validate any existing Creality Print 7.3 Process Preset JSON
sparkx-preset-drop.exe --validate "My Preset.json" --json
```

| Flag | Values / Description |
| :--- | :--- |
| `--cli <file.3mf>` | Run headless `.3mf` analysis and preset generation |
| `--material <mat>` | `ender-pla` (default) \| `pla` \| `pla-matte` \| `pla-silk` \| `petg` \| `tpu` |
| `--lh <mm>` | `auto` (default) \| `0.08` \| `0.12` \| `0.16` \| `0.20` \| `0.24` \| `0.28` |
| `--archetype <type>` | `auto` \| `figurine-trophy` \| `keychain-flat` \| `charm-3d` \| `comb-thin-teeth` \| `functional-case` \| `mechanism-clicker` \| `structural-bracket` \| `fine-detail` |
| `--orientation <mode>` | `auto` \| `face-down` \| `face-up` |
| `--support <mode>` | `auto` \| `off` \| `tree-organic` \| `tree-slim` \| `tree-hybrid` \| `normal-snug` |
| `--interface <mat>` | `same` \| `petg` (PETG interface for PLA) \| `pla` (PLA interface for PETG) |
| `--interface-slot <1..16>` | CFS slot index for dissimilar support interface filament |
| `--light-colors` | Disable `flush_into_infill` to prevent dark bleed on white/pastel outer walls |
| `--batch <N>` | Number of copies on the build plate for filament & cost estimation |
| `--price-per-kg <VND>` | Filament cost per kg in VND (default `350000`) |
| `--name <str>` | Custom preset name (defaults to sanitized `.3mf` filename) |
| `--install` | Install Process preset (`.json` + `.info`) into Creality Print 7.3 |
| `--install-filament` | Install matching Easy-Peel Filament preset into Creality Print 7.3 |
| `--export-next` | Export `.json` beside the source `.3mf` file |
| `--out <path.json>` | Export `.json` to an explicit destination path |
| `--overwrite` | Allow overwriting existing preset files |
| `--json` | Emit machine-readable JSON output to stdout |
| `--validate <preset.json>` | Validate an existing Process Preset `.json` against Creality Print 7.3 schema |
| `-h`, `--help` | Show CLI help |
| `-V`, `--version` | Show version |

---

## Architecture

```text
sparkx-preset-drop/
├── assets/
│   └── creality-schema-7.3.json         # Embedded Creality Print 7.3 process schema
├── docs/
│   └── screenshots/                     # Studio UI screenshots
├── src/
│   ├── analyzer.rs                      # Native 3MF ZIP/XML parser, overhang & archetype classifier
│   ├── preset.rs                        # SPARKX i7 preset engine, cost estimator & checklist generator
│   ├── validator.rs                     # Strict Creality Print 7.3 schema & print-safety validator
│   ├── installer.rs                     # Creality Print 7.3 profile discovery, .json/.info installer & explorer reveal
│   ├── ui.rs                            # Precision Obsidian dark studio GUI (egui 0.29 + custom Painter controls)
│   ├── main.rs                          # CLI router, custom RGBA window icon & GUI entry point
│   └── lib.rs                           # Public library API & self-contained unit tests
├── Cargo.toml
└── LICENSE
```

---

## Build from Source

Requires Rust (`stable` toolchain on Windows):

```powershell
git clone https://github.com/devbaoo/sparkx-preset-drop.git
cd sparkx-preset-drop
cargo test --lib
cargo build --release
```

The standalone optimized binary (`opt-level=3`, `lto=true`, `strip=true`) is produced at:

```text
target\release\sparkx-preset-drop.exe
```

---

## License

Licensed under the [MIT License](LICENSE) © 2026 `devbaoo`.
