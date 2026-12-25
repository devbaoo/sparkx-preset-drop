# Preset rules (R1)

Source of truth: `generate_process_preset` in `src/preset.rs`. Values below match the code; external references are in [RESEARCH_SOURCES.md](RESEARCH_SOURCES.md) and were not re-fetched.

Process keys go to the **process** preset (`type: process`); `generate_companion_filament_preset` emits the **filament** preset (1-element string arrays: nozzle/bed temps, fans, `support_material_interface_fan_speed = 100%`). All values are strings; vector keys come from the embedded 7.3 schema.

## Rules

| Rule | Trigger | Process keys set |
| :--- | :--- | :--- |
| Tall bedslinger >=120 mm | part height >=120 | `travel_speed 240`, `travel_acceleration 2800`, `travel_jerk 6`, `sparse_infill_acceleration 2400`; inner/default accel capped 2200/2500; tree support single-wall off (`tree_support_wall_count 0`), double-wall dia 2.8, brim 7 |
| Tall bedslinger >=160 mm | part height >=160 | `travel_speed 200`, `travel_acceleration 2200`, `travel_jerk 5`, `sparse_infill_acceleration 2000`; accel capped 1800/2000; double-wall dia 2.2, tree brim 8; support line 0.95×nozzle at 65 mm/s |
| Height speed limit | height >=80 | `speed_limit_to_height_enable 1` |
| Underside-HD | LH <=0.12, nozzle >=0.35, Figurine/Charm/FineDetail | `outer_wall_line_width 0.45` |
| Overhang slowdown | material/archetype | `overhang_1_4..4_4_speed`: fine/aesthetic or LH<=0.12 `35/20/10/10`; PETG/Silk `38/22/10/10`; TPU `28/18/10/10`; else `45/25/10/10`; `bridge_speed 22` (TPU 16) |
| Bridge flow | aesthetic/fine archetypes | `bridge_flow 0.95`, `thick_bridges 0` (supports on: 0.95 aesthetic / 0.92 other) |
| Support interface | supports on, same-material | top 3 layers, `support_interface_pattern rectilinear`, spacing 0.22 (LH<=0.12) / 0.24 (flat ceiling) / 0.26; matte/silk/PETG/TPU 0.32–0.36; `support_top_z_distance` from `lookup_support_z_gap` |
| Dissimilar interface | `--interface petg\|pla` | Z gaps 0, spacing 0, 2 top layers, `support_interface_filament` = slot; warning: set flushing volume 700–900 mm³ |
| Broad sculpt undersides | Figurine/Charm/FineDetail with steep overhang area >=500 mm² | `support_critical_regions_only 0`, `support_threshold_angle 34` (else 30) |
| Wall generator | always | `arachne`, `detect_thin_wall 0`, `enable_arc_fitting 1`; mesh bloat adds `resolution 0.012` |
| Walls / infill | archetype + analysis | defaults e.g. Figurine 3 walls, Comb 4, Bracket 4; TPU >=4 walls + `gyroid`; legacy `grid` is replaced |
| Scarf seam gate | auto | off for TPU, Comb, Keychain, Case, Bracket or thin teeth/fins; forced-on on Comb warns |
| Safe ironing gate | auto | only PLA/PLA-Matte + Keychain/Case + face-up + flat top; blocked for PLA-Silk, TPU, Comb |
| Brim | policy 7 | tall tree-slim gets >=5 mm brim; see code |
| Small perimeters | thin features/archetype or Silk/PETG/TPU | `small_perimeter_speed 30` (else 38), threshold 10 (else 6.5) |
| CFS policy | color mode | single: `by layer`, no prime tower; by-object warns above ~38 mm; multi: prime tower 25 wide, `flush_multiplier 0.70`; >25 swaps warns |
| Layer-height warning | LH <=0.12 on Mechanism/Case/Bracket | warning only (+35–65% time) |

## Safety invariants

- Output always passes `validate_preset` (schema types, enums, forbidden legacy keys) before export/install.
- Same-material "dissimilar interface" is rejected.
- Ironing never enabled for Silk, TPU or comb teeth, even if forced.
- Custom overrides apply last and are still validated.
- `grid` infill is never emitted.
