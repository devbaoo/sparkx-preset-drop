use crate::analyzer::{AnalysisReport, Archetype};
use crate::installer::{
    format_preset_json_pretty, resolve_filament_base_id, resolve_inherits, CrealityEnv,
};
use crate::validator::{schema, validate_preset, ValidationResult};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Material {
    EnderPla,
    Pla,
    PlaMatte,
    PlaSilk,
    Petg,
    Tpu,
    PlaPlus,
    PetgSilk,
    PetgMatte,
    HyperPla,
    Abs,
    Asa,
    PetgCf,
}

impl Material {
    /// Every material, shown as UI chips.
    pub const ALL: [Material; 13] = [
        Material::EnderPla,
        Material::Pla,
        Material::PlaPlus,
        Material::PlaMatte,
        Material::PlaSilk,
        Material::HyperPla,
        Material::Petg,
        Material::PetgSilk,
        Material::PetgMatte,
        Material::Tpu,
        Material::Abs,
        Material::Asa,
        Material::PetgCf,
    ];

    /// Canonical process material class for Creality Print 7.3 presets.
    pub fn process_class(self) -> &'static str {
        match self {
            Material::EnderPla | Material::Pla | Material::PlaPlus | Material::HyperPla => "PLA",
            Material::PlaMatte => "PLA-Matte",
            Material::PlaSilk => "PLA-Silk",
            // shortcut: ABS/ASA reuse PETG speeds/gaps, no enclosure-specific tuning; add a class when needed.
            Material::Petg
            | Material::PetgSilk
            | Material::PetgMatte
            | Material::PetgCf
            | Material::Abs
            | Material::Asa => "PETG",
            Material::Tpu => "TPU",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Material::EnderPla => "Ender-PLA",
            Material::Pla => "PLA / CR-PLA",
            Material::PlaMatte => "PLA-Matte",
            Material::PlaSilk => "PLA-Silk",
            Material::Petg => "PETG",
            Material::Tpu => "TPU",
            Material::PlaPlus => "PLA+",
            Material::PetgSilk => "PETG-Silk",
            Material::PetgMatte => "PETG-Matte",
            Material::HyperPla => "Hyper-PLA",
            Material::Abs => "ABS",
            Material::Asa => "ASA",
            Material::PetgCf => "PETG-CF",
        }
    }

    pub fn density_g_cm3(self) -> f64 {
        match self {
            Material::EnderPla | Material::Pla | Material::PlaPlus | Material::HyperPla => 1.24,
            Material::PlaMatte => 1.22,
            Material::PlaSilk => 1.24,
            Material::Petg | Material::PetgSilk | Material::PetgMatte => 1.27,
            Material::PetgCf => 1.30,
            Material::Tpu => 1.21,
            Material::Abs => 1.04,
            Material::Asa => 1.07,
        }
    }

    /// Parse a material name case/separator-insensitively (`"pla+"`, `"PETG_CF"`, `"cr-petg"`).
    pub fn from_str_lossy(s: &str) -> Option<Self> {
        let k = s.trim().to_lowercase().replace(['_', ' '], "-");
        Some(match k.as_str() {
            "ender-pla" | "enderpla" => Material::EnderPla,
            "pla" | "cr-pla" => Material::Pla,
            "pla-matte" | "matte" => Material::PlaMatte,
            "pla-silk" | "silk" => Material::PlaSilk,
            "petg" | "cr-petg" => Material::Petg,
            "tpu" | "cr-tpu" => Material::Tpu,
            "pla-plus" | "pla+" | "plaplus" => Material::PlaPlus,
            "petg-silk" | "petgsilk" => Material::PetgSilk,
            "petg-matte" | "petgmatte" => Material::PetgMatte,
            "hyper-pla" | "hyperpla" | "hyper" => Material::HyperPla,
            "abs" => Material::Abs,
            "asa" => Material::Asa,
            "petg-cf" | "petgcf" => Material::PetgCf,
            _ => return None,
        })
    }

    pub fn default_price_per_kg_vnd(self) -> f64 {
        match self {
            Material::Petg | Material::PetgSilk | Material::PetgMatte => 120_000.0,
            Material::Pla => 145_000.0,
            Material::PlaPlus | Material::EnderPla => 165_000.0,
            Material::PlaMatte => 195_000.0,
            Material::PlaSilk => 235_000.0,
            Material::HyperPla => 280_000.0,
            Material::Tpu => 380_000.0,
            Material::Abs => 210_000.0,
            Material::Asa => 310_000.0,
            Material::PetgCf => 390_000.0,
        }
    }
}
impl std::fmt::Display for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.display_name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerHeightChoice {
    Auto,
    Lh008,
    Lh012,
    Lh016,
    Lh020,
    Lh024,
    Lh028,
}

impl LayerHeightChoice {
    pub const ALL: [LayerHeightChoice; 7] = [
        LayerHeightChoice::Auto,
        LayerHeightChoice::Lh008,
        LayerHeightChoice::Lh012,
        LayerHeightChoice::Lh016,
        LayerHeightChoice::Lh020,
        LayerHeightChoice::Lh024,
        LayerHeightChoice::Lh028,
    ];

