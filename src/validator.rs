use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

const EMBEDDED_SCHEMA_JSON: &str = include_str!("../assets/creality-schema-7.3.json");

const HEADER_METADATA_KEYS: &[&str] = &[
    "base_id",
    "from",
    "inherits",
    "is_custom_defined",
    "name",
    "print_settings_id",
    "setting_id",
    "type",
    "version",
    "compatible_printers",
];

const FALLBACK_VECTOR_KEYS: &[&str] = &[
    "bridge_speed",
    "compatible_printers",
    "default_acceleration",
    "enable_overhang_speed",
    "gap_infill_speed",
    "initial_layer_acceleration",
    "initial_layer_infill_speed",
    "initial_layer_line_width",
    "initial_layer_speed",
    "initial_layer_travel_acceleration",
    "inner_wall_acceleration",
    "inner_wall_line_width",
    "inner_wall_speed",
    "internal_bridge_speed",
    "internal_solid_infill_line_width",
    "internal_solid_infill_speed",
    "line_width",
    "notes",
    "outer_wall_acceleration",
    "outer_wall_line_width",
    "outer_wall_speed",
    "overhang_1_4_speed",
    "overhang_2_4_speed",
    "overhang_3_4_speed",
    "overhang_4_4_speed",
    "overhang_totally_speed",
    "post_process",
    "pre_start_fan_time",
    "print_extruder_id",
    "print_extruder_variant",
    "print_nozzle_variant",
    "small_perimeter_speed",
    "small_perimeter_threshold",
    "sparse_infill_acceleration",
    "sparse_infill_line_width",
    "sparse_infill_speed",
    "support_interface_speed",
    "support_line_width",
    "support_speed",
    "top_solid_infill_flow_ratio",
    "top_surface_acceleration",
    "top_surface_line_width",
    "top_surface_speed",
    "travel_acceleration",
    "travel_short_distance_acceleration",
    "travel_speed",
    "travel_speed_z",
    "vertical_shell_speed",
    "wiping_volumes_extruders",
];

const REQUIRED_SUPPORT_KEYS: &[&str] = &[
    "support_type",
    "support_style",
    "support_on_build_plate_only",
    "independent_support_layer_height",
    "tree_support_adaptive_layer_height",
    "support_threshold_angle",
    "support_critical_regions_only",
    "minimum_support_area",
    "support_remove_small_overhang",
    "support_top_z_distance",
    "support_bottom_z_distance",
    "support_xy_overrides_z",
    "support_object_xy_distance",
    "support_interface_pattern",
    "support_interface_top_layers",
    "support_interface_bottom_layers",
    "support_interface_spacing",
    "support_bottom_interface_spacing",
    "support_interface_speed",
    "support_interface_not_for_body",
    "support_base_pattern",
    "support_base_pattern_spacing",
    "support_speed",
    "support_line_width",
    "bridge_flow",
];

