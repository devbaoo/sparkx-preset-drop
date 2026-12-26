mod ui;

use serde_json::{json, Value};
use invora_print_studio::{
    analyze_3mf, compute_cost_breakdown, discover_slicer, parse_3mf_slicer_metadata,
    slice_with_cli, CalibrationStore, CostBreakdown, CostEstimate, EvnTariff, PowerSettings,
    PriceStore, EVN_TARIFF_EFFECTIVE, discover_creality_env, export_next_to_3mf, export_preset_json,
    generate_companion_filament_preset, generate_process_preset, install_filament_preset,
    install_process_preset, load_parts, split_parts, validate_preset_json_str, write_3mf, Archetype,
    JointKind, LayerHeightChoice, Material, Mesh, OrientationMode, PresetRequest, SplitMode,
    SplitParams, SplitReport, SupportInterfaceMaterial, SupportModeOverride,
};
use glam::Vec3;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

#[cfg(windows)]
fn detach_console_if_owned() {
    extern "system" {
        fn GetConsoleProcessList(lpdwProcessList: *mut u32, dwProcessCount: u32) -> u32;
        fn FreeConsole() -> i32;
    }
    unsafe {
        let mut pids = [0u32; 2];
        let count = GetConsoleProcessList(pids.as_mut_ptr(), 2);
        // Only free the console if Windows created a dedicated console just for this GUI process
        // (e.g. user double-clicked the .exe or dragged a .3mf onto the .exe icon in Explorer).
        if count == 1 {
            let _ = FreeConsole();
        }
    }
}

#[cfg(not(windows))]
fn detach_console_if_owned() {}

/// Logs a fatal GUI startup error to `%LOCALAPPDATA%\Invora\startup.log` and shows a message box on Windows.
fn report_gui_error(msg: &str) {
    let dir = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("Invora");
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("startup.log"), format!("{msg}\n"));
    eprintln!("[ERROR] {msg}");

    #[cfg(windows)]
    {
        extern "system" {
            fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
        }
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let text = wide(&format!("Không khởi động được Invora Print Studio.\n\n{msg}\n\nNhật ký: {}", dir.join("startup.log").display()));
        let caption = wide("Invora Print Studio");
        // MB_OK | MB_ICONERROR
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10) };
    }
}

fn print_help() {
    let ver = env!("CARGO_PKG_VERSION");
    println!(
        r#"Invora Print Studio v{ver}
Drop any .3mf file to analyze geometry and generate a Creality Print 7.3 validated preset for Creality SPARKX i7.

USAGE:
  GUI Drag-and-Drop Mode (default):
    invora-studio.exe
    invora-studio.exe <model.3mf>

  Headless CLI Mode:
    invora-studio.exe --cli <model.3mf> [OPTIONS]

  Validate Existing Preset JSON:
    invora-studio.exe --validate <preset.json> [--json]

  Analyze geometry (parts, triangles, bbox, volume, watertight):
    invora-studio.exe analyze <model.3mf|stl|obj> [--json]

  Generate a preset (same as --cli):
    invora-studio.exe preset <model.3mf> [OPTIONS]

  Split a model into two printable halves with an interlocking joint:
    invora-studio.exe split <model.3mf|stl|obj> [--mode auto|z] [--z <mm>]
        [--joint tapered|keyed|dovetail] [--clearance <mm>]
        [--arrange-plate | --keep-assembled] [--out <path.3mf>] [--json]
    --z <mm> is measured up from the model bottom; default --out is <stem>_split.3mf next to the input.

  Cost breakdown (filament + EVN electricity, VND):
    invora-studio.exe cost <model.3mf|stl|obj> [--material <mat>] [--lh <mm>] [--batch <N>]
        [--price-per-kg <VND>] [--watts <W>] [--tariff tier1..tier5|commercial|custom]
        [--rate <VND/kWh>] [--vat <pct>] [--slicer <path>] [--json]
    Uses a real slice (Orca/Bambu/Prusa) if found, else 3MF slice metadata, else the calibrated estimate.
    --rate implies a custom tariff; defaults: 150 W, tier3, 8% VAT.

CLI OPTIONS:
  --cli <file.3mf>             Run headless analysis & preset generation on a .3mf file
  --material <mat>             ender-pla | pla | pla-plus | pla-matte | pla-silk | hyper-pla |
                               petg | petg-silk | petg-matte | tpu | abs | asa | petg-cf
                                                                                    (default: ender-pla)
  --lh <mm>                    auto | 0.08 | 0.12 | 0.16 | 0.20 | 0.24 | 0.28       (default: auto)
  --archetype <type>           auto | figurine-trophy | keychain-flat | charm-3d |
                               comb-thin-teeth | functional-case | mechanism-clicker |
                               structural-bracket | fine-detail                     (default: auto)
  --orientation <mode>         auto | face-down | face-up                           (default: auto)
  --support <mode>             auto | off | tree-organic | tree-slim |
                               tree-hybrid | normal-snug                            (default: auto)
  --interface <mat>            same | petg | pla                                    (default: same)
  --interface-slot <1..16>     CFS slot number for dissimilar support interface
  --light-colors               Disable flush_into_infill to protect white/pastel outer walls
  --batch <N>                  Number of copies on build plate for cost estimate    (default: 1)
  --price-per-kg <VND>         Filament price in VND/kg for cost estimate           (default: per material)
  --name <str>                 Custom preset name (default: sanitized .3mf filename)
  --install                    Install Process preset (.json + .info) into Creality Print 7.3
  --install-filament           Install matching Easy-Peel Filament preset into Creality Print 7.3
  --export-next                Export standalone .json right next to the source .3mf file
  --out <path.json>            Export standalone .json to a specific destination path
  --overwrite                  Allow overwriting existing preset files
  --json                       Emit structured machine-readable JSON output to stdout
  --validate <preset.json>     Validate any Creality Print 7.3 Process Preset JSON file
  -h, --help                   Show this help text
  -V, --version                Show version

EXAMPLES:
  invora-studio.exe model.3mf
  invora-studio.exe --cli model.3mf --material ender-pla --lh 0.12 --export-next --json
  invora-studio.exe --cli model.3mf --material pla --install --install-filament --overwrite
  invora-studio.exe --validate "My Preset.json" --json"#
    );
}