    pub fn as_mm_str(self) -> Option<&'static str> {
        match self {
            LayerHeightChoice::Auto => None,
            LayerHeightChoice::Lh008 => Some("0.08"),
            LayerHeightChoice::Lh012 => Some("0.12"),
            LayerHeightChoice::Lh016 => Some("0.16"),
            LayerHeightChoice::Lh020 => Some("0.20"),
            LayerHeightChoice::Lh024 => Some("0.24"),
            LayerHeightChoice::Lh028 => Some("0.28"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LayerHeightChoice::Auto => "Auto (from 3MF)",
            LayerHeightChoice::Lh008 => "0.08 mm (Ultra Fine)",
            LayerHeightChoice::Lh012 => "0.12 mm (Fine)",
            LayerHeightChoice::Lh016 => "0.16 mm (Balanced)",
            LayerHeightChoice::Lh020 => "0.20 mm (Standard)",
            LayerHeightChoice::Lh024 => "0.24 mm (Draft)",
            LayerHeightChoice::Lh028 => "0.28 mm (Extra Draft)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OrientationMode {
    Auto,
    FaceDown,
    FaceUp,
}

impl OrientationMode {
    pub const ALL: [OrientationMode; 3] = [
        OrientationMode::Auto,
        OrientationMode::FaceDown,
        OrientationMode::FaceUp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OrientationMode::Auto => "Auto",
            OrientationMode::FaceDown => "Face-Down (Textured PEI)",
            OrientationMode::FaceUp => "Face-Up (Sculpted / Ironable)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SupportModeOverride {
    Auto,
    Off,
    TreeOrganic,
    TreeSlim,
    TreeHybrid,
    NormalSnug,
}

impl SupportModeOverride {
    pub const ALL: [SupportModeOverride; 6] = [
        SupportModeOverride::Auto,
        SupportModeOverride::Off,
        SupportModeOverride::TreeOrganic,
        SupportModeOverride::TreeSlim,
        SupportModeOverride::TreeHybrid,
        SupportModeOverride::NormalSnug,
    ];

    pub fn as_str(self) -> Option<&'static str> {
        match self {
            SupportModeOverride::Auto => None,
            SupportModeOverride::Off => Some("off"),
            SupportModeOverride::TreeOrganic => Some("tree-organic"),
            SupportModeOverride::TreeSlim => Some("tree-slim"),
            SupportModeOverride::TreeHybrid => Some("tree-hybrid"),
            SupportModeOverride::NormalSnug => Some("normal-snug"),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SupportModeOverride::Auto => "Auto (from 3MF)",
            SupportModeOverride::Off => "Off (Support-Free)",
            SupportModeOverride::TreeOrganic => "Tree Organic",
            SupportModeOverride::TreeSlim => "Tree Slim",
            SupportModeOverride::TreeHybrid => "Tree Hybrid",
            SupportModeOverride::NormalSnug => "Normal Snug",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SupportInterfaceMaterial {
    Same,
    PetgForPla,
    PlaForPetg,
}

impl SupportInterfaceMaterial {
    pub const ALL: [SupportInterfaceMaterial; 3] = [
        SupportInterfaceMaterial::Same,
        SupportInterfaceMaterial::PetgForPla,
        SupportInterfaceMaterial::PlaForPetg,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SupportInterfaceMaterial::Same => "Same Material (Easy-Breakaway)",
            SupportInterfaceMaterial::PetgForPla => "PETG Interface for PLA (0mm Z-gap)",
            SupportInterfaceMaterial::PlaForPetg => "PLA Interface for PETG (0mm Z-gap)",
        }
    }

    pub fn opp_name(self) -> &'static str {
        match self {
            SupportInterfaceMaterial::Same => "same",
            SupportInterfaceMaterial::PetgForPla => "PETG",
            SupportInterfaceMaterial::PlaForPetg => "PLA",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BrimOverride {
    Auto,
    NoBrim,
    OuterOnly,
    AutoBrim,
    BrimEars,
    OuterAndInner,
}

impl BrimOverride {
    pub fn as_str(self) -> Option<&'static str> {
        match self {
            BrimOverride::Auto => None,
            BrimOverride::NoBrim => Some("no_brim"),
            BrimOverride::OuterOnly => Some("outer_only"),
            BrimOverride::AutoBrim => Some("auto_brim"),
            BrimOverride::BrimEars => Some("brim_ears"),
            BrimOverride::OuterAndInner => Some("outer_and_inner"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToggleOverride {
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetRequest {
    pub preset_name: Option<String>,
    pub printer: String,
    pub nozzle: String,
    pub material: Material,
    pub layer_height: LayerHeightChoice,
    pub archetype_override: Option<Archetype>,
    pub orientation_mode: OrientationMode,
    pub support_mode: SupportModeOverride,
    pub support_on_build_plate_only: Option<bool>,
    pub support_interface_material: SupportInterfaceMaterial,
    pub support_interface_filament_slot: Option<u8>,
    pub brim_override: BrimOverride,
    pub brim_width_mm: Option<f64>,
    pub color_mode_override: Option<String>,
    pub estimated_swaps_override: Option<u32>,
    pub part_height_override_mm: Option<f64>,
    pub light_colors: bool,
    pub ironing: ToggleOverride,
    pub scarf_seam: ToggleOverride,
    pub wall_loops_override: Option<u32>,
    pub infill_pattern_override: Option<String>,
    pub infill_density_override: Option<u32>,
    pub custom_overrides: BTreeMap<String, String>,
    pub batch_qty: u32,
    /// `None` -> `Material::default_price_per_kg_vnd`.
    pub price_per_kg_vnd: Option<f64>,
}

impl Default for PresetRequest {
    fn default() -> Self {
        Self {
            preset_name: None,
            printer: "SPARKX i7".to_string(),
            nozzle: "0.4".to_string(),
            material: Material::EnderPla,
            layer_height: LayerHeightChoice::Auto,
            archetype_override: None,
            orientation_mode: OrientationMode::Auto,
            support_mode: SupportModeOverride::Auto,
            support_on_build_plate_only: None,
            support_interface_material: SupportInterfaceMaterial::Same,
            support_interface_filament_slot: None,
            brim_override: BrimOverride::Auto,
            brim_width_mm: None,
            color_mode_override: None,
            estimated_swaps_override: None,
            part_height_override_mm: None,
            light_colors: false,
            ironing: ToggleOverride::Auto,
            scarf_seam: ToggleOverride::Auto,
            wall_loops_override: None,
            infill_pattern_override: None,
            infill_density_override: None,
            custom_overrides: BTreeMap::new(),
            batch_qty: 1,
            price_per_kg_vnd: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionChecks {
    pub filament_tab: Vec<String>,
    pub bed_and_plate: Vec<String>,
    pub cfs_and_multicolor: Vec<String>,
    pub post_print: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveSummary {
    pub preset_name: String,
    pub inherits: String,
    pub archetype: Archetype,
    pub material: Material,
    pub layer_height_mm: String,
    pub part_height_mm: f64,
    pub orientation_mode: String,
    pub support_mode: String,
    pub support_on_build_plate_only: bool,
    pub support_critical_regions_only: bool,
    pub brim_type: String,
    pub brim_width_mm: f64,
    pub iron_flat_top: bool,
    pub enable_scarf: bool,
    pub wall_loops: u32,
    pub wall_sequence: String,
    pub infill_pattern: String,
    pub infill_density_pct: u32,
    pub color_mode: String,
    pub estimated_swaps: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostEstimate {
    pub material: String,
    pub layer_height_mm: f64,
    pub batch_qty: u32,
    pub part_g: f64,
    pub support_g: f64,
    pub purge_g: f64,
    pub total_g: f64,
    pub per_unit_g: f64,
    pub waste_pct: f64,
    pub extrusion_minutes: f64,
    pub cfs_swap_minutes: f64,
    pub total_print_minutes: f64,
    pub total_print_hours: f64,
    pub total_cost_vnd: f64,
    pub cost_per_unit_vnd: f64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedPresetBundle {
    pub preset: Map<String, Value>,
    pub preset_json_pretty: String,
    pub effective: EffectiveSummary,
    pub validation: ValidationResult,
    pub warnings: Vec<String>,
    pub companion_checks: CompanionChecks,
    pub cost_estimate: Option<CostEstimate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionFilamentPreset {
    pub name: String,
    pub inherits: String,
    pub base_id: String,
    pub preset: Map<String, Value>,
    pub preset_json_pretty: String,
}

fn round_dec(v: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (v * f).round() / f
}

pub fn snap_layer_height(lh: f64) -> String {
    const CHOICES: [f64; 7] = [0.08, 0.10, 0.12, 0.16, 0.20, 0.24, 0.28];
    let mut best = CHOICES[0];
    let mut best_d = (lh - best).abs();
    for &c in &CHOICES[1..] {
        let d = (lh - c).abs();
        if d < best_d {
            best_d = d;
            best = c;
        }
    }
    format!("{best:.2}")
}

pub fn sanitize_preset_name_from_path(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let replaced: String = stem
        .chars()
        .map(|c| match c {
            '_' | '-' | '+' => ' ',
            _ => c,
        })
        .collect();
    let mut words = Vec::new();
    for w in replaced.split_whitespace() {
        if w.is_empty() {
            continue;
        }
        let all_upper = w.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
        if all_upper && w.len() <= 6 {
            words.push(w.to_string());
        } else {
            let mut chars = w.chars();
            if let Some(first) = chars.next() {
                let mut s = first.to_uppercase().to_string();
                s.push_str(chars.as_str());
                words.push(s);
            }
        }
    }
    let cleaned = words.join(" ");
    if cleaned.is_empty() {
        "INVORA Product".to_string()
    } else {
        cleaned
    }
}

fn lookup_support_z_gap(lh_float: f64, mat_class: &str) -> String {
    const PLA_TABLE: [(f64, f64); 7] = [
        (0.08, 0.12),
        (0.10, 0.14),
        (0.12, 0.16),
        (0.16, 0.20),
        (0.20, 0.24),
        (0.24, 0.28),
        (0.28, 0.32),
    ];
    let mut best_gap = PLA_TABLE[0].1;
    let mut best_d = (lh_float - PLA_TABLE[0].0).abs();
    for &(lh, g) in &PLA_TABLE[1..] {
        let d = (lh_float - lh).abs();
        if d < best_d {
            best_d = d;
            best_gap = g;
        }
    }
    let gap = match mat_class {
        "PLA-Matte" | "PLA-Silk" => best_gap + 0.02,
        "PETG" | "TPU" => best_gap + 0.04,
        _ => best_gap,
    };
    format!("{gap:.2}")
}

fn format_trim_f64(v: f64) -> String {
    let s = format!("{v:.1}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[allow(clippy::too_many_arguments)]
fn build_companion_checks(
    material: Material,
    archetype: Archetype,
    support_mode: &str,
    support_interface_material: SupportInterfaceMaterial,
    color_mode: &str,
    estimated_swaps: u32,
    orientation_mode: &str,
    part_height_mm: f64,
    ironing_enabled: bool,
    light_colors: bool,
) -> CompanionChecks {
    let mat_class = material.process_class();
    let mut filament_tab = Vec::new();

    if material == Material::EnderPla {
        filament_tab.push(
            "Ender-PLA Easy-Peel Tip: Click 'Install Companion Filament Preset' to install 'Ender-PLA Easy-Peel @SPARKX i7 0.4 nozzle' (100% support interface fan, 210°C nozzle, 60°C initial PEI bed)."
                .to_string(),
        );
    }

    match mat_class {
        "PLA" | "PLA-Matte" => {
            let pa = if mat_class == "PLA-Matte" {
                "0.038"
            } else {
                "0.032"
            };
            filament_tab.push(format!(
                "Filament Tab ({}): Set 'support_material_interface_fan_speed = 100%' and 'fan_max_speed = 100%' (Creality stock PLA defaults to 80% / -1, which causes support welding!).",
                material.display_name()
            ));
            filament_tab.push(format!(
                "Filament Tab ({}): Nozzle 205-215 C, Textured PEI Bed 55-60 C, verify Dynamic PA (~{pa}) & Flow Ratio.",
                material.display_name()
            ));
            if mat_class == "PLA-Matte" {
                filament_tab.push(
                    "Matte PLA note: Slightly more brittle & porous — grips supports tighter (preset already adds +0.02 mm Z-gap and wider 0.45 mm interface spacing)."
                        .to_string(),
                );
            }
        }
        "PLA-Silk" => {
            filament_tab.push(
                "Filament Tab (PLA-Silk): Cap Max Volumetric Speed to 8-11 mm^3/s, Nozzle 215-225 C, Bed 60 C, PA ~0.026."
                    .to_string(),
            );
            filament_tab.push(
                "Filament Tab (PLA-Silk): Run part fan at 60-80% on straight walls (shock-cooling dulls gloss) and 100% on overhangs & support interfaces."
                    .to_string(),
            );
        }
        "PETG" => {
            filament_tab.push(
                "Filament Tab (PETG): Set Nozzle 240-245 C (NOT stock 250 C), Bed 70-80 C, Part Fan 30-40% (boost 60-80% on overhangs/bridges only), PA ~0.06."
                    .to_string(),
            );
            filament_tab.push(
                "PETG Drying & CFS Watch: Dry PETG (<20% RH) before printing. On CFS Lite, verify purge macro does NOT override purge temp to 270 C (causes severe ooze/stringing)."
                    .to_string(),
            );
        }
        "TPU" => {
            filament_tab.push(
                "Filament Tab (TPU): Cap Max Volumetric Speed to 1.8-2.5 mm^3/s, Bed 40 C, PA ~0.34, dry thoroughly, and feed from external spool (NOT CFS Lite)."
                    .to_string(),
            );
        }
        _ => {}
    }

    let mut bed_and_plate = vec![
        "Build Plate: Wash Textured PEI with warm water + dish soap (not IPA alone) and confirm Plate Type = 'Textured PEI Plate' in Creality Print."
            .to_string(),
    ];
    if archetype == Archetype::CombThinTeeth {
        bed_and_plate.push(
            "Comb Orientation (MANDATORY): Print FLAT on XY build plate so teeth are 100% longitudinal perimeters (NEVER stand upright or on spine). Keep seam on spine/back."
                .to_string(),
        );
    }
    if archetype == Archetype::KeychainFlat && orientation_mode == "face-down" {
        bed_and_plate.push(
            "Face-Down Keychain Tip: Place artwork face-down on Textured PEI and set first-layer Filament Print Order to Light -> Dark (foreground text before dark background)."
                .to_string(),
        );
    }
    if part_height_mm >= 80.0 {
        bed_and_plate.push(format!(
            "Tall Bedslinger Stability ({part_height_mm:.1} mm): Align the part's longest footprint axis along the Y-axis (bed travel direction) to reduce tipping inertia."
        ));
    }
    if ironing_enabled {
        bed_and_plate.push(
            "Ironing Check: Verify topmost cosmetic face is truly flat and flow ratio is calibrated; preset uses zig-zag @ 55 mm/s, 26-28% flow, 0.12 mm spacing."
                .to_string(),
        );
    }

    let mut cfs_and_multicolor = Vec::new();
    if support_mode != "off" && support_interface_material != SupportInterfaceMaterial::Same {
        let opp = support_interface_material.opp_name();
        cfs_and_multicolor.push(format!(
            "CRITICAL PLA<->PETG FLUSH WARNING: Set {mat_class}<->{opp} Flushing Volume to 700-900 mm^3 in the Flushing Volumes matrix! Insufficient purge contaminates the meltzone and causes catastrophic brittle layer delamination at interface heights. Keep Support Base = Default ({mat_class}) and assign ONLY Support Interface to the {opp} slot."
        ));
    }
    if color_mode == "multicolor-cfs" || color_mode == "z-band" {
        cfs_and_multicolor.push(
            "CFS Flushing Matrix: Keep global flush multiplier ~0.70 for similar colors, but manually keep Dark -> Light transitions (e.g., Black -> White/Yellow) at 1.0-1.3 to prevent bleed."
                .to_string(),
        );
        if color_mode == "multicolor-cfs" {
            cfs_and_multicolor.push(format!(
                "CFS Waste Saver (Batching): Print 4-8 copies per plate! Purge overhead (~{estimated_swaps} swaps) is fixed per plate, cutting waste per unit by 75-87%."
            ));
            if light_colors {
                cfs_and_multicolor.push(
                    "Light-Color Protection: 'flush_into_infill' is disabled ('0') to prevent dark filament bleeding through white/pastel outer walls."
                        .to_string(),
                );
            }
        }
    }

    let mut post_print = Vec::new();
    if support_mode != "off" {
        post_print.push(
            "Support Removal: Let the part cool completely to room temperature before breaking away supports (warm PLA stretches and scars)."
                .to_string(),
        );
    }

    CompanionChecks {
        filament_tab,
        bed_and_plate,
        cfs_and_multicolor,
        post_print,
    }
}

fn lookup_effective_flow(mat_class: &str, layer_h: f64) -> f64 {
    let table: [(f64, f64); 7] = match mat_class {
        "PLA-Matte" => [
            (0.08, 2.9),
            (0.10, 3.7),
            (0.12, 4.5),
            (0.16, 6.5),
            (0.20, 8.5),
            (0.24, 9.8),
            (0.28, 10.8),
        ],
        "PLA-Silk" => [
            (0.08, 2.4),
            (0.10, 3.0),
            (0.12, 3.6),
            (0.16, 5.0),
            (0.20, 6.4),
            (0.24, 7.4),
            (0.28, 8.2),
        ],
        "PETG" => [
            (0.08, 2.4),
            (0.10, 3.1),
            (0.12, 3.8),
            (0.16, 5.3),
            (0.20, 6.8),
            (0.24, 7.8),
            (0.28, 8.6),
        ],
        "TPU" => [
            (0.08, 1.3),
            (0.10, 1.5),
            (0.12, 1.8),
            (0.16, 2.3),
            (0.20, 2.8),
            (0.24, 3.2),
            (0.28, 3.6),
        ],
        _ => [
            (0.08, 3.1),
            (0.10, 3.9),
            (0.12, 4.8),
            (0.16, 7.0),
            (0.20, 9.2),
            (0.24, 10.8),
            (0.28, 12.0),
        ],
    };
    let mut best = table[0].1;
    let mut best_d = (layer_h - table[0].0).abs();
    for &(lh, flow) in &table[1..] {
        let d = (layer_h - lh).abs();
        if d < best_d {
            best_d = d;
            best = flow;
        }
    }
    best
}

fn infill_pattern_factor(pat: &str) -> f64 {
    match pat {
        "lightning" => 0.35,
        "adaptivecubic" => 0.78,
        "crosshatch" => 1.00,
        "gyroid" => 1.02,
        "cubic" | "alignedrectilinear" => 1.00,
        "grid" => 1.05,
        _ => 1.00,
    }
}

/// Estimate filament mass (g), waste breakdown, print hours, and VND cost.
pub fn estimate_cost(
    analysis: &AnalysisReport,
    effective: &EffectiveSummary,
    batch_qty: u32,
    price_per_kg_vnd: f64,
) -> CostEstimate {
    let mat_class = effective.material.process_class();
    let density = effective.material.density_g_cm3();
    let lh = effective.layer_height_mm.parse::<f64>().unwrap_or(0.16);
    let batch = batch_qty.max(1);

    // Effective fill factor
    let walls = effective.wall_loops as f64;
    let infill = effective.infill_density_pct as f64 / 100.0;
    let pat_mult = infill_pattern_factor(&effective.infill_pattern);
    let shell_fraction = (0.14 * walls).clamp(0.20, 0.75);
    let eff_fill =
        round_dec((shell_fraction + (1.0 - shell_fraction) * (infill * pat_mult).clamp(0.0, 1.0)).clamp(0.20, 1.0), 3);

    // Support %
    let support_pct = if effective.support_mode == "off" || effective.support_mode == "none" {
        0.0
    } else {
        let footprint = analysis.footprint_area_mm2.max(1.0);
        let steep_ov = analysis.overhangs.true_overhang_55_65_mm2
            + analysis.overhangs.true_overhang_65_plus_mm2;
        let ov_ratio = (steep_ov / footprint).min(1.5);
        let base = match effective.support_mode.as_str() {
            "tree-slim" => 7.0,
            "tree-organic" => 10.0,
            "tree-hybrid" => 14.0,
            "normal-snug" => 16.0,
            _ => 10.0,
        };
        round_dec((base + ov_ratio * 12.0).clamp(4.0, 35.0), 1)
    };

    let solid_mass_g = analysis.volume_cm3 * density;
    let part_g = solid_mass_g * eff_fill * batch as f64;
    let support_g = part_g * support_pct / 100.0;
    let color_swaps = effective.estimated_swaps;
    let purge_g = color_swaps as f64 * 0.50;
    let total_g = part_g + support_g + purge_g;
    let waste_pct = if total_g > 0.0 {
        (support_g + purge_g) / total_g * 100.0
    } else {
        0.0
    };
    let total_cost_vnd = (total_g / 1000.0) * price_per_kg_vnd;

    let extruded_vol_mm3 = ((part_g + support_g) / density) * 1000.0;
    let eff_flow = lookup_effective_flow(mat_class, lh);
    let extrusion_minutes = (extruded_vol_mm3 / eff_flow) / 60.0;
    let cfs_swap_minutes = (color_swaps as f64 * 95.0) / 60.0;
    let total_print_minutes = 5.5 + extrusion_minutes + cfs_swap_minutes;

    let mut warnings = Vec::new();
    if color_swaps > 25 {
        warnings.push(format!(
            "HIGH SWAP TIME PENALTY: {color_swaps} CFS swaps add ~{:.1} min (~{:.2} hr)! Batch 4-8 copies per plate or split into press-fit bodies.",
            cfs_swap_minutes,
            cfs_swap_minutes / 60.0
        ));
    }
    if batch == 1 && purge_g > 0.0 && total_g > 0.0 && (purge_g / total_g) >= 0.35 {
        warnings.push(format!(
            "HIGH SINGLE-UNIT PURGE RATIO ({:.1}%): Increase batch qty to 4-6 to cut per-unit cost & waste sharply!",
            purge_g / total_g * 100.0
        ));
    }
    if lh <= 0.12 && total_print_minutes > 90.0 {
        warnings.push(format!(
            "{lh:.2}mm layer height drives estimated print time to ~{:.1} min; consider 0.16mm or 0.20mm unless micro-details strictly require {lh:.2}mm.",
            total_print_minutes
        ));
    }

    CostEstimate {
        material: effective.material.display_name().to_string(),
        layer_height_mm: lh,
        batch_qty: batch,
        part_g: round_dec(part_g, 2),
        support_g: round_dec(support_g, 2),
        purge_g: round_dec(purge_g, 2),
        total_g: round_dec(total_g, 2),
        per_unit_g: round_dec(total_g / batch as f64, 2),
        waste_pct: round_dec(waste_pct, 1),
        extrusion_minutes: round_dec(extrusion_minutes, 1),
        cfs_swap_minutes: round_dec(cfs_swap_minutes, 1),
        total_print_minutes: round_dec(total_print_minutes, 1),
        total_print_hours: round_dec(total_print_minutes / 60.0, 2),
        total_cost_vnd: round_dec(total_cost_vnd, 0),
        cost_per_unit_vnd: round_dec(total_cost_vnd / batch as f64, 0),
        warnings,
    }
}

/// Pick the support style (explicit override, else analyzer recommendation) plus human-readable reasons.
/// Tall (>= 80 mm) auto `tree-slim` becomes `tree-organic` only when broad overhangs hang over the model
/// and the mesh has no intricate detail; intricate figurines keep `tree-slim` with tall-stability tuning.
pub fn resolve_support_style(
    analysis: Option<&AnalysisReport>,
    part_height_mm: f64,
    support_override: SupportModeOverride,
) -> (String, Vec<String>) {
    let mut reasons = Vec::new();
    let mode = if let Some(s) = support_override.as_str() {
        s.to_string()
    } else if let Some(a) = analysis {
        match a.recommendations.support_mode.as_str() {
            "none" | "off" | "" => "off".to_string(),
            raw => raw.to_string(),
        }
    } else {
        "off".to_string()
    };
    if mode != "tree-slim" || part_height_mm < 80.0 {
        return (mode, reasons);
    }

    let auto = support_override == SupportModeOverride::Auto;
    match analysis {
        Some(a) if auto => {
            let intricate = a.triangle_count >= 100_000
                || a.thin_features.has_thin_teeth_or_fins
                || a.thin_features.estimated_min_feature_mm <= 3.0;
            if a.overhangs.overhangs_over_model_mm2 >= 500.0 && !intricate {
                reasons.push(format!(
                    "Tall bedslinger part ({part_height_mm:.1} mm >= 80 mm) with broad overhangs over the model: upgraded auto-support from 'tree-slim' to 'tree-organic' for Y-axis trunk stability."
                ));
                return ("tree-organic".to_string(), reasons);
            }
            reasons.push(format!(
                "Intricate tall part ({part_height_mm:.1} mm): kept 'tree-slim' to protect fine detail; added tall-support stability (thicker trunks, throttled travel accel, wider brim)."
            ));
        }
        _ => reasons.push(format!(
            "Bedslinger stability alert: 'tree-slim' on tall part ({part_height_mm:.1} mm) can wobble on Y-axis; consider 'tree-organic' for heavier overhangs."
        )),
    }
    (mode, reasons)
}

/// Generate a strictly validated SPARKX i7 Creality Print 7.3 Process Preset bundle.
pub fn generate_process_preset(
    req: &PresetRequest,
    analysis: Option<&AnalysisReport>,
    env: &CrealityEnv,
) -> Result<GeneratedPresetBundle, String> {
    let mat_class = req.material.process_class();

    // Reject same-material misuse of dissimilar interface mode
    match req.support_interface_material {
        SupportInterfaceMaterial::PlaForPetg if mat_class.starts_with("PLA") => {
            return Err("PLA support interface is the same material as PLA; choose PETG Interface for PLA.".to_string());
        }
        SupportInterfaceMaterial::PetgForPla if mat_class == "PETG" => {
            return Err("PETG support interface is the same material as PETG; choose PLA Interface for PETG.".to_string());
        }
        _ => {}
    }

    let mut warnings: Vec<String> = Vec::new();
    if let Some(a) = analysis {
        warnings.extend(a.recommendations.warnings.iter().cloned());
    }

    // 1. Archetype
    let archetype = req
        .archetype_override
        .or_else(|| analysis.map(|a| a.classification.archetype))
        .unwrap_or(Archetype::FigurineTrophy);

    // 2. Part height
    let part_height_mm = req
        .part_height_override_mm
        .or_else(|| analysis.map(|a| a.bbox_mm.z))
        .unwrap_or(20.0);

    // 3. Layer height
    let lh_str = if let Some(s) = req.layer_height.as_mm_str() {
        s.to_string()
    } else if let Some(a) = analysis {
        snap_layer_height(a.recommendations.layer_height)
    } else {
        match archetype {
            Archetype::FigurineTrophy | Archetype::FineDetail | Archetype::Charm3d => "0.12",
            Archetype::CombThinTeeth
            | Archetype::KeychainFlat
            | Archetype::MechanismClicker
            | Archetype::FunctionalCase => "0.16",
            Archetype::StructuralBracket => "0.20",
        }
        .to_string()
    };
    let lh_float = lh_str.parse::<f64>().unwrap_or(0.16);

    // 4. Color mode & swap count
    let color_mode = req
        .color_mode_override
        .clone()
        .or_else(|| analysis.map(|a| a.color_analysis.color_mode.clone()))
        .unwrap_or_else(|| "single".to_string());
    let estimated_swaps = req
        .estimated_swaps_override
        .or_else(|| analysis.map(|a| a.color_analysis.estimated_swaps))
        .unwrap_or(0);

    // 5. Orientation mode
    let orientation_mode = match req.orientation_mode {
        OrientationMode::FaceDown => "face-down",
        OrientationMode::FaceUp => "face-up",
        OrientationMode::Auto => {
            if archetype == Archetype::KeychainFlat {
                if req.ironing == ToggleOverride::On {
                    "face-up"
                } else if let Some(a) = analysis {
                    if a.color_analysis.recommend_face_down {
                        "face-down"
                    } else {
                        "face-up"
                    }
                } else {
                    "face-down"
                }
            } else {
                "face-up"
            }
        }
    }
    .to_string();

    // 6. Support mode, build-plate-only, critical-regions-only
    let (mut support_mode, support_reasons) =
        resolve_support_style(analysis, part_height_mm, req.support_mode);
    warnings.extend(support_reasons.iter().cloned());

    if archetype == Archetype::CombThinTeeth
        && req.support_mode == SupportModeOverride::Auto
        && support_mode != "off"
    {
        warnings.push(
            "Comb archetype detected: suppressing auto-support so comb teeth are never scarred. Print flat on XY build plate."
                .to_string(),
        );
        support_mode = "off".to_string();
    }

    let support_on_build_plate_only = if let Some(b) = req.support_on_build_plate_only {
        b
    } else if let Some(a) = analysis {
        a.recommendations.support_on_build_plate_only
    } else {
        true
    };

    let support_critical_regions_only = if let Some(a) = analysis {
        a.recommendations.support_critical_regions_only
    } else {
        matches!(support_mode.as_str(), "tree-organic" | "tree-slim")
    };

    // 7. Brim policy
    let (mut brim_type, mut brim_width) = if let Some(bt) = req.brim_override.as_str() {
        let bw = req
            .brim_width_mm
            .unwrap_or(if bt == "outer_only" { 5.0 } else if bt == "no_brim" { 0.0 } else { 4.0 });
        (bt.to_string(), bw)
    } else if let Some(a) = analysis {
        let bm = a.recommendations.brim_mode.as_str();
        let bw = a.recommendations.brim_width_mm;
        match bm {
            "strong" => (
                "outer_only".to_string(),
                req.brim_width_mm.unwrap_or_else(|| bw.max(6.0)),
            ),
            "outer" => (
                "outer_only".to_string(),
                req.brim_width_mm.unwrap_or_else(|| bw.max(4.0)),
            ),
            "auto" => (
                "auto_brim".to_string(),
                req.brim_width_mm.unwrap_or(if bw > 0.0 { bw } else { 4.0 }),
            ),
            _ => ("no_brim".to_string(), 0.0),
        }
    } else {
        ("no_brim".to_string(), req.brim_width_mm.unwrap_or(0.0))
    };

    // Tall tree-slim parts need a wide brim so the narrow trunks don't whip the part off the bed.
    if support_mode == "tree-slim"
        && part_height_mm >= 80.0
        && req.brim_override == BrimOverride::Auto
    {
        if brim_type == "no_brim" {
            brim_type = "outer_only".to_string();
        }
        brim_width = brim_width.max(5.0);
    }

    // 8. Safe Ironing Gate
    let iron_flat_top = match req.ironing {
        ToggleOverride::Off => false,
        ToggleOverride::On => {
            if matches!(mat_class, "PLA-Silk" | "TPU") {
                warnings.push(format!(
                    "Ironing disabled for {mat_class}: ironing turns Silk chalky/matte and drags TPU."
                ));
                false
            } else if archetype == Archetype::CombThinTeeth {
                warnings.push(
                    "Ironing disabled for 'comb-thin-teeth': ironing melts/distorts fine comb tooth tips."
                        .to_string(),
                );
                false
            } else {
                if matches!(
                    archetype,
                    Archetype::FigurineTrophy | Archetype::Charm3d | Archetype::FineDetail
                ) {
                    warnings.push(format!(
                        "Caution: Ironing requested on '{}'. Verify topmost surface is genuinely flat (curved tops produce stair-stepped ironing bands).",
                        archetype.as_str()
                    ));
                }
                true
            }
        }
        ToggleOverride::Auto => {
            if let Some(a) = analysis {
                a.recommendations.iron_flat_top
                    && matches!(mat_class, "PLA" | "PLA-Matte")
                    && matches!(archetype, Archetype::KeychainFlat | Archetype::FunctionalCase)
                    && orientation_mode == "face-up"
                    && !a.is_curved_top
                    && !a.is_stepped_top
            } else {
                false
            }
        }
    };

    // 9. Smart Scarf Seam Gate
    let enable_scarf = match req.scarf_seam {
        ToggleOverride::Off => false,
        ToggleOverride::On => {
            if archetype == Archetype::CombThinTeeth {
                warnings.push(
                    "Caution: scarf seam explicitly forced on 'comb-thin-teeth' — can smear narrow comb teeth."
                        .to_string(),
                );
            }
            mat_class != "TPU"
        }
        ToggleOverride::Auto => {
            if mat_class == "TPU"
                || matches!(
                    archetype,
                    Archetype::CombThinTeeth
                        | Archetype::KeychainFlat
                        | Archetype::FunctionalCase
                        | Archetype::StructuralBracket
                )
            {
                false
            } else if let Some(a) = analysis {
                a.recommendations.enable_scarf_seam && !a.thin_features.has_thin_teeth_or_fins
            } else {
                matches!(
                    archetype,
                    Archetype::FigurineTrophy
                        | Archetype::Charm3d
                        | Archetype::MechanismClicker
                        | Archetype::FineDetail
                )
            }
        }
    };

    // 10. Steep overhangs, thin features, mesh bloat, wall loops, infill
    let steep_overhang_mm2 = analysis
        .map(|a| a.overhangs.true_overhang_55_65_mm2 + a.overhangs.true_overhang_65_plus_mm2)
        .unwrap_or(0.0);
    let has_steep_overhangs = support_mode != "off" || steep_overhang_mm2 >= 100.0;
    let needs_small_perim = analysis
        .map(|a| a.thin_features.needs_small_perimeter_slowdown)
        .unwrap_or(false)
        || matches!(
            archetype,
            Archetype::CombThinTeeth
                | Archetype::KeychainFlat
                | Archetype::FineDetail
                | Archetype::Charm3d
        );
    if let Some(a) = analysis {
        if a.mesh_bloat {
            warnings.push(format!(
                "High-density mesh detected ({} triangles): 'enable_arc_fitting' locked ON to smooth arcs and prevent Klipper stutter.",
                a.triangle_count
            ));
        }
    }

    let (def_walls, def_pat, def_dens, def_seam) = match archetype {
        Archetype::FigurineTrophy => (
            3u32,
            if part_height_mm >= 65.0 {
                "lightning"
            } else {
                "adaptivecubic"
            },
            12u32,
            "back",
        ),
        Archetype::KeychainFlat => (3, "crosshatch", 15, "aligned"),
        Archetype::Charm3d => (3, "adaptivecubic", 12, "back"),
        Archetype::CombThinTeeth => (4, "crosshatch", 20, "back"),
        Archetype::FunctionalCase => (3, "crosshatch", 15, "aligned"),
        Archetype::MechanismClicker => (3, "crosshatch", 18, "back"),
        Archetype::StructuralBracket => (4, "crosshatch", 22, "aligned"),
        Archetype::FineDetail => (3, "adaptivecubic", 12, "back"),
    };

    let mut wall_loops = if let Some(w) = req.wall_loops_override {
        w
    } else if let Some(a) = analysis {
        let rec_w = a.thin_features.recommended_wall_loops;
        if matches!(
            archetype,
            Archetype::CombThinTeeth | Archetype::StructuralBracket
        ) {
            def_walls.max(rec_w)
        } else {
            rec_w
        }
    } else {
        def_walls
    };
    if mat_class == "TPU" && req.wall_loops_override.is_none() {
        wall_loops = wall_loops.max(4);
    }

    let infill_pattern = if let Some(ref p) = req.infill_pattern_override {
        p.clone()
    } else if mat_class == "TPU" {
        "gyroid".to_string()
    } else if let Some(a) = analysis {
        let p = a.recommendations.infill_pattern.as_str();
        if p == "grid" {
            def_pat.to_string()
        } else {
            p.to_string()
        }
    } else {
        def_pat.to_string()
    };

    let infill_density_pct = if let Some(d) = req.infill_density_override {
        d
    } else if let Some(a) = analysis {
        a.recommendations.infill_density_pct
    } else {
        def_dens
    };

    let wall_sequence = if wall_loops <= 2 || has_steep_overhangs {
        "inner wall/outer wall".to_string()
    } else if matches!(
        archetype,
        Archetype::FunctionalCase | Archetype::StructuralBracket | Archetype::MechanismClicker
    ) && !has_steep_overhangs
    {
        "outer wall/inner wall".to_string()
    } else if let Some(a) = analysis {
        let ws = a.recommendations.wall_sequence.as_str();
        if matches!(
            ws,
            "inner wall/outer wall" | "outer wall/inner wall" | "inner-outer-inner wall"
        ) {
            ws.to_string()
        } else {
            "inner-outer-inner wall".to_string()
        }
    } else {
        "inner-outer-inner wall".to_string()
    };

    if lh_float <= 0.12
        && matches!(
            archetype,
            Archetype::MechanismClicker
                | Archetype::FunctionalCase
                | Archetype::StructuralBracket
        )
    {
        warnings.push(format!(
            "Layer height {lh_str}mm selected for '{}': adds ~35-65% print time with minimal functional gain. Prefer 0.16mm or 0.20mm unless micro-details strictly require {lh_str}mm.",
            archetype.as_str()
        ));
    }

    let nozzle_f = req.nozzle.parse::<f64>().unwrap_or(0.4);
    let printer_label = format!("{} {} nozzle", req.printer, req.nozzle);
    let (inherits_name, base_id) = resolve_inherits(
        &lh_str,
        &req.printer,
        &req.nozzle,
        env.system_process_dir.as_deref(),
    );

    let short_name = req
        .preset_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| analysis.map(|a| sanitize_preset_name_from_path(Path::new(&a.file))))
        .unwrap_or_else(|| "INVORA Preset".to_string());
    let full_name = if short_name.contains(&format!("@{printer_label}")) {
        short_name
    } else {
        format!("{lh_str}mm {short_name} @{printer_label}")
    };

    let precise_outer = if wall_sequence == "inner wall/outer wall" {
        "1"
    } else {
        "0"
    };

    let elephant_foot = if archetype == Archetype::CombThinTeeth {
        "0.14"
    } else if archetype == Archetype::KeychainFlat && orientation_mode == "face-down" {
        "0.08"
    } else if matches!(
        archetype,
        Archetype::FunctionalCase | Archetype::MechanismClicker | Archetype::StructuralBracket
    ) {
        "0.13"
    } else {
        "0.10"
    };

    let is_aesthetic_or_fine = matches!(
        archetype,
        Archetype::FigurineTrophy
            | Archetype::Charm3d
            | Archetype::FineDetail
            | Archetype::CombThinTeeth
            | Archetype::KeychainFlat
    );
    let (ov1, ov2, ov3, ov4, ov_tot, bridge_spd, int_bridge_spd) = match mat_class {
        "PLA-Silk" => ("38", "22", "10", "10", "10", "22", "45"),
        "PETG" => ("38", "22", "10", "10", "10", "22", "40"),
        "TPU" => ("28", "18", "10", "10", "10", "16", "30"),
        _ if is_aesthetic_or_fine || lh_float <= 0.12 => ("35", "20", "10", "10", "10", "22", "45"),
        _ => ("45", "25", "10", "10", "10", "22", "50"),
    };

    let mut raw: BTreeMap<String, String> = BTreeMap::new();
    let mut put = |k: &str, v: &str| {
        raw.insert(k.to_string(), v.to_string());
    };

    put("base_id", &base_id);
    put("compatible_printers", &printer_label);
    put("from", "User");
    put("inherits", &inherits_name);
    put("is_custom_defined", "0");
    put("name", &full_name);
    put("print_settings_id", &full_name);
    put("type", "process");
    put("version", &env.preset_version);

    // Geometry & Wall Precision
    put("wall_generator", "arachne");
    put("detect_thin_wall", "0");
    if !support_reasons.is_empty() {
        put("notes", &support_reasons.join(" "));
    }
    if analysis.is_some_and(|a| a.mesh_bloat) {
        put("resolution", "0.012");
    }
    put(
        "min_bead_width",
        if matches!(
            archetype,
            Archetype::CombThinTeeth | Archetype::FineDetail | Archetype::KeychainFlat
        ) {
            "75%"
        } else {
            "80%"
        },
    );
    put("min_feature_size", "25%");
    put("filter_out_gap_fill", "0");
    put("wall_loops", &wall_loops.to_string());
    put("wall_sequence", &wall_sequence);
    put("precise_outer_wall", precise_outer);
    put("ensure_vertical_shell_thickness", "ensure_moderate");
    put("enable_arc_fitting", "1");
    put("elefant_foot_compensation", elephant_foot);
    put("reduce_crossing_wall", "1");
    put(
        "max_travel_detour_distance",
        if archetype == Archetype::CombThinTeeth || mat_class == "PETG" {
            "45"
        } else {
            "30"
        },
    );

    // Surface & Seam Quality
    put("seam_position", def_seam);
    put("seam_gap", if mat_class == "PETG" { "10%" } else { "8%" });
    put("wipe_on_loops", "1");
    put(
        "wipe_before_external_loop",
        if enable_scarf { "0" } else { "1" },
    );
    put("role_based_wipe_speed", "1");
    put("staggered_inner_seams", "1");
    put("only_one_wall_top", "1");
    put(
        "only_one_wall_first_layer",
        if archetype == Archetype::KeychainFlat && orientation_mode == "face-down" {
            "1"
        } else {
            "0"
        },
    );
    put("small_area_infill_flow_compensation", "1");
    put("top_surface_pattern", "monotonicline");
    put("bottom_surface_pattern", "monotonic");
    put(
        "top_surface_line_width",
        if nozzle_f <= 0.25 {
            "0.20"
        } else if matches!(
            archetype,
            Archetype::CombThinTeeth | Archetype::KeychainFlat | Archetype::FineDetail
        ) {
            "0.36"
        } else {
            "0.38"
        },
    );
    put("top_solid_infill_flow_ratio", "0.98");
    put("ironing_type", "no ironing");

    // Infill
    put("sparse_infill_pattern", &infill_pattern);
    put("sparse_infill_density", &format!("{infill_density_pct}%"));

    // Small Perimeter Slowdown
    put(
        "small_perimeter_speed",
        if needs_small_perim || matches!(mat_class, "PLA-Silk" | "PETG" | "TPU") {
            "30"
        } else {
            "38"
        },
    );
    put(
        "small_perimeter_threshold",
        if needs_small_perim { "10" } else { "6.5" },
    );

    // Anti-Curl Overhang & Bridge Bundle
    put("enable_overhang_speed", "1");
    put("slowdown_for_curled_perimeters", "1");
    put("overhang_reverse", "1");
    put("overhang_reverse_internal_only", "0");
    put("overhang_reverse_threshold", "50%");
    put(
        "extra_perimeters_on_overhangs",
        if archetype == Archetype::CombThinTeeth {
            "0"
        } else {
            "1"
        },
    );
    put("overhang_1_4_speed", ov1);
    put("overhang_2_4_speed", ov2);
    put("overhang_3_4_speed", ov3);
    put("overhang_4_4_speed", ov4);
    put("overhang_totally_speed", ov_tot);
    put("bridge_speed", bridge_spd);
    if is_aesthetic_or_fine {
        put("bridge_flow", "0.95");
        put("thick_bridges", "0");
    }
    put("internal_bridge_speed", int_bridge_spd);

    // Bedslinger Height Speed Limit
    put(
        "speed_limit_to_height_enable",
        if part_height_mm >= 80.0 { "1" } else { "0" },
    );

    if archetype == Archetype::MechanismClicker {
        put("xy_hole_compensation", "0.04");
    }

    // Wider outer wall line width on fine 0.08-0.12mm sculptural prints (+10% overhang step-over overlap -> sharper undersides!)
    if lh_float <= 0.12
        && nozzle_f >= 0.35
        && matches!(
            archetype,
            Archetype::FigurineTrophy | Archetype::Charm3d | Archetype::FineDetail
        )
    {
        put("outer_wall_line_width", "0.45");
    }

    // Shell thickness sanity
    let is_thin_flat = part_height_mm <= 5.5
        || matches!(
            archetype,
            Archetype::KeychainFlat | Archetype::CombThinTeeth
        );
    let (min_top_layers, top_thick, min_bot_layers, bot_thick) = if iron_flat_top {
        (
            ((0.88 / lh_float).ceil() as u32).max(if lh_float <= 0.16 { 5 } else { 4 }),
            "0.9",
            ((0.64 / lh_float).ceil() as u32).max(3),
            "0.64",
        )
    } else if is_thin_flat {
        (
            ((0.64 / lh_float).ceil() as u32).max(3),
            "0.64",
            ((0.60 / lh_float).ceil() as u32).max(3),
            "0.6",
        )
    } else {
        (
            ((0.84 / lh_float).ceil() as u32).max(4),
            "0.85",
            ((0.68 / lh_float).ceil() as u32).max(3),
            "0.68",
        )
    };
    put("top_shell_layers", &min_top_layers.to_string());
    put("top_shell_thickness", top_thick);
    put("bottom_shell_layers", &min_bot_layers.to_string());
    put("bottom_shell_thickness", bot_thick);

    // Safe Ironing
    if iron_flat_top {
        put("ironing_type", "topmost");
        put("ironing_pattern", "zig-zag");
        put("ironing_speed", "55");
        put(
            "ironing_flow",
            if mat_class == "PLA-Matte" {
                "28%"
            } else {
                "26%"
            },
        );
        put("ironing_spacing", "0.12");
    }

    // Smart Scarf Seam
    if enable_scarf {
        let functional = matches!(
            archetype,
            Archetype::FunctionalCase | Archetype::StructuralBracket | Archetype::MechanismClicker
        );
        put("seam_slope_type", if functional { "all" } else { "external" });
        put("seam_slope_conditional", "1");
        put("seam_slope_min_length", "15");
        put("seam_slope_steps", "10");
        put("seam_slope_start_height", "15%");
        put("seam_slope_inner_walls", "1");
        put("scarf_angle_threshold", "155");
        put("scarf_joint_speed", "50%");
        put("scarf_joint_flow_ratio", "0.98");
        put("scarf_overhang_threshold", "40%");
        put("wipe_before_external_loop", "0");
    } else {
        put("seam_slope_type", "none");
    }

    // Bedslinger-Tuned Speeds, Accelerations & Jerk
    let is_face_down_kc = archetype == Archetype::KeychainFlat && orientation_mode == "face-down";
    let (
        outer_spd,
        top_spd,
        inner_spd,
        infill_spd,
        outer_acc,
        top_acc,
        inner_acc,
        def_acc,
        outer_jerk,
        top_jerk,
        init_spd,
        init_inf_spd,
    ) = match mat_class {
        "PLA" | "PLA-Matte" => {
            if archetype == Archetype::FineDetail
                || (archetype == Archetype::FigurineTrophy && lh_float <= 0.12)
            {
                (
                    "60",
                    "55",
                    "140",
                    "175",
                    "1500",
                    "1500",
                    "3000",
                    "3500",
                    "4",
                    "5",
                    if is_face_down_kc { "22" } else { "40" },
                    if is_face_down_kc { "28" } else { "65" },
                )
            } else if matches!(
                archetype,
                Archetype::FigurineTrophy
                    | Archetype::Charm3d
                    | Archetype::CombThinTeeth
                    | Archetype::KeychainFlat
            ) {
                (
                    "65",
                    "60",
                    "155",
                    "185",
                    "1500",
                    "1500",
                    "3200",
                    "3800",
                    "4",
                    "5",
                    if is_face_down_kc { "22" } else { "40" },
                    if is_face_down_kc { "28" } else { "65" },
                )
            } else {
                (
                    "75",
                    "70",
                    "175",
                    "200",
                    "2000",
                    "2000",
                    "3800",
                    "4500",
                    "5",
                    "6",
                    if is_face_down_kc { "22" } else { "40" },
                    if is_face_down_kc { "28" } else { "65" },
                )
            }
        }
        "PLA-Silk" => (
            "45",
            "50",
            "75",
            "120",
            "1500",
            "1500",
            "2500",
            "3200",
            "4",
            "5",
            if is_face_down_kc { "22" } else { "30" },
            if is_face_down_kc { "28" } else { "50" },
        ),
        "PETG" => (
            if is_aesthetic_or_fine { "60" } else { "70" },
            "55",
            "115",
            "135",
            "1500",
            "1500",
            "2800",
            "3500",
            "4",
            "5",
            if is_face_down_kc { "22" } else { "30" },
            if is_face_down_kc { "28" } else { "45" },
        ),
        _ => (
            "35", "35", "45", "50", "1500", "1500", "2000", "2500", "4", "5", "20", "25",
        ),
    };

    // Tall bedslinger Y-axis anti-whip throttling (>= 120mm / >= 160mm prevents tall tree supports from snapping!)
    let mut inner_acc_val = inner_acc.parse::<u32>().unwrap_or(3000);
    let mut def_acc_val = def_acc.parse::<u32>().unwrap_or(3500);
    if part_height_mm >= 160.0 {
        inner_acc_val = inner_acc_val.min(1800);
        def_acc_val = def_acc_val.min(2000);
        put("travel_speed", "200");
        put("travel_acceleration", "2200");
        put("travel_jerk", "5");
        put("sparse_infill_acceleration", "2000");
        warnings.push(format!(
            "Tall bedslinger anti-snap mode ({part_height_mm:.1} mm >= 160 mm): throttled travel (200 mm/s, 2200 mm/s^2, jerk 5) and reinforced lower tree trunks to prevent Y-axis whip breakage."
        ));
    } else if part_height_mm >= 120.0 {
        inner_acc_val = inner_acc_val.min(2200);
        def_acc_val = def_acc_val.min(2500);
        put("travel_speed", "240");
        put("travel_acceleration", "2800");
        put("travel_jerk", "6");
        put("sparse_infill_acceleration", "2400");
        warnings.push(format!(
            "Tall bedslinger stabilization ({part_height_mm:.1} mm >= 120 mm): capped travel accel (2800 mm/s^2) and enabled auto double-wall lower tree trunks."
        ));
    }
    let inner_acc_str = inner_acc_val.to_string();
    let def_acc_str = def_acc_val.to_string();

    put("initial_layer_speed", init_spd);
    put("initial_layer_infill_speed", init_inf_spd);
    put("outer_wall_speed", outer_spd);
    put("inner_wall_speed", inner_spd);
    put("sparse_infill_speed", infill_spd);
    put("top_surface_speed", top_spd);
    put("outer_wall_acceleration", outer_acc);
    put("inner_wall_acceleration", &inner_acc_str);
    put("top_surface_acceleration", top_acc);
    put("default_acceleration", &def_acc_str);
    put("outer_wall_jerk", outer_jerk);
    put("top_surface_jerk", top_jerk);

    if is_face_down_kc {
        put("initial_layer_print_height", "0.18");
    }

    // Brim policy
    put("brim_type", &brim_type);
    if matches!(
        brim_type.as_str(),
        "outer_only" | "outer_and_inner" | "brim_ears" | "auto_brim"
    ) && brim_width > 0.0
    {
        put("brim_width", &format_trim_f64(brim_width));
        put("brim_object_gap", "0.15");
    }

    // Priority #2 — Easy-Breakaway Supports
    let sup_iface = req.support_interface_material;
    if support_mode == "off" {
        put("enable_support", "0");
    } else {
        let (sup_type, sup_style) = match support_mode.as_str() {
            "tree-organic" => ("tree(auto)", "organic"),
            "tree-slim" => ("tree(auto)", "tree_slim"),
            "tree-hybrid" => ("tree(auto)", "tree_hybrid"),
            "normal-snug" => ("normal(auto)", "snug"),
            _ => ("tree(auto)", "organic"),
        };

        let is_multi_mat_interface = sup_iface != SupportInterfaceMaterial::Same;
        let is_flat_ceiling = matches!(sup_style, "snug" | "tree_hybrid");
        let on_plate_only = if support_on_build_plate_only { "1" } else { "0" };

        let steep_underside_mm2 = analysis
            .map(|a| a.overhangs.true_overhang_55_65_mm2 + a.overhangs.true_overhang_65_plus_mm2)
            .unwrap_or(0.0);
        let broad_sculpt_undersides = matches!(
            archetype,
            Archetype::FigurineTrophy | Archetype::Charm3d | Archetype::FineDetail
        ) && steep_underside_mm2 >= 500.0;
        let crit_only = if broad_sculpt_undersides {
            "0"
        } else if support_critical_regions_only {
            "1"
        } else {
            "0"
        };
        let sup_threshold_angle = if broad_sculpt_undersides { "34" } else { "30" };

        let (sup_line_w, sup_spd) = if part_height_mm >= 160.0 {
            (
                format!("{:.2}", round_dec(nozzle_f * 0.95, 2).max(0.20)),
                "65",
            )
        } else if part_height_mm >= 120.0 {
            (
                format!("{:.2}", round_dec(nozzle_f * 0.90, 2).max(0.20)),
                "80",
            )
        } else {
            (
                format!("{:.2}", round_dec(nozzle_f * 0.75, 2).max(0.18)),
                if part_height_mm >= 80.0
                    || matches!(mat_class, "PLA-Matte" | "PLA-Silk" | "PETG" | "TPU")
                {
                    "95"
                } else {
                    "105"
                },
            )
        };

        let xy_dist = if matches!(mat_class, "PLA-Matte" | "PLA-Silk" | "PETG" | "TPU") {
            "0.45"
        } else {
            "0.40"
        };
        let b_flow = if is_aesthetic_or_fine { "0.95" } else { "0.92" };

        let (top_z, bot_z, iface_layers_top, iface_layers_bot, iface_spacing, bot_iface_spacing, iface_spd, iface_pattern) =
            if is_multi_mat_interface {
                warnings.push(format!(
                    "CRITICAL PLA<->PETG INTERFACE WARNING ({mat_class} + {} interface): You MUST set {mat_class}<->{} Flushing Volume to 700-900 mm^3 in Creality Print's Flushing Volumes matrix! Insufficient purge causes catastrophic brittle layer delamination across the part at support-interface heights.",
                    sup_iface.opp_name(),
                    sup_iface.opp_name()
                ));
                if let Some(slot) = req.support_interface_filament_slot {
                    put("support_filament", "0");
                    put("support_interface_filament", &slot.to_string());
                }
                (
                    "0".to_string(),
                    "0".to_string(),
                    "2",
                    if on_plate_only == "1" { "0" } else { "2" },
                    "0",
                    "0",
                    "25",
                    "rectilinear",
                )
            } else {
                let tz = lookup_support_z_gap(lh_float, mat_class);
                let bz = if on_plate_only == "1" {
                    tz.clone()
                } else {
                    format!("{:.2}", tz.parse::<f64>().unwrap_or(0.20) + 0.02)
                };
                let (sp, bsp, spd) =
                    if matches!(mat_class, "PLA-Matte" | "PLA-Silk" | "PETG" | "TPU") {
                        (
                            if lh_float <= 0.12 { "0.32" } else { "0.36" },
                            "0.45",
                            "35",
                        )
                    } else {
                        (
                            if lh_float <= 0.12 {
                                "0.22"
                            } else if is_flat_ceiling {
                                "0.24"
                            } else {
                                "0.26"
                            },
                            "0.38",
                            if lh_float <= 0.12 || is_aesthetic_or_fine {
                                "35"
                            } else {
                                "40"
                            },
                        )
                    };
                (
                    tz,
                    bz,
                    "3",
                    if on_plate_only == "1" { "0" } else { "2" },
                    sp,
                    bsp,
                    spd,
                    "rectilinear",
                )
            };

        put("enable_support", "1");
        put("support_type", sup_type);
        put("support_style", sup_style);
        put("support_on_build_plate_only", on_plate_only);
        put("independent_support_layer_height", "1");
        put("tree_support_adaptive_layer_height", "0");
        put("support_threshold_angle", sup_threshold_angle);
        put("support_critical_regions_only", crit_only);
        put("minimum_support_area", "2");
        put("support_remove_small_overhang", "1");
        put("support_top_z_distance", &top_z);
        put("support_bottom_z_distance", &bot_z);
        put("support_xy_overrides_z", "z_overrides_xy");
        put("support_object_xy_distance", xy_dist);
        put("support_interface_pattern", iface_pattern);
        put("support_interface_top_layers", iface_layers_top);
        put("support_interface_bottom_layers", iface_layers_bot);
        put("support_interface_spacing", iface_spacing);
        put("support_bottom_interface_spacing", bot_iface_spacing);
        put("support_interface_speed", iface_spd);
        put("support_interface_not_for_body", "1");
        put("support_base_pattern", "hollow");
        put("support_base_pattern_spacing", "2.5");
        put("support_speed", sup_spd);
        put("support_line_width", &sup_line_w);
        put("bridge_flow", b_flow);

        if sup_type == "tree(auto)" {
            let (tree_walls, double_wall_dia, branch_dia, branch_dia_org, branch_dia_ang, tree_brim) =
                if part_height_mm >= 160.0 {
                    ("0", "2.2", "4.2", "3.8", "7", "8")
                } else if part_height_mm >= 120.0 {
                    ("0", "2.8", "3.5", "3.2", "6", "7")
                } else if part_height_mm >= 80.0 {
                    ("1", "3.5", "3.0", "2.5", "5", "6")
                } else {
                    ("1", "4.0", "2.0", "2.0", "5", "5")
                };
            put("tree_support_wall_count", tree_walls);
            put("tree_support_branch_diameter_double_wall", double_wall_dia);
            put("tree_support_tip_diameter", "0.8");
            put("tree_support_top_rate", "25%");
            put("tree_support_branch_diameter", branch_dia);
            put("tree_support_branch_angle", "45");
            put("tree_support_branch_distance", "4.0");
            put("tree_support_branch_diameter_organic", branch_dia_org);
            put("tree_support_branch_angle_organic", "40");
            put("tree_support_branch_distance_organic", "3.0");
            put("tree_support_branch_diameter_angle", branch_dia_ang);
            put("tree_support_auto_brim", "1");
            put("tree_support_brim_width", tree_brim);
        }
    }

    // Priority #3 — Multi-color CFS & Print Sequence Policy
    if color_mode == "single"
        && (support_mode == "off" || sup_iface == SupportInterfaceMaterial::Same)
    {
        put("print_sequence", "by layer");
        put("enable_prime_tower", "0");
    } else if color_mode == "by-object" {
        put("print_sequence", "by object");
        put("enable_prime_tower", "0");
        if part_height_mm > 38.0 {
            warnings.push(format!(
                "Part height {part_height_mm:.1}mm approaches/exceeds SPARKX i7 gantry clearance (~40mm) for 'by object' mode! Verify object order/spacing or split onto separate plates."
            ));
        }
    } else if color_mode == "z-band"
        && (support_mode == "off" || sup_iface == SupportInterfaceMaterial::Same)
    {
        put("print_sequence", "by layer");
        put("enable_prime_tower", "0");
        put("flush_into_support", "1");
    } else {
        put("print_sequence", "by layer");
        put("enable_prime_tower", "1");
        put("prime_tower_width", "25");
        put("prime_volume", "25");
        put("prime_tower_brim_width", "3");
        put("wipe_tower_no_sparse_layers", "1");
        if sup_iface != SupportInterfaceMaterial::Same {
            put("flush_into_support", "0");
            put("flush_into_infill", "0");
        } else {
            put("flush_into_support", "1");
            put(
                "flush_into_infill",
                if wall_loops >= 3 && !req.light_colors {
                    "1"
                } else {
                    "0"
                },
            );
            put("flush_multiplier", "0.70");
        }
        if estimated_swaps > 25 {
            let swap_hours = (estimated_swaps as f64 * 95.0) / 3600.0;
            warnings.push(format!(
                "HIGH CFS SWAP ALERT: ~{estimated_swaps} swaps will add ~{swap_hours:.1} hr of filament-change overhead! Batch 4-8 copies per plate to amortize purge waste, orient flat artwork face-down, or split into press-fit bodies."
            ));
        }
    }

    // Apply explicit custom overrides last
    for (k, v) in &req.custom_overrides {
        raw.insert(k.trim().to_string(), v.trim().to_string());
    }

    // Normalize into exact Creality Print 7.3 scalar/vector string types
    let sch = schema();
    let mut preset: Map<String, Value> = Map::new();
    for (k, v) in raw {
        let is_header_scalar = matches!(
            k.as_str(),
            "from"
                | "base_id"
                | "inherits"
                | "name"
                | "print_settings_id"
                | "version"
                | "type"
                | "is_custom_defined"
        );
        if !is_header_scalar && sch.vector_keys.contains(&k) {
            preset.insert(k, Value::Array(vec![Value::String(v)]));
        } else {
            preset.insert(k, Value::String(v));
        }
    }

    let validation = validate_preset(&preset);
    warnings.extend(validation.warnings.iter().cloned());

    let preset_json_pretty = format_preset_json_pretty(&preset)?;
    let ironing_enabled = preset
        .get("ironing_type")
        .and_then(|v| v.as_str())
        .map(|s| s != "no ironing")
        .unwrap_or(false);

    let companion_checks = build_companion_checks(
        req.material,
        archetype,
        &support_mode,
        sup_iface,
        &color_mode,
        estimated_swaps,
        &orientation_mode,
        part_height_mm,
        ironing_enabled,
        req.light_colors,
    );

    let effective = EffectiveSummary {
        preset_name: full_name,
        inherits: inherits_name,
        archetype,
        material: req.material,
        layer_height_mm: lh_str,
        part_height_mm,
        orientation_mode,
        support_mode,
        support_on_build_plate_only,
        support_critical_regions_only,
        brim_type,
        brim_width_mm: brim_width,
        iron_flat_top,
        enable_scarf,
        wall_loops,
        wall_sequence,
        infill_pattern,
        infill_density_pct,
        color_mode,
        estimated_swaps,
    };

    let price_per_kg_vnd = req
        .price_per_kg_vnd
        .unwrap_or_else(|| req.material.default_price_per_kg_vnd());
    let cost_estimate =
        analysis.map(|a| estimate_cost(a, &effective, req.batch_qty, price_per_kg_vnd));

    Ok(GeneratedPresetBundle {
        preset,
        preset_json_pretty,
        effective,
        validation,
        warnings,
        companion_checks,
        cost_estimate,
    })
}

/// Generate a valid Creality Print 7.3 Companion Easy-Peel User Filament Preset JSON
/// (1-element string arrays, 100% support interface cooling, tuned nozzle & PEI bed temps).
pub fn generate_companion_filament_preset(
    material: Material,
    printer: &str,
    nozzle: &str,
    env: &CrealityEnv,
) -> CompanionFilamentPreset {
    let printer_label = format!("{printer} {nozzle} nozzle");
    let mat_class = material.process_class();

    let (
        base_prefix,
        display_prefix,
        nozzle_temp,
        nozzle_temp_init,
        bed_temp_init,
        fan_max,
        fan_min,
        overhang_fan,
        iface_fan,
        max_vol_opt,
    ) = match material {
        Material::EnderPla => (
            "Ender-PLA",
            "Ender-PLA Easy-Peel",
            "210",
            "215",
            "60",
            "100",
            "70",
            "100",
            "100",
            None,
        ),
        Material::Pla => (
            "CR-PLA",
            "CR-PLA Easy-Peel",
            "210",
            "215",
            "60",
            "100",
            "70",
            "100",
            "100",
            None,
        ),
        Material::PlaMatte => (
            "CR-PLA Matte",
            "PLA-Matte Easy-Peel",
            "205",
            "210",
            "60",
            "100",
            "75",
            "100",
            "100",
            None,
        ),
        Material::PlaSilk => (
            "CR-Silk",
            "PLA-Silk Easy-Peel",
            "220",
            "225",
            "60",
            "80",
            "60",
            "100",
            "100",
            Some("10"),
        ),
        Material::Petg => (
            "CR-PETG",
            "PETG Easy-Peel",
            "240",
            "245",
            "75",
            "40",
            "30",
            "60",
            "90",
            None,
        ),
        Material::PlaPlus => (
            "CR-PLA",
            "PLA+ Easy-Peel",
            "215",
            "220",
            "60",
            "100",
            "70",
            "100",
            "100",
            None,
        ),
        Material::HyperPla => (
            "CR-PLA",
            "Hyper-PLA Easy-Peel",
            "220",
            "225",
            "60",
            "100",
            "70",
            "100",
            "100",
            None,
        ),
        Material::PetgSilk => (
            "CR-PETG",
            "PETG-Silk Easy-Peel",
            "245",
            "250",
            "75",
            "40",
            "30",
            "60",
            "90",
            Some("10"),
        ),
        Material::PetgMatte => (
            "CR-PETG",
            "PETG-Matte Easy-Peel",
            "240",
            "245",
            "75",
            "40",
            "30",
            "60",
            "90",
            None,
        ),
        Material::PetgCf => (
            "CR-PETG",
            "PETG-CF Easy-Peel",
            "250",
            "255",
            "75",
            "40",
            "30",
            "60",
            "90",
            Some("8"),
        ),
        // ABS/ASA want minimal part cooling (warp/delamination), unlike the PETG class they share for process speeds.
        Material::Abs => (
            "CR-ABS",
            "ABS Easy-Peel",
            "250",
            "255",
            "100",
            "30",
            "0",
            "60",
            "60",
            None,
        ),
        Material::Asa => (
            "CR-ASA",
            "ASA Easy-Peel",
            "255",
            "260",
            "100",
            "30",
            "0",
            "60",
            "60",
            None,
        ),
        Material::Tpu => (
            "CR-TPU",
            "TPU Tuned",
            "225",
            "230",
            "40",
            "80",
            "50",
            "100",
            "100",
            Some("2.2"),
        ),
    };

    let inherits = format!("{base_prefix} @{printer_label}");
    let name = format!("{display_prefix} @{printer_label}");
    let base_id = resolve_filament_base_id(&inherits, env.system_filament_dir.as_deref());

    let arr1 = |s: &str| Value::Array(vec![Value::String(s.to_string())]);

    let mut preset: Map<String, Value> = Map::new();
    preset.insert("base_id".to_string(), Value::String(base_id.clone()));
    preset.insert("type".to_string(), Value::String("filament".into()));
    preset.insert(
        "compatible_printers".to_string(),
        Value::Array(vec![Value::String(printer_label.clone())]),
    );
    preset.insert("enable_overhang_bridge_fan".to_string(), arr1("1"));
    preset.insert("slow_down_for_layer_cooling".to_string(), arr1("1"));
    preset.insert("slow_down_min_speed".to_string(), arr1("10"));
    preset.insert("fan_max_speed".to_string(), arr1(fan_max));
    preset.insert("fan_min_speed".to_string(), arr1(fan_min));
    preset.insert("filament_settings_id".to_string(), arr1(&name));
    preset.insert("from".to_string(), Value::String("User".to_string()));
    preset.insert("inherits".to_string(), Value::String(inherits.clone()));
    preset.insert(
        "is_custom_defined".to_string(),
        Value::String("0".to_string()),
    );
    preset.insert("name".to_string(), Value::String(name.clone()));
    preset.insert("nozzle_temperature".to_string(), arr1(nozzle_temp));
    preset.insert(
        "nozzle_temperature_initial_layer".to_string(),
        arr1(nozzle_temp_init),
    );
    preset.insert("overhang_fan_speed".to_string(), arr1(overhang_fan));
    preset.insert("overhang_fan_threshold".to_string(), arr1("25%"));
    preset.insert(
        "slow_down_layer_time".to_string(),
        arr1(if mat_class == "PETG" { "12" } else { "10" }),
    );
    preset.insert(
        "support_material_interface_fan_speed".to_string(),
        arr1(iface_fan),
    );
    preset.insert(
        "textured_plate_temp_initial_layer".to_string(),
        arr1(bed_temp_init),
    );
    if let Some(mvs) = max_vol_opt {
        preset.insert("filament_max_volumetric_speed".to_string(), arr1(mvs));
    }
    preset.insert(
        "version".to_string(),
        Value::String(env.preset_version.clone()),
    );

    let preset_json_pretty =
        format_preset_json_pretty(&preset).unwrap_or_else(|_| "{}".to_string());

    CompanionFilamentPreset {
        name,
        inherits,
        base_id,
        preset,
        preset_json_pretty,
    }
}
