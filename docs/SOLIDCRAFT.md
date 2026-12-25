# SolidCraft hand-off (R2)

Code: `src/solidcraft.rs`.

## Scope

SolidCraft's own CLI only opens `design.sc` or `part.step`. It cannot take a `.3mf` argument, so Invora does not pass one.

## Workflow

1. Invora writes the split parts to a `.3mf` (`write_3mf`).
2. With launch enabled, it reveals the file in Explorer and starts SolidCraft (no file argument).
3. In SolidCraft: drag the `.3mf` in, or **File > Import**.

SolidCraft is located via `INVORA_SOLIDCRAFT`, then `C:\Program Files\SolidCraft\solidcraft.exe`, then `PATH`. If missing, the export still succeeds and the message says to set `INVORA_SOLIDCRAFT`.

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
