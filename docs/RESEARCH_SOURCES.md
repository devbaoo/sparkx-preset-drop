# Research sources (v0.3.0)

Provenance legend: **[installed]** read from the Creality Print 7.3 system presets on the author's machine; **[web]** deep link fetched and read on 2026-12-25 (anchors listed); **[market]** retail price ranges plus workshop-supplied figures; **[decision]** official tariff decision. Items whose figures could not be read from the page are listed under "Verification status".

## 1. Creality Print 7.3 system presets and SPARKX i7 hardware

Baselines our presets inherit from **[installed]** (folder `%APPDATA%\Creality\Creality Print\7.0\...` system profile for SPARKX i7):

| File | Used for |
| :--- | :--- |
| `0.12mm Fine @SPARKX i7 0.4 nozzle.json` | Fine process baseline (`0.12` layer height path) |
| `0.20mm Standard @SPARKX i7 0.4 nozzle.json` | Standard / structural baseline (`0.20`) |
| `Ender-PLA @SPARKX i7 0.4 nozzle.json` | Default filament baseline (`--material ender-pla`) |
| `CR-PETG @SPARKX i7 0.4 nozzle.json` | PETG filament baseline |

Hardware **[web]** Creality Wiki: [i7 User Guide](https://wiki.creality.com/en/sparkx/i7), [Introduction to i7 (components)](https://wiki.creality.com/en/sparkx/i7/components), [SPARKX i7 FAQ](https://wiki.creality.com/en/sparkx/i7/faq): build volume `260 × 260 × 255 mm` (confirmed), PSU `700 W` peak at `220 V`, max speed `500 mm/s`, max acceleration `12000 mm/s²`. Slicer docs: [Parameter Description: Quality](https://wiki.creality.com/en/software/creality-print/parameter-quality) (Quality > Seam > Scarf joint seam), [Parameter Description: Support](https://wiki.creality.com/en/software/creality-print/parameter-support) (Tree Support), [Supports settings](https://wiki.creality.com/en/software/update-released/Support/support-settings). Used by: build-volume checks in `src/splitter.rs`, tall-bedslinger throttling, cost wattage rationale ([SLICER_COST.md](SLICER_COST.md)).

## 2. OrcaSlicer Wiki **[web]**

Base: https://github.com/SoftFever/OrcaSlicer/wiki (pages resolve under `OrcaSlicer/OrcaSlicer`).

- Scarf joint seam: [quality_settings_seam](https://github.com/OrcaSlicer/OrcaSlicer/wiki/quality_settings_seam) (anchors `#scarf-length`, `#scarf-steps`, `#scarf-joint-speed`, `#scarf-joint-for-inner-walls`). Page states defaults `20 mm` length and `10` steps; speed below `100 mm/s`, percentages relative to wall speed.
- Overhang speed: [speed_settings_overhang_speed](https://github.com/OrcaSlicer/OrcaSlicer/wiki/speed_settings_overhang_speed) (anchors `#slow-down-for-overhang`, `#speed`, `#bridge-speed`; width bands 0–10 / 10–25 / 25–50 / 50–75 / 75–100 %).
- Tree/Organic styles: [support_settings_support](https://github.com/OrcaSlicer/OrcaSlicer/wiki/support_settings_support) (anchors `#style`, `#organic`, `#tree-slim`, `#tree-strong`); branch geometry: [support_settings_tree](https://github.com/OrcaSlicer/OrcaSlicer/wiki/support_settings_tree).
- `top_z_distance`, interface spacing, interface top layers: [support_settings_advanced](https://github.com/OrcaSlicer/OrcaSlicer/wiki/support_settings_advanced) (sections "Z distance", "Interface spacing", "Interface layers").

| Topic | Guidance cited | Emitted key = value (`src/preset.rs`) |
| :--- | :--- | :--- |
| Scarf joint length | `15–20 mm` | `seam_slope_min_length=15` |
| Scarf steps | `10` | `seam_slope_steps=10` |
| Scarf speed | `50%` | `scarf_joint_speed=50%` |
| Scarf on inner walls | enabled | `seam_slope_inner_walls=1` |
| Conditional scarf | enabled | `seam_slope_conditional=1` |
| Angle threshold | `155°` | `scarf_angle_threshold=155` |
| Tree support Z gap | `top_z_distance = 1.25–1.5 × layer height` | `support_top_z_distance` (computed from LH) |
| Interface layers | `2–3` | `support_interface_top_layers=3`, bottom `0` on plate-only else `2` |
| Interface spacing | `0.22–0.36 mm` | `support_interface_spacing` (`0.22`–`0.36` by LH/archetype) |
| XY/Z priority | Z wins over XY | `support_xy_overrides_z=z_overrides_xy` |
| Tree adaptive layers | off (keeps Z gap exact) | `tree_support_adaptive_layer_height=0` |
| Overhang slowdown | quartile speeds `overhang_1_4 … overhang_4_4` | `enable_overhang_speed=1` plus per-quartile speeds |
| Curled perimeters | slow down | `slowdown_for_curled_perimeters=1` |
| Reverse on odd | alternate direction on overhangs | `overhang_reverse=1`, `overhang_reverse_threshold=50%` |

## 3. Prusa Knowledge Base and Ellis' Print Tuning Guide **[web]**

- Prusa: [Organic Supports](https://help.prusa3d.com/article/organic-supports_480131), [Support material](https://help.prusa3d.com/article/support-material_1698); the Arachne perimeter generator is documented in the PrusaSlicer section ([PrusaSlicer 2.9 index](https://help.prusa3d.com/product/prusaslicer/prusaslicer_204)).
- Ellis: [Extrusion multiplier](https://ellis3dp.com/Print-Tuning-Guide/articles/extrusion_multiplier.html), [Pressure advance](https://ellis3dp.com/Print-Tuning-Guide/articles/index_pressure_advance.html), [Cooling and layer times](https://ellis3dp.com/Print-Tuning-Guide/articles/cooling_and_layer_times.html) (fan speed, minimum layer time).

| Topic | Guidance cited | Emitted |
| :--- | :--- | :--- |
| Arachne thin walls | tune minimum bead width and feature size | `min_bead_width=75%` (comb/fine/keychain) else `80%`; `min_feature_size=25%` |
| Small-perimeter slowdown | slow short loops | `small_perimeter_threshold=10` (thin features) else `6.5`; `small_perimeter_speed=30` (thin, PLA-Silk, PETG, TPU) else `38` |
| PLA cooling | 100% part fan + minimum layer time | fan 100%, `slow_down_layer_time=10` |
| PETG cooling | `25–50%` fan, overhang boost `60–80%` | `slow_down_layer_time=12`, `overhang_fan_speed` boost, `overhang_fan_threshold=25%` |
| Flow / extrusion | calibrate flow per filament | `bridge_flow=0.95`, `scarf_joint_flow_ratio=0.98` |
| Power draw | typical desktop FDM steady print draw `~70–160 W` vs the `700 W` PSU peak (see §1) | cost default `150 W` |

## 4. Vietnam pricing and tariff

- Filament **[market]**: `2025–2026` Shopee / Lazada VN 1 kg spool ranges. Workshop-supplied: PETG basic/silk/matte `110–130k VND/kg`, budget PLA `140–150k`, PLA+ `160–170k`. Researched ranges: Ender-PLA `150–190k`, PLA Matte `170–230k`, PLA Silk `200–290k`, Hyper PLA `230–340k`, TPU 95A `320–550k`, ABS `180–290k`, ASA `250–420k`, PETG-CF `300–450k`. Retail listings move, so they are editable defaults (`%APPDATA%\Invora\prices.json`). Table: [SLICER_COST.md](SLICER_COST.md).
- Electricity **[decision]**: EVN Decision `2892/QĐ-BCT`, effective `2026-11-01`, 5-tier residential `1,901 / 2,289 / 2,894 / 3,456 / 3,844 VND/kWh`, VAT added on top. Encoded in `EvnTariff` (`src/costing.rs`).

## Verification status (2026-12-25)

- Read on the page: Orca seam, overhang-speed and support-advanced pages; Ellis cooling page exists; Prusa Organic Supports found via search; Creality i7 build volume `260 × 260 × 255 mm`.
- Creality wiki pages render client-side, so the `500 mm/s`, `12000 mm/s²`, `700 W` and `220 V` figures could not be read from the fetched text. They come from the project brief; confirm them on the i7 User Guide before quoting externally.
- Orca's page default is `20 mm` scarf length; we emit `15` (within the `15–20 mm` range). The `50%` speed and `155°` threshold are our choices under the page's `<100 mm/s` guidance.
- Shopee/Lazada ranges and the EVN decision have no stable deep link; the figures above are the supplied/researched values.
- "Emitted" columns come from the code, which is the source of truth if a cited page changes.