#[derive(Debug, Clone)]
pub struct CrealitySchema {
    pub schema_version: String,
    pub valid_keys: HashMap<String, String>,
    pub vector_keys: HashSet<String>,
    pub allowed_enums: HashMap<String, BTreeSet<String>>,
    pub forbidden_keys: HashMap<String, String>,
    pub forbidden_enum_values: HashMap<String, BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationResult {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

static SCHEMA_LOCK: OnceLock<CrealitySchema> = OnceLock::new();

pub fn schema() -> &'static CrealitySchema {
    SCHEMA_LOCK.get_or_init(load_embedded_schema)
}

fn load_embedded_schema() -> CrealitySchema {
    let raw_str = EMBEDDED_SCHEMA_JSON.trim_start_matches('\u{feff}');
    let raw: Value = serde_json::from_str(raw_str)
        .expect("embedded assets/creality-schema-7.3.json must be valid JSON");

    let schema_version = raw
        .get("schema_version")
        .and_then(|v| v.as_str())
        .unwrap_or("7.3.3")
        .to_string();

    let mut valid_keys: HashMap<String, String> = HashMap::new();
    if let Some(obj) = raw.get("valid_keys").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let t = if let Some(s) = v.as_str() {
                s.to_lowercase()
            } else if let Some(s) = v.get("type").and_then(|tv| tv.as_str()) {
                s.to_lowercase()
            } else {
                "scalar".to_string()
            };
            let norm_t = if matches!(t.as_str(), "vector" | "list" | "array") {
                "vector"
            } else {
                "scalar"
            };
            valid_keys.insert(k.clone(), norm_t.to_string());
        }
    }

    for &mk in HEADER_METADATA_KEYS {
        valid_keys
            .entry(mk.to_string())
            .or_insert_with(|| {
                if mk == "compatible_printers" {
                    "vector".to_string()
                } else {
                    "scalar".to_string()
                }
            });
    }
    valid_keys
        .entry("flush_multiplier".to_string())
        .or_insert_with(|| "scalar".to_string());

    let mut vector_keys: HashSet<String> = valid_keys
        .iter()
        .filter(|(_, t)| t.as_str() == "vector")
        .map(|(k, _)| k.clone())
        .collect();
    for &vk in FALLBACK_VECTOR_KEYS {
        if valid_keys.contains_key(vk) {
            vector_keys.insert(vk.to_string());
        }
    }

    let mut allowed_enums: HashMap<String, BTreeSet<String>> = HashMap::new();
    if let Some(obj) = raw.get("allowed_enums").and_then(|v| v.as_object()) {
        for (ek, ev) in obj {
            if let Some(arr) = ev.as_array() {
                let mut set = BTreeSet::new();
                for item in arr {
                    if let Some(s) = item.as_str() {
                        set.insert(s.to_string());
                    }
                }
                allowed_enums.insert(ek.clone(), set);
            }
        }
    }
    // Always enforce verified Creality Print 7.3 enum safety overrides
    allowed_enums.insert(
        "ironing_pattern".to_string(),
        ["zig-zag".to_string(), "concentric".to_string()]
            .into_iter()
            .collect(),
    );
    if let Some(sbp) = allowed_enums.get_mut("support_base_pattern") {
        sbp.insert("hollow".to_string());
    }

    let mut forbidden_keys: HashMap<String, String> = HashMap::new();
    if let Some(obj) = raw
        .get("forbidden_legacy_or_orca_keys")
        .and_then(|v| v.as_object())
    {
        for (fk, fv) in obj {
            if let Some(fobj) = fv.as_object() {
                let reason = fobj
                    .get("reason")
                    .and_then(|r| r.as_str())
                    .unwrap_or("Forbidden legacy/OrcaSlicer key in Creality Print 7.3.");
                let msg = match fobj.get("replacement").and_then(|r| r.as_str()) {
                    Some(rep) if !rep.is_empty() => format!("{reason} (replacement: '{rep}')"),
                    _ => reason.to_string(),
                };
                forbidden_keys.insert(fk.clone(), msg);
            } else if let Some(s) = fv.as_str() {
                forbidden_keys.insert(fk.clone(), s.to_string());
            }
        }
    }

    let mut forbidden_enum_values: HashMap<String, BTreeMap<String, String>> = HashMap::new();
    if let Some(obj) = raw.get("forbidden_enum_values").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(map) = v.as_object() {
                let mut inner = BTreeMap::new();
                for (bad, good) in map {
                    if let Some(gs) = good.as_str() {
                        inner.insert(bad.clone(), gs.to_string());
                    }
                }
                forbidden_enum_values.insert(k.clone(), inner);
            }
        }
    }

    CrealitySchema {
        schema_version,
        valid_keys,
        vector_keys,
        allowed_enums,
        forbidden_keys,
        forbidden_enum_values,
    }
}

fn value_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn get_scalar_str<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    match data.get(key)? {
        Value::String(s) => Some(s.as_str()),
        Value::Array(arr) => arr.first().and_then(|x| x.as_str()),
        _ => None,
    }
}