#[derive(Debug)]
struct CliOptions {
    file: PathBuf,
    req: PresetRequest,
    install: bool,
    install_filament: bool,
    export_next: bool,
    out_path: Option<PathBuf>,
    overwrite: bool,
    json_output: bool,
}

#[allow(clippy::large_enum_variant)] // shortcut: built once at startup
enum LaunchMode {
    Help,
    Version,
    Gui(Option<PathBuf>),
    Validate { path: PathBuf, json_output: bool },
    Cli(CliOptions),
}

fn parse_material(s: &str) -> Result<Material, String> {
    Material::from_str_lossy(s).ok_or_else(|| {
        format!(
            "Invalid --material '{}'. Expected: ender-pla | pla | pla-plus | hyper-pla | pla-matte | pla-silk | petg | petg-silk | petg-matte | petg-cf | abs | asa | tpu",
            s.trim()
        )
    })
}

fn parse_lh(s: &str) -> Result<LayerHeightChoice, String> {
    match s.trim().to_lowercase().as_str() {
        "auto" => Ok(LayerHeightChoice::Auto),
        "0.08" | "0.08mm" => Ok(LayerHeightChoice::Lh008),
        "0.12" | "0.12mm" => Ok(LayerHeightChoice::Lh012),
        "0.16" | "0.16mm" => Ok(LayerHeightChoice::Lh016),
        "0.20" | "0.2" | "0.20mm" => Ok(LayerHeightChoice::Lh020),
        "0.24" | "0.24mm" => Ok(LayerHeightChoice::Lh024),
        "0.28" | "0.28mm" => Ok(LayerHeightChoice::Lh028),
        other => Err(format!(
            "Invalid --lh '{other}'. Expected: auto | 0.08 | 0.12 | 0.16 | 0.20 | 0.24 | 0.28"
        )),
    }
}

fn parse_archetype(s: &str) -> Result<Option<Archetype>, String> {
    let low = s.trim().to_lowercase();
    if low == "auto" {
        return Ok(None);
    }
    Archetype::from_str_lossy(&low).map(Some).ok_or_else(|| {
        format!(
            "Invalid --archetype '{s}'. Expected: auto | figurine-trophy | keychain-flat | charm-3d | comb-thin-teeth | functional-case | mechanism-clicker | structural-bracket | fine-detail"
        )
    })
}

fn parse_orientation(s: &str) -> Result<OrientationMode, String> {
    match s.trim().to_lowercase().as_str() {
        "auto" => Ok(OrientationMode::Auto),
        "face-down" | "facedown" => Ok(OrientationMode::FaceDown),
        "face-up" | "faceup" => Ok(OrientationMode::FaceUp),
        other => Err(format!(
            "Invalid --orientation '{other}'. Expected: auto | face-down | face-up"
        )),
    }
}

fn parse_support(s: &str) -> Result<SupportModeOverride, String> {
    match s.trim().to_lowercase().as_str() {
        "auto" => Ok(SupportModeOverride::Auto),
        "off" | "none" => Ok(SupportModeOverride::Off),
        "tree-organic" | "organic" => Ok(SupportModeOverride::TreeOrganic),
        "tree-slim" | "slim" => Ok(SupportModeOverride::TreeSlim),
        "tree-hybrid" | "hybrid" => Ok(SupportModeOverride::TreeHybrid),
        "normal-snug" | "snug" => Ok(SupportModeOverride::NormalSnug),
        other => Err(format!(
            "Invalid --support '{other}'. Expected: auto | off | tree-organic | tree-slim | tree-hybrid | normal-snug"
        )),
    }
}

fn parse_interface(s: &str) -> Result<SupportInterfaceMaterial, String> {
    match s.trim().to_lowercase().as_str() {
        "same" | "default" => Ok(SupportInterfaceMaterial::Same),
        "petg" | "petg-for-pla" | "petg->pla" => Ok(SupportInterfaceMaterial::PetgForPla),
        "pla" | "pla-for-petg" | "pla->petg" => Ok(SupportInterfaceMaterial::PlaForPetg),
        other => Err(format!(
            "Invalid --interface '{other}'. Expected: same | petg | pla"
        )),
    }
}

