# Slicer & cost (R3)

Code: `src/slicer.rs`, `src/costing.rs`. Sources and provenance: [RESEARCH_SOURCES.md](RESEARCH_SOURCES.md) §1 (hardware), §3 (Ellis power draw), §4 (VN prices, EVN Decision 2892/QĐ-BCT). Prices are retail defaults and editable via `%APPDATA%\Invora\prices.json`.

## Metric source priority (`CostSource`)

1. **Live CLI slice**: OrcaSlicer (`orca-slicer.exe`), Bambu Studio (`bambu-studio.exe`) or PrusaSlicer (`prusa-slicer-console.exe`). Discovery: `--slicer <path>`, `INVORA_SLICER`, then default `C:\Program Files\...`. Unknown custom names get Orca flags.
2. **3MF / G-code slice metadata**: grams and time already embedded in the file.
3. **Calibrated estimate**: heuristic scaled by learned multipliers.
4. **Heuristic estimate**: geometry-based fallback.

`CrealityPrint.exe` is never invoked: it is GUI-only with no CLI slicing mode.

## Calibration

`CalibrationStore` keeps per `material class @ layer height` multipliers for grams and hours. `new = 0.65·old + 0.35·(actual/estimate)`, clamped `0.5–2.0` (EMA α = 0.35). Feed the raw estimate, not the calibrated one. Saved atomically to `%APPDATA%\Invora\calibration.json`; a corrupt file falls back to defaults.

## Filament catalog: all 13 materials (VND/kg)

| CLI `--material` | Catalog name | Min | Default | Max |
| :--- | :--- | ---: | ---: | ---: |
| `petg` | PETG basic | 110,000 | 120,000 | 130,000 |
| `petg-silk` | PETG silk | 110,000 | 120,000 | 130,000 |
| `petg-matte` | PETG matte | 110,000 | 120,000 | 130,000 |
| `pla` | PLA (budget) | 140,000 | 145,000 | 150,000 |
| `pla-plus` | PLA+ | 160,000 | 165,000 | 170,000 |
| `ender-pla` | Ender-PLA | 150,000 | 165,000 | 190,000 |
| `pla-matte` | PLA Matte | 170,000 | 195,000 | 230,000 |
| `pla-silk` | PLA Silk | 200,000 | 235,000 | 290,000 |
| `hyper-pla` | Hyper PLA | 230,000 | 280,000 | 340,000 |
| `tpu` | TPU 95A | 320,000 | 380,000 | 550,000 |
| `abs` | ABS | 180,000 | 210,000 | 290,000 |
| `asa` | ASA | 250,000 | 310,000 | 420,000 |
| `petg-cf` | PETG-CF | 300,000 | 390,000 | 450,000 |

Ranges: 2025–2026 Shopee/Lazada VN 1 kg spool listings plus workshop-supplied PETG/PLA/PLA+ ([RESEARCH_SOURCES.md §4](RESEARCH_SOURCES.md)). Source: `CATALOG` in `src/costing.rs`; a unit test asserts each `default` equals `Material::default_price_per_kg_vnd`. `--price-per-kg` overrides per run.

## Electricity: EVN Decision 2892/QĐ-BCT (effective 2026-11-01)

VND/kWh, excluding VAT (VAT default 8%):

| Tier | Rate |
| :--- | ---: |
| 1 | 1,901 |
| 2 | 2,289 |
| 3 (default) | 2,894 |
| 4 | 3,456 |
| 5 | 3,844 |
| Commercial | 3,117 |
| Custom | `--rate` |

## Power: 150 W steady vs 700 W peak

The SPARKX i7 PSU is rated `700 W` at `220 V`, but that is the peak (bed + hotend + motors all heating at once). Once heated, a desktop FDM printer averages roughly `70–160 W`, so cost uses a `150 W` steady average (`--watts` to change). The `70–160 W` range is the typical measured desktop FDM steady printing draw (PLA ~70–110 W, PETG ~100–160 W); the `700 W` figure is from the [SPARKX i7 wiki](https://wiki.creality.com/en/sparkx/i7) (see the verification note in RESEARCH_SOURCES.md). Using 700 W would overstate electricity about 4–5×.

```
kWh        = watts / 1000 × hours
power_vnd  = kWh × rate × (1 + VAT/100)
filament   = grams / 1000 × price_per_kg
total      = filament + power_vnd;  per_unit = total / batch
```