const PERCENT_KEYS: &[&str] = &[
    "min_bead_width",
    "min_feature_size",
    "sparse_infill_density",
    "scarf_joint_speed",
    "seam_gap",
    "ironing_flow",
    "tree_support_top_rate",
    "overhang_reverse_threshold",
    "infill_wall_overlap",
];

fn is_four_part_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

pub fn validate_preset(data: &Map<String, Value>) -> ValidationResult {
    let sch = schema();
    let mut errors: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    // Required header metadata keys
    for req in ["from", "inherits", "name", "print_settings_id", "version"] {
        match data.get(req) {
            Some(Value::String(s)) if !s.trim().is_empty() => {}
            _ => errors.push(format!("Missing or invalid required header key '{req}'.")),
        }
    }

    if let Some(from) = get_scalar_str(data, "from") {
        if from != "User" && from != "system" {
            errors.push(format!("'from' must be 'User' or 'system', got '{from}'."));
        }
    }
    if let Some(ver) = get_scalar_str(data, "version") {
        if !is_four_part_version(ver) {
            errors.push(format!(
                "'version' must be 4 dot-separated numeric parts (e.g. 26.11.25.20), got '{ver}'."
            ));
        }
    }
    if let Some(res) = get_scalar_str(data, "resolution") {
        if !res.parse::<f64>().is_ok_and(|r| (0.005..=0.05).contains(&r)) {
            errors.push(format!("'resolution' must be a number in [0.005, 0.05], got '{res}'."));
        }
    }
    for k in PERCENT_KEYS {
        if let Some(s) = get_scalar_str(data, k) {
            if s.trim_end_matches('%').parse::<f64>().is_err() {
                errors.push(format!("'{k}' must be a number or '<number>%', got '{s}'."));
            }
        }
    }
    if let Some(s) = get_scalar_str(data, "small_perimeter_speed") {
        if s.ends_with('%') && s.trim_end_matches('%').parse::<f64>().is_err() {
            errors.push(format!("'small_perimeter_speed' must be '<number>%', got '{s}'."));
        } else if !s.ends_with('%') && !s.parse::<f64>().is_ok_and(|n| n > 0.0) {
            errors.push(format!("'small_perimeter_speed' must be a positive number or '<number>%', got '{s}'."));
        }
    }

    for (k, v) in data {
        // 1. Forbidden legacy/Orca keys
        if let Some(reason) = sch.forbidden_keys.get(k) {
            errors.push(format!("Forbidden legacy/OrcaSlicer key '{k}': {reason}"));
            continue;
        }

        // 2. Reject unknown keys not in Creality Print 7.3 whitelist
        if !sch.valid_keys.contains_key(k) {
            errors.push(format!(
                "Unknown key '{k}' is not in the verified Creality Print 7.3 process schema."
            ));
            continue;
        }

        // 3. Enforce strings-only + exact scalar vs vector type
        if sch.vector_keys.contains(k) {
            let valid_vec = match v {
                Value::Array(arr) if !arr.is_empty() => arr.iter().all(|x| x.is_string()),
                _ => false,
            };
            if !valid_vec {
                errors.push(format!(
                    "Vector key '{k}' MUST be a non-empty list of strings (e.g. [\"100\"]), got {}: {v}",
                    value_type_name(v)
                ));
            }
        } else if !v.is_string() {
            errors.push(format!(
                "Scalar key '{k}' MUST be a JSON string (bare numbers/booleans are dropped by Creality Print 7.3), got {}: {v}",
                value_type_name(v)
            ));
        }

        // 4. Validate enum literals
        let scalar_val = match v {
            Value::String(s) => Some(s.as_str()),
            Value::Array(arr) => arr.first().and_then(|x| x.as_str()),
            _ => None,
        };
        if let (Some(allowed), Some(sv)) = (sch.allowed_enums.get(k), scalar_val) {
            if !allowed.contains(sv) {
                let extra_hint = if let Some(rep) = sch
                    .forbidden_enum_values
                    .get(k)
                    .and_then(|m| m.get(sv))
                {
                    format!(" (Creality Print 7.3 uses '{rep}', NOT '{sv}'!)")
                } else if k == "ironing_pattern" && sv == "rectilinear" {
                    " (Creality Print 7.3 uses 'zig-zag', NOT 'rectilinear'!)".to_string()
                } else if k == "seam_slope_type" && sv == "allwalls" {
                    " (Creality Print 7.3 uses 'all', NOT 'allwalls'!)".to_string()
                } else {
                    String::new()
                };
                let allowed_list: Vec<&str> = allowed.iter().map(|s| s.as_str()).collect();
                errors.push(format!(
                    "Invalid enum value for '{k}': '{sv}'{extra_hint}. Allowed: {:?}",
                    allowed_list
                ));
            }
        }
    }

    // 5. Surface quality & infill anti-pattern checks
    if get_scalar_str(data, "wall_generator") == Some("arachne")
        && get_scalar_str(data, "detect_thin_wall") == Some("1")
    {
        warnings.push(
            "'detect_thin_wall': '1' conflicts with 'wall_generator': 'arachne' (set 'detect_thin_wall' to '0')."
                .to_string(),
        );
    }

    if get_scalar_str(data, "sparse_infill_pattern") == Some("grid") {
        errors.push(
            "sparse_infill_pattern='grid' causes self-crossing nozzle collisions on bedslingers; use 'crosshatch', 'adaptivecubic', 'gyroid', or 'lightning'."
                .to_string(),
        );
    }

    if get_scalar_str(data, "precise_outer_wall") == Some("1") {
        if let Some(ws) = get_scalar_str(data, "wall_sequence") {
            if ws != "inner wall/outer wall" {
                warnings.push(format!(
                    "precise_outer_wall='1' is ignored by Creality Print unless wall_sequence='inner wall/outer wall' (got '{ws}')."
                ));
            }
        }
    }

    if get_scalar_str(data, "seam_slope_type") == Some("none")
        && data.contains_key("scarf_joint_speed")
    {
        warnings.push("scarf_joint_speed is ignored when seam_slope_type='none'.".to_string());
    }

    if let Some(sst) = get_scalar_str(data, "seam_slope_type") {
        if sst != "none" &&get_scalar_str(data, "wipe_before_external_loop") == Some("1") {
            warnings.push(
                "Scarf seam active with wipe_before_external_loop='1': creates a visible lip/scar at scarf start. Set wipe_before_external_loop='0'."
                    .to_string(),
            );
        }
    }

    if let Some(it) = get_scalar_str(data, "ironing_type") {
        if it != "no ironing" {
            let flow_raw = get_scalar_str(data, "ironing_flow").unwrap_or("10%");
            if let Ok(flow_f) = flow_raw.trim_end_matches('%').parse::<f64>() {
                if flow_f < 18.0 {
                    warnings.push(format!(
                        "ironing_flow='{flow_raw}' is too dry (<18%) and produces scuffed tracks; use 25-30% with 0.10-0.12 mm spacing and 50-60 mm/s."
                    ));
                }
            }
        }
    }

    // Overhang speed ceiling checks
    let ov_limits: [(&str, f64, bool); 5] = [
        ("overhang_1_4_speed", 50.0, false),
        ("overhang_2_4_speed", 30.0, false),
        ("overhang_3_4_speed", 10.0, true),
        ("overhang_4_4_speed", 10.0, false),
        ("overhang_totally_speed", 10.0, false),
    ];
    for (ov_key, max_spd, is_hard_error) in ov_limits {
        if let Some(val_s) = get_scalar_str(data, ov_key) {
            if !val_s.ends_with('%') {
                if let Ok(spd) = val_s.parse::<f64>() {
                    if spd > max_spd {
                        let msg = format!(
                            "{ov_key}={val_s} mm/s exceeds SPARKX i7 anti-curl ceiling ({max_spd:.0} mm/s)."
                        );
                        if is_hard_error {
                            errors.push(msg);
                        } else {
                            warnings.push(msg);
                        }
                    }
                }
            }
        }
    }

    // 6. Support breakaway anti-pattern checks
    if get_scalar_str(data, "enable_support") == Some("1") {
        let missing: Vec<&str> = REQUIRED_SUPPORT_KEYS
            .iter()
            .copied()
            .filter(|k| !data.contains_key(*k))
            .collect();
        if !missing.is_empty() {
            errors.push(format!(
                "enable_support='1' is missing mandatory Easy-Breakaway support keys: {:?}",
                missing
            ));
        }

        if let (Some(style), Some(ty)) = (
            get_scalar_str(data, "support_style"),
            get_scalar_str(data, "support_type"),
        ) {
            let want = match style {
                "organic" | "tree_slim" | "tree_hybrid" => Some("tree("),
                "snug" | "default" | "grid" => Some("normal("),
                _ => None,
            };
            if let Some(prefix) = want {
                if !ty.starts_with(prefix) {
                    errors.push(format!(
                        "support_style='{style}' requires support_type starting with '{prefix}', got '{ty}'."
                    ));
                }
            }
        }

        if get_scalar_str(data, "tree_support_adaptive_layer_height") != Some("0") {
            errors.push(
                "tree_support_adaptive_layer_height MUST be '0' when supports are enabled (stock '1' allows tree layers to drift and collapse Z air-gap)."
                    .to_string(),
            );
        }

        if get_scalar_str(data, "support_xy_overrides_z") == Some("xy_overrides_z") {
            errors.push(
                "support_xy_overrides_z='xy_overrides_z' collapses Z air-gap on curved overhangs and causes support welding; use 'z_overrides_xy'."
                    .to_string(),
            );
        }

        if get_scalar_str(data, "support_interface_top_layers") == Some("1") {
            warnings.push(
                "support_interface_top_layers='1' lacks peel-sheet strength and leaves stuck threads; use '2' or '3'."
                    .to_string(),
            );
        }

        let top_z_opt = get_scalar_str(data, "support_top_z_distance")
            .unwrap_or("0.22")
            .parse::<f64>()
            .ok();
        let sp_opt = get_scalar_str(data, "support_interface_spacing")
            .unwrap_or("0.38")
            .parse::<f64>()
            .ok();

        if let (Some(top_z_f), Some(sp_f)) = (top_z_opt, sp_opt) {
            if top_z_f == 0.0
                && (get_scalar_str(data, "flush_into_infill") == Some("1")
                    || get_scalar_str(data, "flush_into_support") == Some("1"))
            {
                errors.push(
                    "Dissimilar multi-material interface (support_top_z_distance='0') MUST NOT enable flush_into_infill='1' or flush_into_support='1' (causes PLA<->PETG meltzone contamination & delamination)."
                        .to_string(),
                );
            }
            if top_z_f > 0.0 && sp_f < 0.18 {
                errors.push(format!(
                    "Single-material support welding trap: support_top_z_distance={top_z_f}mm with dense support_interface_spacing={sp_f}mm (<0.18mm) welds supports to the part! Use 0.22-0.36mm spacing with 100% interface fan (0mm is ONLY for dissimilar PLA<->PETG interfaces)."
                ));
            }
        }

        if let Some(ang_s) = get_scalar_str(data, "support_threshold_angle") {
            if let Ok(ang) = ang_s.parse::<f64>() {
                if ang > 35.0 {
                    warnings.push(format!(
                        "support_threshold_angle={ang} deg is high and creates dense, filament-wasting support cocoons; prefer 28-30 deg."
                    ));
                }
            }
        }
    }

    if get_scalar_str(data, "print_sequence") == Some("by object")
        && get_scalar_str(data, "enable_prime_tower") == Some("1")
    {
        errors.push(
            "enable_prime_tower='1' cannot be combined with print_sequence='by object'.".to_string(),
        );
    }

    ValidationResult {
        valid: errors.is_empty(),
        errors,
        warnings,
    }
}