fn next_arg(args: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| format!("Missing value for {flag}"))
}

fn parse_args(args: &[String]) -> Result<LaunchMode, String> {
    if args.is_empty() {
        return Ok(LaunchMode::Gui(None));
    }

    // Check help / version first
    if args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(LaunchMode::Help);
    }
    if args.iter().any(|a| a == "-V" || a == "--version") {
        return Ok(LaunchMode::Version);
    }

    // Single positional .3mf file without flags -> launch GUI with pre-loaded file
    if args.len() == 1 && !args[0].starts_with('-') {
        return Ok(LaunchMode::Gui(Some(PathBuf::from(&args[0]))));
    }

    // Check validate mode
    if let Some(v_pos) = args.iter().position(|a| a == "--validate") {
        let path = args
            .get(v_pos + 1)
            .ok_or_else(|| "Missing path after --validate".to_string())?;
        let json_output = args.iter().any(|a| a == "--json");
        return Ok(LaunchMode::Validate {
            path: PathBuf::from(path),
            json_output,
        });
    }

    // Parse CLI mode
    let mut is_cli = false;
    let mut file: Option<PathBuf> = None;
    let mut req = PresetRequest::default();
    let mut install = false;
    let mut install_filament = false;
    let mut export_next = false;
    let mut out_path: Option<PathBuf> = None;
    let mut overwrite = false;
    let mut json_output = false;

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--cli" => {
                is_cli = true;
                if let Some(next) = args.get(i + 1) {
                    if !next.starts_with('-') && file.is_none() {
                        file = Some(PathBuf::from(next));
                        i += 1;
                    }
                }
            }
            "--file" => {
                is_cli = true;
                let v = next_arg(args, &mut i, "--file")?;
                file = Some(PathBuf::from(v));
            }
            "--material" => {
                let v = next_arg(args, &mut i, "--material")?;
                req.material = parse_material(&v)?;
            }
            "--lh" | "--layer-height" => {
                let v = next_arg(args, &mut i, arg)?;
                req.layer_height = parse_lh(&v)?;
            }
            "--archetype" => {
                let v = next_arg(args, &mut i, "--archetype")?;
                req.archetype_override = parse_archetype(&v)?;
            }
            "--orientation" => {
                let v = next_arg(args, &mut i, "--orientation")?;
                req.orientation_mode = parse_orientation(&v)?;
            }
            "--support" => {
                let v = next_arg(args, &mut i, "--support")?;
                req.support_mode = parse_support(&v)?;
            }
            "--interface" => {
                let v = next_arg(args, &mut i, "--interface")?;
                req.support_interface_material = parse_interface(&v)?;
            }
            "--interface-slot" => {
                let v = next_arg(args, &mut i, "--interface-slot")?;
                let slot: u8 = v
                    .parse()
                    .map_err(|_| format!("Invalid --interface-slot '{v}' (expected 1..16)"))?;
                if !(1..=16).contains(&slot) {
                    return Err(format!("--interface-slot must be between 1 and 16, got {slot}"));
                }
                req.support_interface_filament_slot = Some(slot);
            }
            "--light-colors" => {
                req.light_colors = true;
            }
            "--batch" => {
                let v = next_arg(args, &mut i, "--batch")?;
                let n: u32 = v
                    .parse()
                    .map_err(|_| format!("Invalid --batch '{v}' (expected positive integer)"))?;
                if n == 0 {
                    return Err("--batch must be >= 1".to_string());
                }
                req.batch_qty = n;
            }
            "--price-per-kg" => {
                let v = next_arg(args, &mut i, "--price-per-kg")?;
                let p: f64 = v
                    .parse()
                    .map_err(|_| format!("Invalid --price-per-kg '{v}' (expected number)"))?;
                req.price_per_kg_vnd = Some(p.max(0.0));
            }
            "--name" => {
                let v = next_arg(args, &mut i, "--name")?;
                req.preset_name = Some(v);
            }
            "--install" => {
                install = true;
            }
            "--install-filament" => {
                install_filament = true;
            }
            "--export-next" => {
                export_next = true;
            }
            "--out" => {
                let v = next_arg(args, &mut i, "--out")?;
                out_path = Some(PathBuf::from(v));
            }
            "--overwrite" => {
                overwrite = true;
            }
            "--json" => {
                json_output = true;
            }
            other if !other.starts_with('-') && file.is_none() => {
                file = Some(PathBuf::from(other));
            }
            unknown => {
                return Err(format!(
                    "Unknown argument '{unknown}'. Run with --help to see supported options."
                ));
            }
        }
        i += 1;
    }

    if !is_cli {
        return Err("Unrecognized flags without --cli or --validate. Run with --help.".to_string());
    }

    let file = file.ok_or_else(|| {
        "Missing input .3mf file path for --cli. Usage: invora-studio --cli <model.3mf> [OPTIONS]"
            .to_string()
    })?;

    Ok(LaunchMode::Cli(CliOptions {
        file,
        req,
        install,
        install_filament,
        export_next,
        out_path,
        overwrite,
        json_output,
    }))
}