const FILAMENT_ARRAY_KEYS: &[&str] = &[
    "filament_settings_id",
    "nozzle_temperature",
    "nozzle_temperature_initial_layer",
    "textured_plate_temp_initial_layer",
    "fan_min_speed",
    "fan_max_speed",
    "overhang_fan_speed",
    "overhang_fan_threshold",
    "enable_overhang_bridge_fan",
    "slow_down_for_layer_cooling",
    "slow_down_layer_time",
    "slow_down_min_speed",
    "support_material_interface_fan_speed",
    "filament_max_volumetric_speed",
];

const FILAMENT_SCALAR_KEYS: &[&str] = &[
    "base_id",
    "from",
    "inherits",
    "is_custom_defined",
    "name",
    "setting_id",
    "filament_id",
    "type",
    "version",
];

pub fn validate_filament_preset(data: &Map<String, Value>) -> ValidationResult {
    let mut errors: Vec<String> = Vec::new();

    for req in ["name", "from", "inherits", "version"] {
        match data.get(req) {
            Some(Value::String(s)) if !s.trim().is_empty() => {}
            _ => errors.push(format!("Missing or invalid required header key '{req}'.")),
        }
    }
    if data.get("type").and_then(Value::as_str) != Some("filament") {
        errors.push("'type' must be 'filament'.".to_string());
    }
    if !matches!(data.get("from").and_then(Value::as_str), Some("User" | "system") | None) {
        errors.push("'from' must be 'User' or 'system'.".to_string());
    }
    if let Some(ver) = data.get("version").and_then(Value::as_str) {
        if !is_four_part_version(ver) {
            errors.push(format!("'version' must be 4 dot-separated numeric parts, got '{ver}'."));
        }
    }
    match data.get("compatible_printers") {
        Some(Value::Array(a)) if !a.is_empty() && a.iter().all(Value::is_string) => {}
        _ => errors.push("'compatible_printers' must be a non-empty list of strings.".to_string()),
    }

    for (k, v) in data {
        if k == "compatible_printers" {
            continue;
        }
        if FILAMENT_ARRAY_KEYS.contains(&k.as_str()) {
            let ok = matches!(v, Value::Array(a) if a.len() == 1 && a[0].is_string());
            if !ok {
                errors.push(format!("Filament key '{k}' MUST be a 1-element list of strings, got {v}"));
            }
        } else if FILAMENT_SCALAR_KEYS.contains(&k.as_str()) {
            if !v.is_string() {
                errors.push(format!("Filament key '{k}' MUST be a JSON string, got {v}"));
            }
        } else {
            errors.push(format!("Unknown key '{k}' is not in the Creality Print 7.3 filament allowlist."));
        }
    }
    let scalar = |k: &str| match data.get(k) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Array(a)) if a.len() == 1 => a[0].as_str().map(str::to_string),
        _ => None,
    };
    for (keys, lo, hi) in [
        (&["fan_min_speed", "fan_max_speed", "overhang_fan_speed", "support_material_interface_fan_speed"][..], 0.0, 100.0),
        (&["nozzle_temperature", "nozzle_temperature_initial_layer"][..], 150.0, 320.0),
    ] {
        for k in keys {
            if let Some(s) = scalar(k) {
                if !s.trim().parse::<f64>().is_ok_and(|n| (lo..=hi).contains(&n)) {
                    errors.push(format!("Filament key '{k}' must be a number in [{lo}, {hi}], got '{s}'."));
                }
            }
        }
    }
    for k in FILAMENT_ARRAY_KEYS {
        if *k != "filament_max_volumetric_speed" && !data.contains_key(*k) {
            errors.push(format!("Missing required filament key '{k}'."));
        }
    }

    ValidationResult {
        valid: errors.is_empty(),
        errors,
        warnings: vec![],
    }
}

pub fn validate_preset_json_str(json_str: &str) -> ValidationResult {
    let trimmed = json_str.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(map)) => validate_preset(&map),
        Ok(_) => ValidationResult {
            valid: false,
            errors: vec!["Top-level preset JSON must be a JSON object.".to_string()],
            warnings: vec![],
        },
        Err(e) => ValidationResult {
            valid: false,
            errors: vec![format!("Invalid JSON: {e}")],
            warnings: vec![],
        },
    }
}