fn run_validate(path: PathBuf, json_output: bool) -> ExitCode {
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            if json_output {
                let out = json!({
                    "file": path.display().to_string(),
                    "valid": false,
                    "errors": [format!("Failed to read file: {e}")],
                    "warnings": []
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                eprintln!("[ERROR] Failed to read {}: {e}", path.display());
            }
            return ExitCode::from(1);
        }
    };

    let res = validate_preset_json_str(&raw);
    if json_output {
        let out = json!({
            "file": path.display().to_string(),
            "valid": res.valid,
            "errors": res.errors,
            "warnings": res.warnings,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!(
            "Validate {}: {}",
            path.display(),
            if res.valid { "PASS" } else { "FAIL" }
        );
        for err in &res.errors {
            println!("  [ERROR] {err}");
        }
        for warn in &res.warnings {
            println!("  [WARN]  {warn}");
        }
    }

    if res.valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn run_cli(opts: CliOptions) -> ExitCode {
    let env = discover_creality_env();
    let analysis = match analyze_3mf(
        &opts.file,
        opts.req.material.process_class(),
        0.4,
        opts.req.archetype_override,
    ) {
        Ok(r) => r,
        Err(e) => {
            emit_cli_error(&e, opts.json_output);
            return ExitCode::from(1);
        }
    };

    let bundle = match generate_process_preset(&opts.req, Some(&analysis), &env) {
        Ok(b) => b,
        Err(e) => {
            emit_cli_error(&e, opts.json_output);
            return ExitCode::from(1);
        }
    };

    if !bundle.validation.valid {
        if opts.json_output {
            let out = json!({
                "ok": false,
                "analysis": analysis,
                "effective": bundle.effective,
                "validation": bundle.validation,
                "warnings": bundle.warnings,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
            );
        } else {
            eprintln!("[ERROR] Generated preset failed Creality Print 7.3 validation:");
            for err in &bundle.validation.errors {
                eprintln!("  - {err}");
            }
        }
        return ExitCode::from(1);
    }

    let mut installed_process: Option<Value> = None;
    let mut installed_filament: Option<Value> = None;
    let mut exported_next: Option<String> = None;
    let mut exported_out: Option<String> = None;

    if opts.install {
        match install_process_preset(&bundle.preset, &env, opts.overwrite) {
            Ok(rep) => {
                installed_process = Some(json!({
                    "json_paths": rep.written_json_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    "info_paths": rep.written_info_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                }));
            }
            Err(e) => {
                emit_cli_error(&format!("--install failed: {e}"), opts.json_output);
                return ExitCode::from(1);
            }
        }
    }

    if opts.install_filament {
        let fp = generate_companion_filament_preset(
            opts.req.material,
            &opts.req.printer,
            &opts.req.nozzle,
            &env,
        );
        match install_filament_preset(&fp.preset, &env, opts.overwrite) {
            Ok(rep) => {
                installed_filament = Some(json!({
                    "name": fp.name,
                    "inherits": fp.inherits,
                    "json_paths": rep.written_json_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                    "info_paths": rep.written_info_paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
                }));
            }
            Err(e) => {
                emit_cli_error(&format!("--install-filament failed: {e}"), opts.json_output);
                return ExitCode::from(1);
            }
        }
    }

    if opts.export_next {
        match export_next_to_3mf(&bundle.preset, &opts.file, opts.overwrite) {
            Ok(p) => exported_next = Some(p.display().to_string()),
            Err(e) => {
                emit_cli_error(&format!("--export-next failed: {e}"), opts.json_output);
                return ExitCode::from(1);
            }
        }
    }

    if let Some(out_p) = &opts.out_path {
        match export_preset_json(&bundle.preset, out_p, opts.overwrite) {
            Ok(p) => exported_out = Some(p.display().to_string()),
            Err(e) => {
                emit_cli_error(&format!("--out failed: {e}"), opts.json_output);
                return ExitCode::from(1);
            }
        }
    }

    if opts.json_output {
        let out = json!({
            "ok": true,
            "creality_env": env,
            "analysis": analysis,
            "effective": bundle.effective,
            "validation": bundle.validation,
            "warnings": bundle.warnings,
            "companion_checks": bundle.companion_checks,
            "cost_estimate": bundle.cost_estimate,
            "actions": {
                "installed_process": installed_process,
                "installed_filament": installed_filament,
                "exported_next": exported_next,
                "exported_out": exported_out,
            },
            "preset": bundle.preset,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        println!("=== Invora Print Studio ===");
        println!("File:       {}", opts.file.display());
        println!(
            "Archetype:  {} ({:.0}% confidence)",
            analysis.classification.archetype.display_name(),
            analysis.classification.confidence * 100.0
        );
        println!(
            "Dimensions: {:.1} x {:.1} x {:.1} mm | Vol: {:.2} cm^3 | {} tris ({} ms)",
            analysis.bbox_mm.x,
            analysis.bbox_mm.y,
            analysis.bbox_mm.z,
            analysis.volume_cm3,
            analysis.triangle_count,
            analysis.parse_ms
        );
        println!(
            "Preset:     {} (inherits: {})",
            bundle.effective.preset_name, bundle.effective.inherits
        );
        println!(
            "Settings:   Material={} | LH={}mm | Support={} (plate_only={}) | Infill={} {}% | Walls={}",
            bundle.effective.material.display_name(),
            bundle.effective.layer_height_mm,
            bundle.effective.support_mode,
            bundle.effective.support_on_build_plate_only,
            bundle.effective.infill_pattern,
            bundle.effective.infill_density_pct,
            bundle.effective.wall_loops
        );
        println!(
            "Schema 7.3: PASS ({} keys)",
            bundle.preset.len()
        );
        if let Some(c) = &bundle.cost_estimate {
            println!(
                "Estimate:   {:.1}g total (part {:.1}g, sup {:.1}g, purge {:.1}g, waste {:.1}%) | {:.2}h | {:.0} VND (batch x{})",
                c.total_g,
                c.part_g,
                c.support_g,
                c.purge_g,
                c.waste_pct,
                c.total_print_hours,
                c.total_cost_vnd,
                c.batch_qty
            );
        }
        if let Some(p) = &exported_next {
            println!("Exported next to 3MF: {p}");
        }
        if let Some(p) = &exported_out {
            println!("Exported to:          {p}");
        }
        if installed_process.is_some() {
            println!(
                "Installed Process preset into Creality Print {}.",
                env.version_label
            );
        }
        if installed_filament.is_some() {
            println!(
                "Installed Easy-Peel Filament preset into Creality Print {}.",
                env.version_label
            );
        }
        if !bundle.warnings.is_empty() {
            println!("Warnings:");
            for w in &bundle.warnings {
                println!("  - {w}");
            }
        }
        if !bundle.companion_checks.filament_tab.is_empty() {
            println!("Companion Filament-Tab Checks:");
            for c in &bundle.companion_checks.filament_tab {
                println!("  - {c}");
            }
        }
    }

    ExitCode::SUCCESS
}

fn run_cost(args: &[String]) -> ExitCode {
    let json_output = args.iter().any(|a| a == "--json");
    let res = (|| -> Result<CostBreakdown, String> {
        let mut file = None;
        let mut req = PresetRequest::default();
        let mut power = PowerSettings::default();
        let (mut tariff, mut rate, mut slicer_path) = (None::<String>, None::<f64>, None::<PathBuf>);
        let num = |s: String, flag: &str| {
            s.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| format!("Invalid {flag} '{s}'"))
        };
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--json" => {}
                "--material" => req.material = parse_material(&next_arg(args, &mut i, "--material")?)?,
                "--lh" => req.layer_height = parse_lh(&next_arg(args, &mut i, "--lh")?)?,
                "--batch" => {
                    req.batch_qty = next_arg(args, &mut i, "--batch")?.parse().map_err(|e| format!("Invalid --batch: {e}"))?
                }
                "--price-per-kg" => req.price_per_kg_vnd = Some(num(next_arg(args, &mut i, "--price-per-kg")?, "--price-per-kg")?),
                "--watts" => power.printer_watts = num(next_arg(args, &mut i, "--watts")?, "--watts")?,
                "--vat" => power.vat_pct = num(next_arg(args, &mut i, "--vat")?, "--vat")?,
                "--rate" => rate = Some(num(next_arg(args, &mut i, "--rate")?, "--rate")?),
                "--tariff" => tariff = Some(next_arg(args, &mut i, "--tariff")?.to_lowercase()),
                "--slicer" => slicer_path = Some(PathBuf::from(next_arg(args, &mut i, "--slicer")?)),
                a if a.starts_with('-') => return Err(format!("Unknown cost option '{a}'")),
                a if file.is_none() => file = Some(PathBuf::from(a)),
                a => return Err(format!("Unexpected argument '{a}'")),
            }
            i += 1;
        }
        let file = file.ok_or("Usage: invora-studio cost <model.{3mf,stl,obj}> [OPTIONS]")?;
        power.tariff = match (tariff.as_deref(), rate) {
            (_, Some(r)) => EvnTariff::Custom(r), // --rate always wins
            (Some("tier1"), _) => EvnTariff::Tier1,
            (Some("tier2"), _) => EvnTariff::Tier2,
            (None | Some("tier3"), _) => EvnTariff::Tier3,
            (Some("tier4"), _) => EvnTariff::Tier4,
            (Some("tier5"), _) => EvnTariff::Tier5,
            (Some("commercial"), _) => EvnTariff::Commercial,
            (Some("custom"), None) => return Err("--tariff custom requires --rate <VND>".into()),
            (Some(t), _) => return Err(format!("Invalid --tariff '{t}'. Expected: tier1..tier5 | commercial | custom")),
        };

        let is_mesh = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl") || e.eq_ignore_ascii_case("obj"));
        if is_mesh {
            // shortcut: flat shell+infill fill factor and flow, no slicing; upgrade by slicing the mesh.
            const FILL: f64 = 0.35;
            const FLOW_MM3_S: f64 = 9.2;
            let vol: f64 = load_parts(&file)?.iter().map(|q| q.mesh.volume_mm3().abs()).sum();
            let g = vol * FILL / 1000.0 * req.material.density_g_cm3() * req.batch_qty as f64;
            let min = vol * FILL * req.batch_qty as f64 / FLOW_MM3_S / 60.0;
            let est = CostEstimate {
                material: req.material.display_name().into(),
                layer_height_mm: 0.2,
                batch_qty: req.batch_qty,
                part_g: g,
                support_g: 0.0,
                purge_g: 0.0,
                total_g: g,
                per_unit_g: g / req.batch_qty as f64,
                waste_pct: 0.0,
                extrusion_minutes: min,
                cfs_swap_minutes: 0.0,
                total_print_minutes: min,
                total_print_hours: min / 60.0,
                total_cost_vnd: 0.0,
                cost_per_unit_vnd: 0.0,
                warnings: vec!["Heuristic estimate for mesh input (no slice)".into()],
            };
            return Ok(compute_cost_breakdown(
                &est, req.material, req.price_per_kg_vnd, &PriceStore::load(), &CalibrationStore::load(), None, &power,
            ));
        }
        let analysis = analyze_3mf(&file, req.material.process_class(), 0.4, None)?;
        let bundle = generate_process_preset(&req, Some(&analysis), &discover_creality_env())?;
        let est = bundle.cost_estimate.clone().ok_or("no cost estimate produced")?;

        let mut metrics = None;
        if let Some(sb) = discover_slicer(slicer_path.as_deref()) {
            match slice_with_cli(&sb, &file, &bundle, 300) {
                Ok(m) => metrics = Some(m),
                Err(e) => eprintln!("[WARN] slicer failed, falling back: {e}"),
            }
        }
        let metrics = metrics.or_else(|| parse_3mf_slicer_metadata(&file));
        let b = compute_cost_breakdown(
            &est, req.material, req.price_per_kg_vnd, &PriceStore::load(), &CalibrationStore::load(), metrics.as_ref(), &power,
        );
        Ok(b)
    })();
    match res {
        Ok(b) if json_output => {
            println!("{}", serde_json::to_string_pretty(&json!({ "ok": true, "cost": b, "tariff_effective": EVN_TARIFF_EFFECTIVE })).unwrap_or_else(|_| "{}".into()));
            ExitCode::SUCCESS
        }
        Ok(b) => {
            println!("Source:    {:?} ({})", b.source, b.source_detail);
            println!("Filament:  {:.1} g -> {:.0} VND", b.filament_g, b.filament_vnd);
            println!(
                "Power:     {:.2} kWh ({:.0} W x {:.2} h @ {:.0} VND/kWh + {}% VAT) -> {:.0} VND",
                b.kwh, b.watts, b.print_hours, b.rate_vnd_per_kwh, b.vat_pct, b.power_vnd
            );
            println!("Total:     {:.0} VND ({:.0} VND/unit)", b.total_vnd, b.per_unit_vnd);
            println!("Tariff:    EVN {EVN_TARIFF_EFFECTIVE}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            emit_cli_error(&e, json_output);
            ExitCode::from(1)
        }
    }
}

fn run_analyze(args: &[String]) -> ExitCode {
    let json_output = args.iter().any(|a| a == "--json");
    let res = (|| -> Result<Value, String> {
        let file = args.iter().find(|a| !a.starts_with('-')).ok_or("Usage: invora-studio analyze <model.{3mf,stl,obj}> [--json]")?;
        let parts = load_parts(&PathBuf::from(file))?;
        let (lo, hi) = parts
            .iter()
            .filter_map(|q| q.mesh.bbox())
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
            .ok_or("model has no geometry")?;
        Ok(json!({
            "ok": true,
            "file": file,
            "parts": parts.len(),
            "triangles": parts.iter().map(|q| q.mesh.t.len()).sum::<usize>(),
            "bbox_mm": (hi - lo).to_array(),
            "volume_cm3": parts.iter().map(|q| q.mesh.volume_mm3()).sum::<f64>() / 1000.0,
            "watertight": parts.iter().all(|q| q.mesh.is_watertight()),
        }))
    })();
    match res {
        Ok(o) if json_output => println!("{}", serde_json::to_string_pretty(&o).unwrap_or_else(|_| "{}".into())),
        Ok(o) => {
            let b = &o["bbox_mm"];
            println!("File:       {}", o["file"].as_str().unwrap_or(""));
            println!("Parts:      {} | {} tris | watertight: {}", o["parts"], o["triangles"], o["watertight"]);
            println!("Dimensions: {:.1} x {:.1} x {:.1} mm | Vol: {:.2} cm^3", b[0].as_f64().unwrap_or(0.0), b[1].as_f64().unwrap_or(0.0), b[2].as_f64().unwrap_or(0.0), o["volume_cm3"].as_f64().unwrap_or(0.0));
        }
        Err(e) => {
            emit_cli_error(&e, json_output);
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}

fn run_split(args: &[String]) -> ExitCode {
    let json_output = args.iter().any(|a| a == "--json");
    let res = (|| -> Result<(PathBuf, usize, Vec<SplitReport>), String> {
        let mut file = None;
        let (mut z_mode, mut z, mut out) = (false, None, None);
        let mut p = SplitParams::default();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--json" => {}
                "--mode" => match next_arg(args, &mut i, "--mode")?.as_str() {
                    "auto" => z_mode = false,
                    "z" => z_mode = true,
                    m => return Err(format!("Invalid --mode '{m}'. Expected: auto | z")),
                },
                "--z" => z = Some(next_arg(args, &mut i, "--z")?.parse::<f32>().map_err(|e| format!("Invalid --z: {e}"))?),
                "--joint" => {
                    p.joint = match next_arg(args, &mut i, "--joint")?.as_str() {
                        "tapered" => JointKind::TaperedPeg,
                        "keyed" => JointKind::KeyedPeg,
                        "dovetail" => JointKind::Dovetail,
                        j => return Err(format!("Invalid --joint '{j}'. Expected: tapered | keyed | dovetail")),
                    }
                }
                "--clearance" => p.radial_clear = next_arg(args, &mut i, "--clearance")?.parse().map_err(|e| format!("Invalid --clearance: {e}"))?,
                "--arrange-plate" => p.arrange_plate = true,
                "--keep-assembled" => p.arrange_plate = false,
                "--out" => out = Some(PathBuf::from(next_arg(args, &mut i, "--out")?)),
                a if a.starts_with('-') => return Err(format!("Unknown split option '{a}'")),
                a => file = Some(PathBuf::from(a)),
            }
            i += 1;
        }
        let file = file.ok_or("Missing model path: split <model.{3mf,stl,obj}>")?;
        let parts = load_parts(&file)?;
        if z_mode || z.is_some() {
            let z = z.ok_or("--mode z requires --z <mm>")?;
            let (lo, hi) = parts
                .iter()
                .filter_map(|q| q.mesh.bbox())
                .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
                .ok_or("model has no geometry")?;
            let c = (lo + hi) / 2.0;
            p.mode = SplitMode::ManualPlane { origin: Vec3::new(c.x, c.y, lo.z + z), normal: Vec3::Z };
        }
        let (out_parts, reports) = split_parts(&parts, &p)?;
        let out = out.unwrap_or_else(|| file.with_file_name(format!("{}_split.3mf", file.file_stem().map_or("model".into(), |s| s.to_string_lossy()))));
        let refs: Vec<(&str, &Mesh)> = out_parts.iter().map(|q| (q.name.as_str(), &q.mesh)).collect();
        write_3mf(&out, &refs)?;
        Ok((out, out_parts.len(), reports))
    })();
    match res {
        Ok((out, n, reports)) => {
            if json_output {
                let reports: Vec<Value> = reports
                    .iter()
                    .map(|r| {
                        json!({
                            "plane_origin": r.plane_origin.to_array(),
                            "plane_normal": r.plane_normal.to_array(),
                            "cap_area_mm2": r.cap_area_mm2,
                            "joints": r.joints.len(),
                            "min_wall_ok": r.min_wall_ok,
                            "watertight_a": r.watertight_a,
                            "watertight_b": r.watertight_b,
                            "volume_error_pct": r.volume_error_pct,
                            "min_measured_wall_mm": r.min_measured_wall_mm,
                            "cap_gap_mm": r.cap_gap_mm,
                            "interlock_depth_mm": r.interlock_depth_mm,
                            "warnings": r.warnings,
                        })
                    })
                    .collect();
                let o = json!({ "ok": true, "out_path": out.display().to_string(), "parts": n, "reports": reports });
                println!("{}", serde_json::to_string_pretty(&o).unwrap_or_else(|_| "{}".to_string()));
            } else {
                println!("Wrote {} ({n} parts, {} split)", out.display(), reports.len());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            emit_cli_error(&e, json_output);
            ExitCode::from(1)
        }
    }
}

fn emit_cli_error(msg: &str, json_output: bool) {
    if json_output {
        let out = json!({
            "ok": false,
            "error": msg,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        eprintln!("[ERROR] {msg}");
    }
}

fn build_window_icon() -> eframe::egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    fn point_in_convex_quad(px: f32, py: f32, pts: [(f32, f32); 4]) -> bool {
        let mut pos = 0;
        let mut neg = 0;
        for i in 0..4 {
            let (x1, y1) = pts[i];
            let (x2, y2) = pts[(i + 1) % 4];
            let cross = (x2 - x1) * (py - y1) - (y2 - y1) * (px - x1);
            if cross > 0.0 {
                pos += 1;
            } else if cross < 0.0 {
                neg += 1;
            }
        }
        pos == 0 || neg == 0
    }

    fn dist_to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
        let vx = b.0 - a.0;
        let vy = b.1 - a.1;
        let wx = px - a.0;
        let wy = py - a.1;
        let len2 = vx * vx + vy * vy;
        let t = if len2 > 1e-6 {
            ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = px - (a.0 + t * vx);
        let dy = py - (a.1 + t * vy);
        (dx * dx + dy * dy).sqrt()
    }

    fn rounded_box_sdf(px: f32, py: f32, cx: f32, cy: f32, half: f32, radius: f32) -> f32 {
        let qx = (px - cx).abs() - (half - radius);
        let qy = (py - cy).abs() - (half - radius);
        let out = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        let inside = qx.max(qy).min(0.0);
        out + inside - radius
    }

    // Isometric cube vertices inside 64x64 canvas (centered around 32, 32)
    let cx = 32.0f32;
    let cy = 32.5f32;
    let r = 19.5f32;
    let dx = r * 0.866_025_4;
    let dy = r * 0.5;

    let top = (cx, cy - r);
    let right_up = (cx + dx, cy - dy);
    let right_dn = (cx + dx, cy + dy);
    let bottom = (cx, cy + r);
    let left_dn = (cx - dx, cy + dy);
    let left_up = (cx - dx, cy - dy);
    let center = (cx, cy);

    let top_face = [top, right_up, center, left_up];
    let left_face = [left_up, center, bottom, left_dn];
    let right_face = [center, right_up, right_dn, bottom];

    let edges = [
        (top, right_up),
        (right_up, right_dn),
        (right_dn, bottom),
        (bottom, left_dn),
        (left_dn, left_up),
        (left_up, top),
        (left_up, center),
        (right_up, center),
        (center, bottom),
    ];

    // 4x4 supersampling for crisp anti-aliased edges
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut acc_r = 0.0f32;
            let mut acc_g = 0.0f32;
            let mut acc_b = 0.0f32;
            let mut acc_a = 0.0f32;

            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f32 + (sx as f32 + 0.5) * 0.25;
                    let py = y as f32 + (sy as f32 + 0.5) * 0.25;

                    let sdf = rounded_box_sdf(px, py, 32.0, 32.0, 30.0, 13.0);
                    if sdf > 0.0 {
                        continue;
                    }

                    // Subtle obsidian vertical gradient background
                    let t = (py / SIZE as f32).clamp(0.0, 1.0);
                    let mut col = [
                        14.0 + 6.0 * (1.0 - t),
                        19.0 + 8.0 * (1.0 - t),
                        30.0 + 12.0 * (1.0 - t),
                        255.0,
                    ];

                    // Subtle crisp outer rim highlight
                    if sdf > -1.7 {
                        col = [45.0, 118.0, 168.0, 255.0];
                    }

                    // Isometric cube faces
                    if point_in_convex_quad(px, py, top_face) {
                        col = [56.0, 189.0, 248.0, 255.0]; // Cyan #38BDF8
                    } else if point_in_convex_quad(px, py, left_face) {
                        col = [16.0, 185.0, 129.0, 255.0]; // Emerald #10B981
                    } else if point_in_convex_quad(px, py, right_face) {
                        col = [22.0, 78.0, 116.0, 255.0]; // Deep steel cyan
                    }

                    // Crisp specular wireframe lines
                    let mut min_edge = f32::MAX;
                    for (a, b) in edges {
                        let d = dist_to_segment(px, py, a, b);
                        if d < min_edge {
                            min_edge = d;
                        }
                    }
                    if min_edge < 0.85 {
                        col = [226.0, 244.0, 255.0, 255.0];
                    }

                    acc_r += col[0];
                    acc_g += col[1];
                    acc_b += col[2];
                    acc_a += col[3];
                }
            }

            let idx = (y * SIZE + x) * 4;
            if acc_a > 0.0 {
                let samples = acc_a / 255.0;
                rgba[idx] = (acc_r / samples).clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = (acc_g / samples).clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = (acc_b / samples).clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = (acc_a / 16.0).clamp(0.0, 255.0) as u8;
            }
        }
    }

    eframe::egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "split") && !args.iter().any(|a| a == "-h" || a == "--help") {
        return run_split(&args[1..]);
    }
    let help = args.iter().any(|a| a == "-h" || a == "--help");
    if args.first().is_some_and(|a| a == "analyze") && !help {
        return run_analyze(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "preset") && !help {
        let cli_args: Vec<String> = std::iter::once("--cli".to_string()).chain(args[1..].iter().cloned()).collect();
        return match parse_args(&cli_args) {
            Ok(LaunchMode::Cli(opts)) => run_cli(opts),
            Err(e) => {
                eprintln!("[ERROR] {e}");
                ExitCode::from(2)
            }
            _ => ExitCode::from(2),
        };
    }
    if args.first().is_some_and(|a| a == "cost") && !args.iter().any(|a| a == "-h" || a == "--help") {
        return run_cost(&args[1..]);
    }
    match parse_args(&args) {
        Ok(LaunchMode::Help) => {
            print_help();
            ExitCode::SUCCESS
        }
        Ok(LaunchMode::Version) => {
            println!("invora-studio {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Ok(LaunchMode::Validate { path, json_output }) => run_validate(path, json_output),
        Ok(LaunchMode::Cli(opts)) => run_cli(opts),
        Ok(LaunchMode::Gui(initial_file)) => {
            detach_console_if_owned();
            let icon = build_window_icon();
            if let Err(e) = ui::run_gui(initial_file, icon, [1160.0, 780.0], [940.0, 640.0]) {
                report_gui_error(&e.to_string());
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("[ERROR] {e}");
            ExitCode::from(2)
        }
    }
}
