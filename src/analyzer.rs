use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::Instant;
use zip::ZipArchive;

const IDENTITY_M34: [f64; 12] = [
    1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
];

const COLOR_TOKENS: &[&str] = &[
    "black",
    "white",
    "red",
    "blue",
    "green",
    "yellow",
    "orange",
    "purple",
    "violet",
    "pink",
    "magenta",
    "cyan",
    "teal",
    "gold",
    "silver",
    "grey",
    "gray",
    "brown",
    "beige",
    "cream",
    "ivory",
    "olive",
    "navy",
    "maroon",
    "coral",
    "mint",
    "lime",
    "brass",
    "bronze",
    "copper",
    "tan",
    "peach",
    "lavender",
    "indigo",
    "denim",
    "translucent",
    "clear",
    "glow",
    "silk",
    "matte",
    "wood",
    "marble",
    "terracotta",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Archetype {
    #[serde(rename = "figurine-trophy")]
    FigurineTrophy,
    #[serde(rename = "keychain-flat")]
    KeychainFlat,
    #[serde(rename = "charm-3d")]
    Charm3d,
    #[serde(rename = "comb-thin-teeth")]
    CombThinTeeth,
    #[serde(rename = "functional-case")]
    FunctionalCase,
    #[serde(rename = "mechanism-clicker")]
    MechanismClicker,
    #[serde(rename = "structural-bracket")]
    StructuralBracket,
    #[serde(rename = "fine-detail")]
    FineDetail,
}

impl Archetype {
    pub const ALL: [Archetype; 8] = [
        Archetype::FigurineTrophy,
        Archetype::KeychainFlat,
        Archetype::Charm3d,
        Archetype::CombThinTeeth,
        Archetype::FunctionalCase,
        Archetype::MechanismClicker,
        Archetype::StructuralBracket,
        Archetype::FineDetail,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Archetype::FigurineTrophy => "figurine-trophy",
            Archetype::KeychainFlat => "keychain-flat",
            Archetype::Charm3d => "charm-3d",
            Archetype::CombThinTeeth => "comb-thin-teeth",
            Archetype::FunctionalCase => "functional-case",
            Archetype::MechanismClicker => "mechanism-clicker",
            Archetype::StructuralBracket => "structural-bracket",
            Archetype::FineDetail => "fine-detail",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Archetype::FigurineTrophy => "Figurine / Trophy",
            Archetype::KeychainFlat => "Keychain / Flat Badge",
            Archetype::Charm3d => "3D Puffy Charm",
            Archetype::CombThinTeeth => "Comb / Thin Teeth",
            Archetype::FunctionalCase => "Functional Case / Enclosure",
            Archetype::MechanismClicker => "Mechanism / Clicker",
            Archetype::StructuralBracket => "Structural Bracket",
            Archetype::FineDetail => "Fine Detail / Mini",
        }
    }

    pub fn from_str_lossy(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "figurine-trophy" | "curved-organic" => Some(Archetype::FigurineTrophy),
            "keychain-flat" | "flat-badge" => Some(Archetype::KeychainFlat),
            "charm-3d" => Some(Archetype::Charm3d),
            "comb-thin-teeth" => Some(Archetype::CombThinTeeth),
            "functional-case" => Some(Archetype::FunctionalCase),
            "mechanism-clicker" => Some(Archetype::MechanismClicker),
            "structural-bracket" => Some(Archetype::StructuralBracket),
            "fine-detail" => Some(Archetype::FineDetail),
            _ => None,
        }
    }
}

impl std::fmt::Display for Archetype {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BBoxMm {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub z_min: f64,
    pub z_max: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverhangMetrics {
    pub raw_overhang_45_mm2: f64,
    pub mating_filtered_mm2: f64,
    pub true_overhang_45_55_mm2: f64,
    pub true_overhang_55_65_mm2: f64,
    pub true_overhang_65_plus_mm2: f64,
    pub floating_island_mm2: f64,
    pub overhangs_over_model_mm2: f64,
    pub overhangs_over_plate_mm2: f64,
    pub needs_support: bool,
    pub needs_everywhere_support: bool,
    pub recommended_support_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThinFeatureMetrics {
    pub has_thin_teeth_or_fins: bool,
    pub estimated_min_feature_mm: f64,
    pub perimeter_to_area_ratio: f64,
    pub needs_small_perimeter_slowdown: bool,
    pub recommended_wall_loops: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorAnalysis {
    pub color_mode: String,
    pub body_or_extruder_count: usize,
    pub has_paint_color: bool,
    pub estimated_swaps: u32,
    pub z_overlap_spans_mm: f64,
    pub by_object_eligible: bool,
    pub recommend_face_down: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Classification {
    pub archetype: Archetype,
    pub confidence: f64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlicingRecommendations {
    pub layer_height: f64,
    pub support_mode: String,
    pub support_on_build_plate_only: bool,
    pub support_critical_regions_only: bool,
    pub brim_mode: String,
    pub brim_width_mm: f64,
    pub iron_flat_top: bool,
    pub enable_scarf_seam: bool,
    pub wall_sequence: String,
    pub infill_pattern: String,
    pub infill_density_pct: u32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub file: String,
    pub schema_format: String,
    pub body_count: usize,
    pub triangle_count: usize,
    pub mesh_bloat: bool,
    pub bbox_mm: BBoxMm,
    pub volume_cm3: f64,
    pub footprint_area_mm2: f64,
    pub bed_contact_mm2: f64,
    pub bed_contact_ratio: f64,
    pub height_to_contact_ratio: f64,
    pub flat_top_zmax_mm2: f64,
    pub flat_top_total_mm2: f64,
    pub flat_top_ratio: f64,
    pub is_stepped_top: bool,
    pub is_curved_top: bool,
    pub overhangs: OverhangMetrics,
    pub thin_features: ThinFeatureMetrics,
    pub color_analysis: ColorAnalysis,
    pub classification: Classification,
    pub recommendations: SlicingRecommendations,
    pub parse_ms: u64,
}

fn round_dec(v: f64, places: i32) -> f64 {
    let f = 10f64.powi(places);
    (v * f).round() / f
}

fn unit_scale_mm(unit: &str) -> f64 {
    match unit.trim().to_lowercase().as_str() {
        "millimeter" => 1.0,
        "micron" => 0.001,
        "centimeter" => 10.0,
        "meter" => 1000.0,
        "inch" => 25.4,
        "foot" => 304.8,
        _ => 1.0,
    }
}

fn parse_transform(text: Option<&str>) -> [f64; 12] {
    let Some(t) = text else {
        return IDENTITY_M34;
    };
    let mut vals = [0.0f64; 12];
    let mut count = 0;
    for part in t.split_whitespace() {
        if count >= 12 {
            return IDENTITY_M34;
        }
        match part.parse::<f64>() {
            Ok(v) => {
                vals[count] = v;
                count += 1;
            }
            Err(_) => return IDENTITY_M34,
        }
    }
    if count == 12 {
        vals
    } else {
        IDENTITY_M34
    }
}

fn compose_transform(a: [f64; 12], b: [f64; 12]) -> [f64; 12] {
    [
        a[0] * b[0] + a[1] * b[3] + a[2] * b[6],
        a[0] * b[1] + a[1] * b[4] + a[2] * b[7],
        a[0] * b[2] + a[1] * b[5] + a[2] * b[8],
        a[3] * b[0] + a[4] * b[3] + a[5] * b[6],
        a[3] * b[1] + a[4] * b[4] + a[5] * b[7],
        a[3] * b[2] + a[4] * b[5] + a[5] * b[8],
        a[6] * b[0] + a[7] * b[3] + a[8] * b[6],
        a[6] * b[1] + a[7] * b[4] + a[8] * b[7],
        a[6] * b[2] + a[7] * b[5] + a[8] * b[8],
        a[9] * b[0] + a[10] * b[3] + a[11] * b[6] + b[9],
        a[9] * b[1] + a[10] * b[4] + a[11] * b[7] + b[10],
        a[9] * b[2] + a[10] * b[5] + a[11] * b[8] + b[11],
    ]
}

fn transform_det3(m: &[f64; 12]) -> f64 {
    m[0] * (m[4] * m[8] - m[5] * m[7])
        - m[1] * (m[3] * m[8] - m[5] * m[6])
        + m[2] * (m[3] * m[7] - m[4] * m[6])
}

fn norm_zip_path(p: &str) -> String {
    p.trim_start_matches('/').replace('\\', "/")
}

fn local_name_bytes(name: &[u8]) -> &[u8] {
    if let Some(pos) = name.iter().rposition(|&b| b == b':') {
        &name[pos + 1..]
    } else {
        name
    }
}

#[derive(Debug, Clone)]
struct ComponentRef {
    object_id: String,
    path: Option<String>,
    transform: [f64; 12],
}

#[derive(Debug, Clone)]
struct BuildItem {
    object_id: String,
    path: Option<String>,
    transform: [f64; 12],
    printable: bool,
}

#[derive(Debug, Clone)]
struct ObjectSkeleton {
    name: Option<String>,
    components: Vec<ComponentRef>,
    pid: Option<String>,
    pindex: usize,
}

#[derive(Debug, Clone)]
struct ParsedMesh {
    name: Option<String>,
    vx: Vec<f64>,
    vy: Vec<f64>,
    vz: Vec<f64>,
    tris: Vec<(usize, usize, usize)>,
    exact_tris: usize,
    step: usize,
    has_paint_color: bool,
    paint_colors: HashSet<String>,
    /// Per-triangle raw slot (0 = inherit); empty when no triangle is painted. Full loads only.
    tri_colors: Vec<u16>,
    /// Per-triangle `(pid, p1)` (`u32::MAX` pid = none); empty when unused. Full loads only.
    tri_pidp: Vec<(u32, u32)>,
}

#[derive(Debug, Clone)]
struct ModelFileData {
    /// Material group id -> `#RRGGBB` list (`basematerials` / `m:colorgroup`).
    groups: HashMap<String, Vec<String>>,
    unit_scale: f64,
    uses_production_ext: bool,
    objects: HashMap<String, ObjectSkeleton>,
    object_order: Vec<String>,
    build_items: Vec<BuildItem>,
    meshes: HashMap<String, ParsedMesh>,
}

#[derive(Debug, Clone, Default)]
struct PartMeta {
    subtype: String,
    name: Option<String>,
    extruder: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct ObjectMeta {
    name: Option<String>,
    extruder: Option<String>,
    parts: HashMap<String, PartMeta>,
}

struct BodyInstance {
    build_object_id: String,
    object_id: String,
    name: String,
    extruder: Option<String>,
    vx: Vec<f64>,
    vy: Vec<f64>,
    vz: Vec<f64>,
    tris: Vec<(usize, usize, usize)>,
    exact_tris: usize,
    step: usize,
    flip_winding: bool,
    has_paint_color: bool,
    paint_colors: HashSet<String>,
    tri_colors: Vec<u16>,
    default_color: u16,
}

/// Decode a slicer `paint_color` / `mmu_segmentation` hex string into a filament slot
/// (area-dominant for subdivided triangles). Malformed input yields `base_slot`.
pub fn decode_paint_color_slot(hex: &str, base_slot: u16) -> u16 {
    let mut nibbles: Vec<u8> = Vec::with_capacity(hex.len());
    for c in hex.trim().chars().rev() {
        match c.to_digit(16) {
            Some(d) => nibbles.push(d as u8),
            None => return base_slot,
        }
    }
    if nibbles.is_empty() {
        return base_slot;
    }
    fn walk(nib: &[u8], idx: &mut usize, base: u16, depth: u32, w: f64, out: &mut Vec<(u16, f64)>) {
        let Some(&n) = nib.get(*idx) else {
            out.push((base, w));
            return;
        };
        *idx += 1;
        let sides = (n & 3) as usize;
        if sides == 0 || depth >= 16 {
            let mut state = (n >> 2) as u16;
            if state == 3 {
                if let Some(&nx) = nib.get(*idx) {
                    *idx += 1;
                    state = 3 + nx as u16;
                }
            }
            out.push((if state == 0 { base } else { state }, w));
            return;
        }
        let k = sides + 1;
        for _ in 0..k {
            walk(nib, idx, base, depth + 1, w / k as f64, out);
        }
    }
    let mut shares = Vec::new();
    walk(&nibbles, &mut 0, base_slot, 0, 1.0, &mut shares);
    let mut total: std::collections::BTreeMap<u16, f64> = std::collections::BTreeMap::new();
    for (s, w) in shares {
        *total.entry(s).or_insert(0.0) += w;
    }
    let max = total.values().cloned().fold(0.0, f64::max);
    total
        .iter()
        .filter(|(s, w)| **w >= max - 1e-9 && **s != base_slot)
        .map(|(s, _)| *s)
        .next()
        .unwrap_or(base_slot)
}

#[inline]
fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let first = needle[0];
    let limit = haystack.len() - needle.len();
    let mut i = 0;
    while i <= limit {
        if haystack[i] == first && &haystack[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Extract the quoted value of attribute `attr_name` (exact or namespace-prefixed) inside a tag slice.
#[inline]
fn extract_attr_bytes<'a>(tag: &'a [u8], attr_name: &[u8]) -> Option<&'a [u8]> {
    let alen = attr_name.len();
    let len = tag.len();
    let mut i = 0;
    while i + alen + 2 < len {
        // Check boundary before attr_name: whitespace or ':'
        let b = tag[i];
        if (b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' || b == b':')
            && i + 1 + alen < len
            && &tag[i + 1..i + 1 + alen] == attr_name
        {
            let mut j = i + 1 + alen;
            while j < len && (tag[j] == b' ' || tag[j] == b'\t') {
                j += 1;
            }
            if j < len && tag[j] == b'=' {
                j += 1;
                while j < len && (tag[j] == b' ' || tag[j] == b'\t') {
                    j += 1;
                }
                if j < len && (tag[j] == b'"' || tag[j] == b'\'') {
                    let quote = tag[j];
                    let val_start = j + 1;
                    let mut k = val_start;
                    while k < len && tag[k] != quote {
                        k += 1;
                    }
                    if k < len {
                        return Some(&tag[val_start..k]);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

#[inline]
fn parse_f64_bytes(b: &[u8]) -> Option<f64> {
    std::str::from_utf8(b).ok()?.trim().parse::<f64>().ok()
}

#[inline]
fn parse_usize_bytes(b: &[u8]) -> Option<usize> {
    let mut acc: usize = 0;
    let mut saw = false;
    for &c in b {
        if c.is_ascii_digit() {
            acc = acc.checked_mul(10)?.checked_add((c - b'0') as usize)?;
            saw = true;
        } else if !c.is_ascii_whitespace() {
            return None;
        }
    }
    if saw {
        Some(acc)
    } else {
        None
    }
}

/// Fast single-pass vertex parser directly on `<vertices>...</vertices>` bytes.
fn parse_vertices_fast(v_block: &[u8]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    // Estimate capacity (~48 bytes per vertex tag)
    let est = v_block.len() / 48;
    let mut vx = Vec::with_capacity(est);
    let mut vy = Vec::with_capacity(est);
    let mut vz = Vec::with_capacity(est);

    let len = v_block.len();
    let mut i = 0;
    while i < len {
        // Find next '<'
        while i < len && v_block[i] != b'<' {
            i += 1;
        }
        if i + 7 >= len {
            break;
        }
        let start = i;
        let mut end = i + 1;
        while end < len && v_block[end] != b'>' {
            end += 1;
        }
        if end >= len {
            break;
        }
        let tag = &v_block[start..end];
        i = end + 1;

        // Skip closing tags or comments
        if tag.len() < 8 || tag[1] == b'/' || tag[1] == b'!' || tag[1] == b'?' {
            continue;
        }

        // Fast path: x="..." y="..." z="..."
        if let (Some(xb), Some(yb), Some(zb)) = (
            extract_attr_bytes(tag, b"x"),
            extract_attr_bytes(tag, b"y"),
            extract_attr_bytes(tag, b"z"),
        ) {
            if let (Some(x), Some(y), Some(z)) = (
                parse_f64_bytes(xb),
                parse_f64_bytes(yb),
                parse_f64_bytes(zb),
            ) {
                vx.push(x);
                vy.push(y);
                vz.push(z);
            }
        }
    }

    (vx, vy, vz)
}

type TriScan = (
    Vec<(usize, usize, usize)>,
    usize,
    usize,
    bool,
    HashSet<String>,
    Vec<u16>,
    Vec<(u32, u32)>,
);

/// Fast single-pass triangle parser with uniform strided sampling for ultra-dense meshes.
fn parse_triangles_fast(
    t_block: &[u8],
    target_sample: Option<usize>,
) -> TriScan {
    // Count exact `<triangle` / `:triangle` tags quickly
    let mut exact_tris: usize = 0;
    let len = t_block.len();
    let mut i = 0;
    while i < len {
        if t_block[i] == b'<' {
            if i + 9 < len
                && &t_block[i + 1..i + 9] == b"triangle"
                && (t_block[i + 9] == b' ' || t_block[i + 9] == b'\t' || t_block[i + 9] == b'\n')
            {
                exact_tris += 1;
                i += 10;
                continue;
            }
            // Handle prefixed `<m:triangle `
            let mut j = i + 1;
            while j < len && j < i + 16 && t_block[j] != b'>' && t_block[j] != b' ' {
                if t_block[j] == b':' && j + 9 < len && &t_block[j + 1..j + 9] == b"triangle" {
                    exact_tris += 1;
                    break;
                }
                j += 1;
            }
        }
        i += 1;
    }

    if exact_tris == 0 {
        return (Vec::new(), 0, 1, false, HashSet::new(), Vec::new(), Vec::new());
    }
    let full = target_sample.is_none();

    let has_paint = find_subslice(t_block, b"paint_color=").is_some();
    let mut paint_colors: HashSet<String> = HashSet::new();
    if has_paint {
        let scan_end = if full { t_block.len() } else { t_block.len().min(4_000_000) };
        let slice = &t_block[..scan_end];
        let mut p = 0;
        while let Some(rel) = find_subslice(&slice[p..], b"paint_color=\"") {
            let vstart = p + rel + 13;
            if let Some(vend_rel) = slice[vstart..].iter().position(|&b| b == b'"') {
                if let Ok(s) = std::str::from_utf8(&slice[vstart..vstart + vend_rel]) {
                    if !s.is_empty() {
                        paint_colors.insert(s.to_string());
                    }
                }
                p = vstart + vend_rel + 1;
            } else {
                break;
            }
        }
    }

    let step = match target_sample {
        Some(n) if n > 0 && exact_tris > n.saturating_mul(14) / 10 => (exact_tris / n).max(1),
        _ => 1,
    };

    let mut tris = Vec::with_capacity((exact_tris / step) + 16);
    let mut seen: usize = 0;
    let mut colors: Vec<u16> = Vec::new();
    let mut pidp: Vec<(u32, u32)> = Vec::new();
    let (mut any_color, mut any_pidp) = (false, false);
    let mut paint_cache: HashMap<Vec<u8>, u16> = HashMap::new();
    let mut pos = 0;
    while pos < len {
        while pos < len && t_block[pos] != b'<' {
            pos += 1;
        }
        if pos + 10 >= len {
            break;
        }
        let start = pos;
        let mut end = pos + 1;
        while end < len && t_block[end] != b'>' {
            end += 1;
        }
        if end >= len {
            break;
        }
        let tag = &t_block[start..end];
        pos = end + 1;

        if tag.len() < 10 || tag[1] == b'/' || tag[1] == b'!' || tag[1] == b'?' {
            continue;
        }
        // Check tag is triangle or *:triangle
        let is_tri = tag.len() > 9 && &tag[1..9] == b"triangle"
            || find_subslice(&tag[..tag.len().min(20)], b":triangle").is_some();
        if !is_tri {
            continue;
        }

        let take = seen.is_multiple_of(step);
        seen += 1;
        if !take {
            continue;
        }

        if let (Some(b1), Some(b2), Some(b3)) = (
            extract_attr_bytes(tag, b"v1"),
            extract_attr_bytes(tag, b"v2"),
            extract_attr_bytes(tag, b"v3"),
        ) {
            if let (Some(v1), Some(v2), Some(v3)) = (
                parse_usize_bytes(b1),
                parse_usize_bytes(b2),
                parse_usize_bytes(b3),
            ) {
                tris.push((v1, v2, v3));
                if full {
                    let paint = extract_attr_bytes(tag, b"paint_color")
                        .or_else(|| extract_attr_bytes(tag, b"mmu_segmentation"))
                        .filter(|b| !b.is_empty());
                    let slot = paint.map_or(0, |b| {
                        *paint_cache.entry(b.to_vec()).or_insert_with(|| {
                            decode_paint_color_slot(std::str::from_utf8(b).unwrap_or(""), 0)
                        })
                    });
                    any_color |= slot != 0;
                    colors.push(slot);
                    let pp = match (
                        extract_attr_bytes(tag, b"pid").and_then(parse_usize_bytes),
                        extract_attr_bytes(tag, b"p1").and_then(parse_usize_bytes),
                    ) {
                        (Some(p), Some(i)) => {
                            any_pidp = true;
                            (p as u32, i as u32)
                        }
                        _ => (u32::MAX, 0),
                    };
                    pidp.push(pp);
                }
            }
        }
    }
    if !any_color {
        colors.clear();
    }
    if !any_pidp {
        pidp.clear();
    }

    (tris, exact_tris, step, has_paint, paint_colors, colors, pidp)
}

/// Parse a `.model` XML file: extracts meshes with our fast byte parser AND structural skeleton with `quick-xml`.
fn parse_model_file(raw: &[u8], target_sample: Option<usize>) -> Result<ModelFileData, String> {
    // 1. Extract raw mesh payloads (<vertices> & <triangles>) per <object id="..."> and strip them for skeleton parsing.
    let mut meshes: HashMap<String, ParsedMesh> = HashMap::new();
    let mut skeleton_bytes: Vec<u8> = Vec::with_capacity(64 * 1024);

    let len = raw.len();
    let mut pos = 0;

    // Single pass to strip <vertices>...</vertices> and <triangles>...</triangles> while capturing per-object mesh slices
    // Track current <object id="..." name="...">
    let mut cur_obj_id: Option<String> = None;
    let mut cur_obj_name: Option<String> = None;
    let mut cur_v_range: Option<(usize, usize)> = None;
    let mut cur_t_range: Option<(usize, usize)> = None;

    while pos < len {
        let Some(rel_lt) = raw[pos..].iter().position(|&b| b == b'<') else {
            skeleton_bytes.extend_from_slice(&raw[pos..]);
            break;
        };
        let lt = pos + rel_lt;
        skeleton_bytes.extend_from_slice(&raw[pos..lt]);

        let Some(rel_gt) = raw[lt..].iter().position(|&b| b == b'>') else {
            skeleton_bytes.extend_from_slice(&raw[lt..]);
            break;
        };
        let gt = lt + rel_gt;
        let tag = &raw[lt..=gt];

        // Identify tag name (strip optional namespace prefix)
        let inner = &raw[lt + 1..gt];
        let is_close = inner.starts_with(b"/");
        let name_start = if is_close { 1 } else { 0 };
        let name_end = inner[name_start..]
            .iter()
            .position(|&b| b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' || b == b'/')
            .map(|p| name_start + p)
            .unwrap_or(inner.len());
        let raw_tname = &inner[name_start..name_end];
        let local_tname = local_name_bytes(raw_tname);

        if !is_close && local_tname == b"object" {
            cur_obj_id = extract_attr_bytes(&raw[lt..gt], b"id")
                .and_then(|b| std::str::from_utf8(b).ok())
                .map(|s| s.to_string());
            cur_obj_name = extract_attr_bytes(&raw[lt..gt], b"name")
                .and_then(|b| std::str::from_utf8(b).ok())
                .map(|s| s.to_string());
            cur_v_range = None;
            cur_t_range = None;
            skeleton_bytes.extend_from_slice(tag);
            pos = gt + 1;
            continue;
        }

        if is_close && local_tname == b"object" {
            if let (Some(oid), Some((vs, ve)), Some((ts, te))) =
                (cur_obj_id.take(), cur_v_range.take(), cur_t_range.take())
            {
                let (vx, vy, vz) = parse_vertices_fast(&raw[vs..ve]);
                let (tris, exact_tris, step, has_paint_color, paint_colors, tri_colors, tri_pidp) =
                    parse_triangles_fast(&raw[ts..te], target_sample);
                meshes.insert(
                    oid,
                    ParsedMesh {
                        name: cur_obj_name.take(),
                        vx,
                        vy,
                        vz,
                        tris,
                        exact_tris,
                        step,
                        has_paint_color,
                        paint_colors,
                        tri_colors,
                        tri_pidp,
                    },
                );
            } else {
                cur_obj_id = None;
                cur_obj_name = None;
                cur_v_range = None;
                cur_t_range = None;
            }
            skeleton_bytes.extend_from_slice(tag);
            pos = gt + 1;
            continue;
        }

        // Fast-skip <vertices>...</vertices>
        if !is_close && local_tname == b"vertices" && !inner.ends_with(b"/") {
            let block_start = gt + 1;
            let close_needle = if raw_tname == b"vertices" {
                b"</vertices>".to_vec()
            } else {
                let mut v = b"</".to_vec();
                v.extend_from_slice(raw_tname);
                v.push(b'>');
                v
            };
            if let Some(rel_end) = find_subslice(&raw[block_start..], &close_needle) {
                let block_end = block_start + rel_end;
                cur_v_range = Some((block_start, block_end));
                pos = block_end + close_needle.len();
                continue;
            }
        }

        // Fast-skip <triangles>...</triangles>
        if !is_close && local_tname == b"triangles" && !inner.ends_with(b"/") {
            let block_start = gt + 1;
            let close_needle = if raw_tname == b"triangles" {
                b"</triangles>".to_vec()
            } else {
                let mut v = b"</".to_vec();
                v.extend_from_slice(raw_tname);
                v.push(b'>');
                v
            };
            if let Some(rel_end) = find_subslice(&raw[block_start..], &close_needle) {
                let block_end = block_start + rel_end;
                cur_t_range = Some((block_start, block_end));
                pos = block_end + close_needle.len();
                continue;
            }
        }

        skeleton_bytes.extend_from_slice(tag);
        pos = gt + 1;
    }

    // 2. Parse lightweight skeleton XML with quick-xml
    let mut reader = Reader::from_reader(skeleton_bytes.as_slice());
    reader.config_mut().trim_text(true);

    let mut unit_scale = 1.0f64;
    let mut uses_production_ext = false;
    let mut objects: HashMap<String, ObjectSkeleton> = HashMap::new();
    let mut object_order: Vec<String> = Vec::new();
    let mut build_items: Vec<BuildItem> = Vec::new();

    let mut active_obj_id: Option<String> = None;
    let mut active_group: Option<String> = None;
    let mut groups: HashMap<String, Vec<String>> = HashMap::new();
    let mut in_build = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qn = e.name();
                let local = local_name_bytes(qn.as_ref());

                if local == b"model" {
                    for attr in e.attributes().flatten() {
                        let ak = local_name_bytes(attr.key.as_ref());
                        if let Ok(val) = attr.unescape_value() {
                            if ak == b"unit" {
                                unit_scale = unit_scale_mm(&val);
                            } else if ak == b"requiredextensions" && val.split_whitespace().any(|t| t == "p") {
                                uses_production_ext = true;
                            }
                        }
                    }
                } else if local == b"object" {
                    let mut id = None;
                    let mut name = None;
                    let mut opid = None;
                    let mut opindex = 0usize;
                    for attr in e.attributes().flatten() {
                        let ak = local_name_bytes(attr.key.as_ref());
                        if let Ok(val) = attr.unescape_value() {
                            if ak == b"id" {
                                id = Some(val.into_owned());
                            } else if ak == b"name" {
                                name = Some(val.into_owned());
                            } else if ak == b"pid" {
                                opid = Some(val.into_owned());
                            } else if ak == b"pindex" {
                                opindex = val.trim().parse().unwrap_or(0);
                            }
                        }
                    }
                    if let Some(oid) = id {
                        if !objects.contains_key(&oid) {
                            object_order.push(oid.clone());
                        }
                        objects.insert(
                            oid.clone(),
                            ObjectSkeleton {
                                name,
                                components: Vec::new(),
                                pid: opid,
                                pindex: opindex,
                            },
                        );
                        active_obj_id = Some(oid);
                    }
                } else if local == b"basematerials" || local == b"colorgroup" {
                    active_group = e
                        .attributes()
                        .flatten()
                        .find(|a| local_name_bytes(a.key.as_ref()) == b"id")
                        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()));
                    if let Some(g) = &active_group {
                        groups.entry(g.clone()).or_default();
                    }
                } else if (local == b"base" || local == b"color") && active_group.is_some() {
                    let key: &[u8] = if local == b"base" { b"displaycolor" } else { b"color" };
                    let hex = e
                        .attributes()
                        .flatten()
                        .find(|a| local_name_bytes(a.key.as_ref()) == key)
                        .and_then(|a| a.unescape_value().ok().map(|v| v.trim().to_ascii_uppercase()))
                        .unwrap_or_default();
                    let hex: String = hex.chars().take(7).collect();
                    if let Some(list) = active_group.as_ref().and_then(|g| groups.get_mut(g)) {
                        list.push(hex);
                    }
                } else if local == b"component" {
                    if let Some(ref cur_oid) = active_obj_id {
                        let mut comp_oid = None;
                        let mut comp_path = None;
                        let mut comp_tf = IDENTITY_M34;
                        for attr in e.attributes().flatten() {
                            let ak = local_name_bytes(attr.key.as_ref());
                            if let Ok(val) = attr.unescape_value() {
                                if ak == b"objectid" {
                                    comp_oid = Some(val.into_owned());
                                } else if ak == b"path" {
                                    uses_production_ext = true;
                                    comp_path = Some(norm_zip_path(&val));
                                } else if ak == b"transform" {
                                    comp_tf = parse_transform(Some(&val));
                                }
                            }
                        }
                        if let Some(coid) = comp_oid {
                            if let Some(obj) = objects.get_mut(cur_oid) {
                                obj.components.push(ComponentRef {
                                    object_id: coid,
                                    path: comp_path,
                                    transform: comp_tf,
                                });
                            }
                        }
                    }
                } else if local == b"build" {
                    in_build = true;
                } else if local == b"item" && in_build {
                    let mut oid = None;
                    let mut path = None;
                    let mut tf = IDENTITY_M34;
                    let mut printable = true;
                    for attr in e.attributes().flatten() {
                        let ak = local_name_bytes(attr.key.as_ref());
                        if let Ok(val) = attr.unescape_value() {
                            if ak == b"objectid" {
                                oid = Some(val.into_owned());
                            } else if ak == b"path" {
                                uses_production_ext = true;
                                path = Some(norm_zip_path(&val));
                            } else if ak == b"transform" {
                                tf = parse_transform(Some(&val));
                            } else if ak == b"printable" {
                                printable = val.trim() != "0";
                            }
                        }
                    }
                    if let Some(object_id) = oid {
                        build_items.push(BuildItem {
                            object_id,
                            path,
                            transform: tf,
                            printable,
                        });
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let qn = e.name();
                let local = local_name_bytes(qn.as_ref());
                if local == b"object" {
                    active_obj_id = None;
                } else if local == b"basematerials" || local == b"colorgroup" {
                    active_group = None;
                } else if local == b"build" {
                    in_build = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("XML parse error in .model skeleton: {e}")),
            _ => {}
        }
        buf.clear();
    }

    Ok(ModelFileData {
        groups,
        unit_scale,
        uses_production_ext,
        objects,
        object_order,
        build_items,
        meshes,
    })
}

fn parse_model_settings(
    archive: &mut ZipArchive<BufReader<File>>,
    zip_lookup: &HashMap<String, String>,
) -> (HashMap<String, ObjectMeta>, HashMap<String, String>) {
    let mut obj_meta: HashMap<String, ObjectMeta> = HashMap::new();
    let mut part_names: HashMap<String, String> = HashMap::new();

    let Some(actual) = zip_lookup.get("metadata/model_settings.config") else {
        return (obj_meta, part_names);
    };
    let Ok(mut entry) = archive.by_name(actual) else {
        return (obj_meta, part_names);
    };
    let mut raw = Vec::new();
    if entry.read_to_end(&mut raw).is_err() {
        return (obj_meta, part_names);
    }

    let mut reader = Reader::from_reader(raw.as_slice());
    reader.config_mut().trim_text(true);
    let mut buf = Vec::new();

    let mut cur_obj_id: Option<String> = None;
    let mut cur_part_id: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let qn = e.name();
                let local = local_name_bytes(qn.as_ref());
                if local == b"object" {
                    cur_obj_id = None;
                    for attr in e.attributes().flatten() {
                        if local_name_bytes(attr.key.as_ref()) == b"id" {
                            if let Ok(v) = attr.unescape_value() {
                                let oid = v.into_owned();
                                obj_meta.entry(oid.clone()).or_default();
                                cur_obj_id = Some(oid);
                            }
                        }
                    }
                } else if local == b"part" {
                    let mut pid = None;
                    let mut subtype = "normal_part".to_string();
                    for attr in e.attributes().flatten() {
                        let ak = local_name_bytes(attr.key.as_ref());
                        if let Ok(v) = attr.unescape_value() {
                            if ak == b"id" {
                                pid = Some(v.into_owned());
                            } else if ak == b"subtype" {
                                subtype = v.into_owned();
                            }
                        }
                    }
                    if let (Some(ref oid), Some(part_id)) = (&cur_obj_id, pid) {
                        if let Some(om) = obj_meta.get_mut(oid) {
                            om.parts.insert(
                                part_id.clone(),
                                PartMeta {
                                    subtype,
                                    name: None,
                                    extruder: None,
                                },
                            );
                        }
                        cur_part_id = Some(part_id);
                    }
                } else if local == b"metadata" {
                    let mut key = None;
                    let mut val = None;
                    for attr in e.attributes().flatten() {
                        let ak = local_name_bytes(attr.key.as_ref());
                        if let Ok(v) = attr.unescape_value() {
                            if ak == b"key" {
                                key = Some(v.into_owned());
                            } else if ak == b"value" {
                                val = Some(v.into_owned());
                            }
                        }
                    }
                    if let (Some(k), Some(v), Some(ref oid)) = (key, val, &cur_obj_id) {
                        if let Some(om) = obj_meta.get_mut(oid) {
                            if let Some(ref pid) = cur_part_id {
                                if let Some(pm) = om.parts.get_mut(pid) {
                                    if k == "name" {
                                        part_names.insert(pid.clone(), v.clone());
                                        pm.name = Some(v);
                                    } else if k == "extruder" {
                                        pm.extruder = Some(v);
                                    }
                                }
                            } else if k == "name" {
                                om.name = Some(v);
                            } else if k == "extruder" {
                                om.extruder = Some(v);
                            }
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let qn = e.name();
                let local = local_name_bytes(qn.as_ref());
                if local == b"part" {
                    cur_part_id = None;
                } else if local == b"object" {
                    cur_obj_id = None;
                    cur_part_id = None;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    (obj_meta, part_names)
}

fn transform_vertices(
    vx: &[f64],
    vy: &[f64],
    vz: &[f64],
    m: &[f64; 12],
    unit_scale: f64,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let is_identity = *m == IDENTITY_M34;
    if is_identity && (unit_scale - 1.0).abs() < 1e-12 {
        return (vx.to_vec(), vy.to_vec(), vz.to_vec());
    }
    if is_identity {
        let s = unit_scale;
        return (
            vx.iter().map(|&x| x * s).collect(),
            vy.iter().map(|&y| y * s).collect(),
            vz.iter().map(|&z| z * s).collect(),
        );
    }

    let m00 = m[0] * unit_scale;
    let m01 = m[1] * unit_scale;
    let m02 = m[2] * unit_scale;
    let m10 = m[3] * unit_scale;
    let m11 = m[4] * unit_scale;
    let m12 = m[5] * unit_scale;
    let m20 = m[6] * unit_scale;
    let m21 = m[7] * unit_scale;
    let m22 = m[8] * unit_scale;
    let m30 = m[9] * unit_scale;
    let m31 = m[10] * unit_scale;
    let m32 = m[11] * unit_scale;

    let n = vx.len();
    let mut tx = Vec::with_capacity(n);
    let mut ty = Vec::with_capacity(n);
    let mut tz = Vec::with_capacity(n);
    for i in 0..n {
        let x = vx[i];
        let y = vy[i];
        let z = vz[i];
        tx.push(x * m00 + y * m10 + z * m20 + m30);
        ty.push(x * m01 + y * m11 + z * m21 + m31);
        tz.push(x * m02 + y * m12 + z * m22 + m32);
    }
    (tx, ty, tz)
}

struct Loaded3mf {
    schema_format: String,
    instances: Vec<BodyInstance>,
    has_model_settings: bool,
    /// `#RRGGBB` per slot (index = slot - 1); "" when unknown. Only filled for full loads.
    palette: Vec<String>,
}

/// Slot (1-based) of `hex` in `palette`, appending it when new.
fn palette_slot(palette: &mut Vec<String>, hex: &str) -> u16 {
    if let Some(p) = palette.iter().position(|h| h.eq_ignore_ascii_case(hex)) {
        return p as u16 + 1;
    }
    palette.push(hex.to_ascii_uppercase());
    palette.len().min(u16::MAX as usize) as u16
}

fn load_3mf_instances(
    path: &Path,
    target_sample_per_model: Option<usize>,
) -> Result<Loaded3mf, String> {
    let file = File::open(path).map_err(|e| format!("Cannot open 3MF {}: {e}", path.display()))?;
    let reader = BufReader::new(file);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| format!("Invalid 3MF ZIP archive {}: {e}", path.display()))?;

    let mut namelist = Vec::with_capacity(archive.len());
    let mut zip_lookup: HashMap<String, String> = HashMap::with_capacity(archive.len());
    for i in 0..archive.len() {
        if let Ok(f) = archive.by_index(i) {
            let name = f.name().to_string();
            zip_lookup.insert(norm_zip_path(&name).to_lowercase(), name.clone());
            namelist.push(name);
        }
    }

    let primary_model = if let Some(m) = zip_lookup.get("3d/3dmodel.model") {
        m.clone()
    } else if let Some(m) = zip_lookup.get("3d/model.model") {
        m.clone()
    } else {
        let mut models: Vec<String> = namelist
            .iter()
            .filter(|n| n.to_lowercase().ends_with(".model"))
            .cloned()
            .collect();
        if models.is_empty() {
            return Err(format!(
                "No .model XML found inside 3MF archive: {}",
                path.display()
            ));
        }
        models.sort_by_key(|s| (s.matches('/').count(), s.len()));
        models[0].clone()
    };

    let (obj_meta, part_names) = parse_model_settings(&mut archive, &zip_lookup);

    let mut palette: Vec<String> = Vec::new();
    if target_sample_per_model.is_none() {
        if let Some(actual) = zip_lookup.get("metadata/project_settings.config") {
            if let Ok(mut entry) = archive.by_name(actual) {
                let mut raw = Vec::new();
                if entry.read_to_end(&mut raw).is_ok() {
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&raw) {
                        if let Some(arr) = v.get("filament_colour").and_then(|a| a.as_array()) {
                            palette = arr
                                .iter()
                                .map(|c| {
                                    c.as_str()
                                        .unwrap_or("")
                                        .trim()
                                        .chars()
                                        .take(7)
                                        .collect::<String>()
                                        .to_ascii_uppercase()
                                })
                                .collect();
                        }
                    }
                }
            }
        }
    }

    let mut model_cache: HashMap<String, ModelFileData> = HashMap::new();
    let load_model = |member: &str,
                          archive: &mut ZipArchive<BufReader<File>>,
                          cache: &mut HashMap<String, ModelFileData>|
     -> Result<String, String> {
        let norm = norm_zip_path(member).to_lowercase();
        let actual = zip_lookup
            .get(&norm)
            .cloned()
            .unwrap_or_else(|| member.to_string());
        if !cache.contains_key(&actual) {
            let mut entry = archive
                .by_name(&actual)
                .map_err(|e| format!("Missing model entry '{actual}' in 3MF: {e}"))?;
            let mut raw = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut raw)
                .map_err(|e| format!("Failed reading '{actual}': {e}"))?;
            let parsed = parse_model_file(&raw, target_sample_per_model)?;
            cache.insert(actual.clone(), parsed);
        }
        Ok(actual)
    };

    let primary_actual = load_model(&primary_model, &mut archive, &mut model_cache)?;
    let mut uses_production_ext = model_cache[&primary_actual].uses_production_ext
        || namelist
            .iter()
            .any(|n| n.to_lowercase().contains("/objects/") && n.to_lowercase().ends_with(".model"));

    let mut instances: Vec<BodyInstance> = Vec::new();

    #[allow(clippy::too_many_arguments)]
    fn resolve_object(
        model_path: &str,
        oid: &str,
        parent_transform: [f64; 12],
        build_obj_id: &str,
        depth: usize,
        archive: &mut ZipArchive<BufReader<File>>,
        zip_lookup: &HashMap<String, String>,
        model_cache: &mut HashMap<String, ModelFileData>,
        obj_meta: &HashMap<String, ObjectMeta>,
        part_names: &HashMap<String, String>,
        target_sample: Option<usize>,
        uses_production_ext: &mut bool,
        instances: &mut Vec<BodyInstance>,
        palette: &mut Vec<String>,
    ) -> Result<(), String> {
        if depth > 16 {
            return Ok(());
        }
        let norm = norm_zip_path(model_path).to_lowercase();
        let actual = zip_lookup
            .get(&norm)
            .cloned()
            .unwrap_or_else(|| model_path.to_string());
        if !model_cache.contains_key(&actual) {
            let Ok(mut entry) = archive.by_name(&actual) else {
                return Ok(());
            };
            let mut raw = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut raw)
                .map_err(|e| format!("Failed reading '{actual}': {e}"))?;
            let parsed = parse_model_file(&raw, target_sample)?;
            model_cache.insert(actual.clone(), parsed);
        }

        let om = obj_meta.get(build_obj_id);
        let pmeta = om.and_then(|m| m.parts.get(oid));
        if let Some(pm) = pmeta {
            if matches!(
                pm.subtype.as_str(),
                "negative_part" | "modifier_part" | "support_blocker" | "support_enforcer"
            ) {
                return Ok(());
            }
        }

        let (components, obj_name, m_unit, obj_hex) = {
            let mf = &model_cache[&actual];
            let Some(skel) = mf.objects.get(oid) else {
                return Ok(());
            };
            let hex = skel
                .pid
                .as_ref()
                .and_then(|p| mf.groups.get(p))
                .and_then(|g| g.get(skel.pindex))
                .cloned();
            (skel.components.clone(), skel.name.clone(), mf.unit_scale, hex)
        };

        if !components.is_empty() {
            for comp in components {
                let next_model = if let Some(ref p) = comp.path {
                    *uses_production_ext = true;
                    p.clone()
                } else {
                    actual.clone()
                };
                let combined = compose_transform(comp.transform, parent_transform);
                resolve_object(
                    &next_model,
                    &comp.object_id,
                    combined,
                    build_obj_id,
                    depth + 1,
                    archive,
                    zip_lookup,
                    model_cache,
                    obj_meta,
                    part_names,
                    target_sample,
                    uses_production_ext,
                    instances,
                    palette,
                )?;
            }
            return Ok(());
        }

        let Some(parsed) = model_cache[&actual].meshes.get(oid) else {
            return Ok(());
        };
        if parsed.exact_tris == 0 || parsed.vx.is_empty() {
            return Ok(());
        }

        let (tx, ty, tz) = transform_vertices(
            &parsed.vx,
            &parsed.vy,
            &parsed.vz,
            &parent_transform,
            m_unit,
        );
        let det = transform_det3(&parent_transform);
        let name = pmeta
            .and_then(|p| p.name.clone())
            .or_else(|| parsed.name.clone())
            .or(obj_name)
            .or_else(|| om.and_then(|m| m.name.clone()))
            .or_else(|| part_names.get(oid).cloned())
            .unwrap_or_else(|| format!("body_{oid}"));
        let extruder = pmeta
            .and_then(|p| p.extruder.clone())
            .or_else(|| om.and_then(|m| m.extruder.clone()));

        let default_color = match extruder.as_deref().and_then(|e| e.trim().parse::<u16>().ok()) {
            Some(e) if e > 0 => e,
            _ => obj_hex
                .as_deref()
                .filter(|h| !h.is_empty())
                .map_or(1, |h| palette_slot(palette, h)),
        };
        let tri_colors: Vec<u16> = if !parsed.tri_colors.is_empty() || !parsed.tri_pidp.is_empty() {
            let groups = &model_cache[&actual].groups;
            (0..parsed.tris.len())
                .map(|i| {
                    let s = parsed.tri_colors.get(i).copied().unwrap_or(0);
                    if s != 0 {
                        return s;
                    }
                    match parsed.tri_pidp.get(i) {
                        Some(&(p, ix)) if p != u32::MAX => groups
                            .get(&p.to_string())
                            .and_then(|g| g.get(ix as usize))
                            .filter(|h| !h.is_empty())
                            .map_or(default_color, |h| palette_slot(palette, h)),
                        _ => default_color,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        instances.push(BodyInstance {
            build_object_id: build_obj_id.to_string(),
            object_id: oid.to_string(),
            name,
            extruder,
            vx: tx,
            vy: ty,
            vz: tz,
            tris: parsed.tris.clone(),
            exact_tris: parsed.exact_tris,
            step: parsed.step,
            flip_winding: det < 0.0,
            has_paint_color: parsed.has_paint_color,
            paint_colors: parsed.paint_colors.clone(),
            tri_colors,
            default_color,
        });
        Ok(())
    }

    let build_items = model_cache[&primary_actual].build_items.clone();
    if !build_items.is_empty() {
        let printable_items: Vec<&BuildItem> =
            build_items.iter().filter(|it| it.printable).collect();
        let active: Vec<&BuildItem> = if !printable_items.is_empty() {
            printable_items
        } else {
            build_items.iter().collect()
        };
        for it in active {
            let target_model = if let Some(ref p) = it.path {
                uses_production_ext = true;
                p.clone()
            } else {
                primary_actual.clone()
            };
            resolve_object(
                &target_model,
                &it.object_id,
                it.transform,
                &it.object_id,
                0,
                &mut archive,
                &zip_lookup,
                &mut model_cache,
                &obj_meta,
                &part_names,
                target_sample_per_model,
                &mut uses_production_ext,
                &mut instances,
                &mut palette,
            )?;
        }
    } else {
        let order = model_cache[&primary_actual].object_order.clone();
        for oid in order {
            resolve_object(
                &primary_actual,
                &oid,
                IDENTITY_M34,
                &oid,
                0,
                &mut archive,
                &zip_lookup,
                &mut model_cache,
                &obj_meta,
                &part_names,
                target_sample_per_model,
                &mut uses_production_ext,
                &mut instances,
                &mut palette,
            )?;
        }
    }

    Ok(Loaded3mf {
        palette,
        schema_format: if uses_production_ext {
            "production_extension".to_string()
        } else {
            "standard".to_string()
        },
        instances,
        has_model_settings: !obj_meta.is_empty(),
    })
}

#[derive(Clone, Copy)]
struct CellHit {
    z: f64,
    nz_dir: i8,
    body_idx: usize,
}

#[inline]
fn add_cell_hit(cell_hits: &mut [Vec<CellHit>], idx: usize, z_val: f64, nz_dir: i8, body_idx: usize) {
    let lst = &mut cell_hits[idx];
    for h in lst.iter() {
        if h.body_idx == body_idx && h.nz_dir == nz_dir && (h.z - z_val).abs() < 0.20 {
            return;
        }
    }
    if lst.len() < 32 {
        lst.push(CellHit {
            z: z_val,
            nz_dir,
            body_idx,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_tri_to_grid(
    x0: f64,
    y0: f64,
    z0: f64,
    x1: f64,
    y1: f64,
    z1: f64,
    x2: f64,
    y2: f64,
    z2: f64,
    nz: f64,
    body_idx: usize,
    gx0: f64,
    gy0: f64,
    inv_cell: f64,
    nx: usize,
    ny: usize,
    occ: &mut [u8],
    cell_hits: &mut [Vec<CellHit>],
) {
    let min_x = x0.min(x1).min(x2);
    let max_x = x0.max(x1).max(x2);
    let min_y = y0.min(y1).min(y2);
    let max_y = y0.max(y1).max(y2);

    let ix0 = (((min_x - gx0) * inv_cell).floor() as isize).clamp(0, (nx - 1) as isize) as usize;
    let ix1 = (((max_x - gx0) * inv_cell).floor() as isize).clamp(0, (nx - 1) as isize) as usize;
    let iy0 = (((min_y - gy0) * inv_cell).floor() as isize).clamp(0, (ny - 1) as isize) as usize;
    let iy1 = (((max_y - gy0) * inv_cell).floor() as isize).clamp(0, (ny - 1) as isize) as usize;

    let nz_dir: i8 = if nz > 0.15 {
        1
    } else if nz < -0.15 {
        -1
    } else {
        0
    };
    let zc = (z0 + z1 + z2) * (1.0 / 3.0);

    // Fast O(1) path for tiny triangles
    if ix0 == ix1 && iy0 == iy1 {
        let idx = iy0 * nx + ix0;
        occ[idx] = 1;
        if nz_dir != 0 {
            add_cell_hit(cell_hits, idx, zc, nz_dir, body_idx);
        }
        return;
    }

    let dx1 = x1 - x0;
    let dy1 = y1 - y0;
    let dx2 = x2 - x0;
    let dy2 = y2 - y0;
    let denom = dx1 * dy2 - dy1 * dx2;
    if denom.abs() < 1e-10 {
        let cx = (x0 + x1 + x2) * (1.0 / 3.0);
        let cy = (y0 + y1 + y2) * (1.0 / 3.0);
        let cix = (((cx - gx0) * inv_cell).floor() as isize).clamp(0, (nx - 1) as isize) as usize;
        let ciy = (((cy - gy0) * inv_cell).floor() as isize).clamp(0, (ny - 1) as isize) as usize;
        occ[ciy * nx + cix] = 1;
        return;
    }

    let inv_denom = 1.0 / denom;
    let cell = 1.0 / inv_cell;
    let dz1 = z1 - z0;
    let dz2 = z2 - z0;

    let span_cells = (ix1 - ix0 + 1) * (iy1 - iy0 + 1);
    let max_cells_per_tri = 8000usize;
    let rstep = if span_cells <= max_cells_per_tri {
        1
    } else {
        ((span_cells as f64 / max_cells_per_tri as f64).sqrt() as usize).max(1)
    };

    let eps = -1e-4;
    let mut iy = iy0;
    while iy <= iy1 {
        let py = gy0 + (iy as f64 + 0.5) * cell;
        let ry = py - y0;
        let row_off = iy * nx;
        let mut ix = ix0;
        while ix <= ix1 {
            let px = gx0 + (ix as f64 + 0.5) * cell;
            let rx = px - x0;
            let u = (rx * dy2 - ry * dx2) * inv_denom;
            if u >= eps && u <= 1.0 - eps {
                let v = (dx1 * ry - dy1 * rx) * inv_denom;
                if v >= eps && u + v <= 1.0 - eps {
                    let idx = row_off + ix;
                    occ[idx] = 1;
                    if nz_dir != 0 {
                        let z_val = z0 + u * dz1 + v * dz2;
                        add_cell_hit(cell_hits, idx, z_val, nz_dir, body_idx);
                    }
                }
            }
            ix += rstep;
        }
        iy += rstep;
    }
}

#[allow(clippy::too_many_arguments)]
fn check_mating_and_below(
    ix: usize,
    iy: usize,
    cz: f64,
    body_idx: usize,
    cell_hits: &[Vec<CellHit>],
    body_bboxes: &[(f64, f64, f64, f64, f64, f64)],
    cx: f64,
    cy: f64,
    nx: usize,
    ny: usize,
) -> (bool, bool) {
    let mating_tol = 0.45;
    let mut is_mating = false;
    let mut has_below = false;

    let mut coords = [(0usize, 0usize); 5];
    let mut n_coords = 1usize;
    coords[0] = (ix, iy);
    if ix > 0 {
        coords[n_coords] = (ix - 1, iy);
        n_coords += 1;
    }
    if ix + 1 < nx {
        coords[n_coords] = (ix + 1, iy);
        n_coords += 1;
    }
    if iy > 0 {
        coords[n_coords] = (ix, iy - 1);
        n_coords += 1;
    }
    if iy + 1 < ny {
        coords[n_coords] = (ix, iy + 1);
        n_coords += 1;
    }

    let mut other_body_hits: HashMap<usize, Vec<(f64, i8)>> = HashMap::new();
    for h in &cell_hits[iy * nx + ix] {
        if h.z < cz - mating_tol {
            has_below = true;
        }
        if h.body_idx != body_idx {
            other_body_hits
                .entry(h.body_idx)
                .or_default()
                .push((h.z, h.nz_dir));
        }
    }

    if other_body_hits.is_empty() && body_bboxes.len() > 1 {
        for &(qx, qy) in &coords[1..n_coords] {
            for h in &cell_hits[qy * nx + qx] {
                if h.body_idx != body_idx {
                    other_body_hits
                        .entry(h.body_idx)
                        .or_default()
                        .push((h.z, h.nz_dir));
                }
            }
        }
    }

    for hlist in other_body_hits.values() {
        // Case 1: Flush contact — other body has an upward surface right at cz
        if hlist
            .iter()
            .any(|&(hz, hdir)| hdir > 0 && (hz - cz).abs() <= mating_tol)
        {
            is_mating = true;
            break;
        }

        // Case 2: Embedded inside other body
        let above_up = hlist
            .iter()
            .any(|&(hz, hdir)| hz >= cz - mating_tol && hdir > 0);
        let below_dn = hlist
            .iter()
            .any(|&(hz, hdir)| hz <= cz + mating_tol && hdir < 0);
        if above_up && below_dn {
            let max_up_below = hlist
                .iter()
                .filter(|&&(hz, hdir)| hdir > 0 && hz < cz - mating_tol)
                .map(|&(hz, _)| hz)
                .fold(f64::NEG_INFINITY, f64::max);
            let max_dn_below = hlist
                .iter()
                .filter(|&&(hz, hdir)| hdir < 0 && hz <= cz + mating_tol)
                .map(|&(hz, _)| hz)
                .fold(f64::NEG_INFINITY, f64::max);
            if max_up_below.is_infinite() || (!max_dn_below.is_infinite() && max_dn_below >= max_up_below) {
                is_mating = true;
                break;
            }
        }
    }

    // Fallback bounding-box guard for sparse-sampled huge meshes if multi-body
    if !is_mating && body_bboxes.len() > 1 && other_body_hits.is_empty() {
        for (hb, &(bx0, bx1, by0, by1, _bz0, bz1)) in body_bboxes.iter().enumerate() {
            if hb == body_idx {
                continue;
            }
            if bx0 <= cx && cx <= bx1 && by0 <= cy && cy <= by1 && (bz1 - cz).abs() <= 0.25 {
                for &(qx, qy) in &coords[..n_coords] {
                    if cell_hits[qy * nx + qx].iter().any(|h| h.body_idx == hb) {
                        is_mating = true;
                        break;
                    }
                }
            }
            if is_mating {
                break;
            }
        }
    }

    (is_mating, has_below)
}

fn analyze_thin_features(occ: &[u8], nx: usize, ny: usize, cell: f64) -> (f64, f64, bool, f64) {
    let mut occ_count: usize = 0;
    let mut exposed_edges: usize = 0;

    let mut h_run = vec![0u16; nx * ny];
    for iy in 0..ny {
        let row_off = iy * nx;
        let mut ix = 0;
        while ix < nx {
            if occ[row_off + ix] != 0 {
                let start = ix;
                while ix < nx && occ[row_off + ix] != 0 {
                    ix += 1;
                }
                let length = ix - start;
                occ_count += length;
                let l16 = length.min(u16::MAX as usize) as u16;
                for k in start..ix {
                    h_run[row_off + k] = l16;
                }
            } else {
                ix += 1;
            }
        }
    }

    if occ_count == 0 {
        return (0.0, 0.0, false, 0.0);
    }

    let mut thin_fin_cells: usize = 0;
    let mut local_widths: Vec<usize> = Vec::with_capacity(occ_count);
    let max_thin_cells = ((3.2 / cell).round() as usize).max(1);

    for ix in 0..nx {
        let mut iy = 0;
        while iy < ny {
            if occ[iy * nx + ix] != 0 {
                let start = iy;
                while iy < ny && occ[iy * nx + ix] != 0 {
                    iy += 1;
                }
                let v_len = iy - start;
                for k in start..iy {
                    let cidx = k * nx + ix;
                    let h_len = h_run[cidx] as usize;
                    if ix == 0 || occ[cidx - 1] == 0 {
                        exposed_edges += 1;
                    }
                    if ix + 1 == nx || occ[cidx + 1] == 0 {
                        exposed_edges += 1;
                    }
                    if k == 0 || occ[cidx - nx] == 0 {
                        exposed_edges += 1;
                    }
                    if k + 1 == ny || occ[cidx + nx] == 0 {
                        exposed_edges += 1;
                    }

                    let (w_min, w_max) = if h_len < v_len {
                        (h_len, v_len)
                    } else {
                        (v_len, h_len)
                    };
                    if w_max >= 2 {
                        local_widths.push(w_min);
                    }
                    let min_elong = ((w_min as f64 * 3.5) as usize).max(4);
                    if w_min <= max_thin_cells && w_max >= min_elong {
                        thin_fin_cells += 1;
                    }
                }
            } else {
                iy += 1;
            }
        }
    }

    let footprint_area_mm2 = occ_count as f64 * cell * cell;
    let perimeter_mm = exposed_edges as f64 * cell;
    let p_to_a = perimeter_mm / footprint_area_mm2.max(1e-6);

    let thin_fin_ratio = thin_fin_cells as f64 / occ_count.max(1) as f64;
    let has_thin_teeth_or_fins =
        thin_fin_ratio >= 0.12 || (thin_fin_ratio >= 0.07 && p_to_a >= 0.18);

    let est_min_mm = if !local_widths.is_empty() {
        local_widths.sort_unstable();
        let p10_idx = ((local_widths.len() as f64 * 0.10) as usize).min(local_widths.len() - 1);
        (local_widths[p10_idx] as f64 * cell).max(cell)
    } else {
        footprint_area_mm2.sqrt()
    };

    (footprint_area_mm2, p_to_a, has_thin_teeth_or_fins, est_min_mm)
}

fn split_alnum_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn infer_color_group(inst: &BodyInstance, has_model_settings: bool) -> String {
    if let Some(ref ext) = inst.extruder {
        return format!("ext_{ext}");
    }
    let name = inst.name.trim();
    let tokens = split_alnum_tokens(name);
    for tok in tokens.iter().rev() {
        if COLOR_TOKENS.contains(&tok.as_str()) {
            return format!("color_{tok}");
        }
    }
    let lower = name.to_lowercase();
    let has_sep_after = |prefix: &str| -> bool {
        if let Some(rest) = lower.strip_prefix(prefix) {
            rest.starts_with('_') || rest.starts_with('-') || rest.starts_with(' ')
        } else {
            false
        }
    };
    for p in ["text", "letter", "char", "font", "label", "logo"] {
        if has_sep_after(p) {
            return "group_text".to_string();
        }
    }
    for p in ["eye", "cheek", "blush", "dot", "stud", "rivet"] {
        if has_sep_after(p) {
            return format!("group_{p}");
        }
    }
    if has_model_settings {
        return "ext_1".to_string();
    }
    format!("body_{}_{}", inst.build_object_id, inst.object_id)
}

fn analyze_colors(
    instances: &[BodyInstance],
    body_bboxes: &[(f64, f64, f64, f64, f64, f64)],
    has_model_settings: bool,
    layer_height_est: f64,
    flat_top_ratio: f64,
    bed_contact_ratio: f64,
    bbox_z: f64,
) -> ColorAnalysis {
    let has_paint = instances.iter().any(|i| i.has_paint_color);
    let mut all_paint_tokens: HashSet<&str> = HashSet::new();
    for inst in instances {
        for c in &inst.paint_colors {
            all_paint_tokens.insert(c.as_str());
        }
    }

    let n = instances.len();
    let mut xy_disjoint = true;
    let mut min_xy_gap = f64::INFINITY;
    for i in 0..n {
        let (ax0, ax1, ay0, ay1, _, _) = body_bboxes[i];
        for &(bx0, bx1, by0, by1, _, _) in &body_bboxes[i + 1..n] {
            let gx = (ax0 - bx1).max(bx0 - ax1).max(0.0);
            let gy = (ay0 - by1).max(by0 - ay1).max(0.0);
            let gap = gx.hypot(gy);
            if gap < 0.5 {
                xy_disjoint = false;
            }
            if gap < min_xy_gap {
                min_xy_gap = gap;
            }
        }
    }

    let explicit_extruders: HashSet<&str> = instances
        .iter()
        .filter_map(|i| i.extruder.as_deref())
        .collect();
    let mut explicit_color_names: HashSet<String> = HashSet::new();
    for inst in instances {
        for tok in split_alnum_tokens(&inst.name) {
            if COLOR_TOKENS.contains(&tok.as_str()) {
                explicit_color_names.insert(tok);
            }
        }
    }

    let mut groups: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    for (inst, &(_, _, _, _, z0, z1)) in instances.iter().zip(body_bboxes.iter()) {
        let g = infer_color_group(inst, has_model_settings);
        groups.entry(g).or_default().push((z0, z1));
    }

    let group_z_ranges: Vec<(String, f64, f64)> = groups
        .into_iter()
        .map(|(g, spans)| {
            let zmin = spans.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
            let zmax = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
            (g, zmin, zmax)
        })
        .collect();

    let color_count = if has_paint {
        2usize
            .max(all_paint_tokens.len() + 1)
            .max(explicit_extruders.len())
    } else if !explicit_extruders.is_empty() {
        explicit_extruders.len()
    } else if explicit_color_names.len() >= 2 {
        explicit_color_names.len()
    } else if n >= 2 && !xy_disjoint {
        group_z_ranges.len()
    } else if n >= 2 && xy_disjoint && explicit_color_names.is_empty() {
        1
    } else {
        group_z_ranges.len().max(1)
    };

    let mut z_overlap_spans_mm = 0.0f64;
    let mut estimated_swaps: u32 = 0;

    if color_count >= 2 {
        if has_paint && group_z_ranges.len() <= 1 {
            z_overlap_spans_mm = round_dec(bbox_z * 0.6, 2);
            estimated_swaps = (((z_overlap_spans_mm / layer_height_est.max(0.08))
                * (color_count - 1) as f64)
                .round() as u32)
                .max(2);
        } else {
            let mut events: Vec<(f64, i32)> = Vec::new();
            for &(_, z0, z1) in &group_z_ranges {
                if z1 - z0 > 0.16 {
                    events.push((z0 + 0.08, 1));
                    events.push((z1 - 0.08, -1));
                }
            }
            events.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let mut active: i32 = 0;
            let mut prev_z = 0.0f64;
            let mut swap_layer_weight = 0.0f64;
            for (z, delta) in events {
                if active >= 2 && z > prev_z {
                    let dz = z - prev_z;
                    z_overlap_spans_mm += dz;
                    swap_layer_weight += dz * (active - 1) as f64;
                }
                active += delta;
                prev_z = z;
            }
            if z_overlap_spans_mm < 0.2 {
                estimated_swaps = (group_z_ranges.len().saturating_sub(1) as u32).max(1);
            } else {
                let min_sw = group_z_ranges.len().saturating_sub(1) as u32;
                let calc = (swap_layer_weight / layer_height_est.max(0.08)).round() as u32;
                estimated_swaps = min_sw.max(calc);
            }
        }
    }

    let max_obj_z = body_bboxes
        .iter()
        .map(|b| b.5 - b.4)
        .fold(0.0f64, f64::max);
    let by_object_eligible =
        n >= 2 && xy_disjoint && !has_paint && max_obj_z <= 38.0 && min_xy_gap >= 64.0;

    let color_mode = if color_count <= 1 {
        estimated_swaps = 0;
        z_overlap_spans_mm = 0.0;
        "single"
    } else if by_object_eligible {
        estimated_swaps = (color_count.saturating_sub(1) as u32).max(1);
        "by-object"
    } else if z_overlap_spans_mm < 0.25 && !has_paint {
        "z-band"
    } else {
        "multicolor-cfs"
    };

    let recommend_face_down = (color_mode == "multicolor-cfs" || color_mode == "z-band")
        && bbox_z <= 10.0
        && flat_top_ratio >= 0.35
        && bed_contact_ratio >= 0.45
        && z_overlap_spans_mm <= 2.5;

    ColorAnalysis {
        color_mode: color_mode.to_string(),
        body_or_extruder_count: color_count,
        has_paint_color: has_paint,
        estimated_swaps,
        z_overlap_spans_mm: round_dec(z_overlap_spans_mm, 2),
        by_object_eligible,
        recommend_face_down,
    }
}

#[allow(clippy::too_many_arguments)]
fn classify_archetype(
    path: &Path,
    instances: &[BodyInstance],
    bbox_x: f64,
    bbox_y: f64,
    bbox_z: f64,
    volume_cm3: f64,
    footprint_area_mm2: f64,
    bed_contact_mm2: f64,
    bed_contact_ratio: f64,
    height_to_contact_ratio: f64,
    flat_top_total_mm2: f64,
    is_stepped_top: bool,
    is_curved_top: bool,
    overhangs: &OverhangMetrics,
    thin_features: &ThinFeatureMetrics,
    triangle_count: usize,
    hint_archetype: Option<Archetype>,
) -> Classification {
    if let Some(hint) = hint_archetype {
        return Classification {
            archetype: hint,
            confidence: 1.0,
            reasons: vec![format!("Explicit hint_archetype='{}' provided.", hint.as_str())],
        };
    }

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let grandparent = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut text_parts = vec![stem, grandparent];
    for inst in instances {
        text_parts.push(inst.name.to_lowercase());
    }
    let text_blob = text_parts.join(" ");
    let has_kw = |kws: &[&str]| kws.iter().any(|kw| text_blob.contains(kw));

    let body_count = instances.len();
    let max_xy = bbox_x.max(bbox_y);
    let bbox_vol_cm3 = ((bbox_x * bbox_y * bbox_z) / 1000.0).max(1e-6);
    let fill_ratio = volume_cm3 / bbox_vol_cm3;
    let flat_total_ratio = flat_top_total_mm2 / footprint_area_mm2.max(1e-6);
    let true_ov65 = overhangs.true_overhang_65_plus_mm2;
    let true_ov55 = overhangs.true_overhang_55_65_mm2;
    let mut reasons = Vec::new();

    // 1. Comb / thin-tooth flat parts
    if bbox_z <= 12.0
        && bed_contact_ratio >= 0.55
        && !overhangs.needs_support
        && (thin_features.has_thin_teeth_or_fins || has_kw(&["comb", "luoc", "peine"]))
    {
        if thin_features.has_thin_teeth_or_fins {
            reasons.push(format!(
                "Detected elongated thin teeth/fins (P/A={:.2}, min_feature={:.1}mm)",
                thin_features.perimeter_to_area_ratio, thin_features.estimated_min_feature_mm
            ));
        }
        if has_kw(&["comb", "luoc", "peine"]) {
            reasons.push("Comb keyword matched in model metadata/filename".to_string());
        }
        reasons.push(format!(
            "Flat XY orientation (Z={bbox_z:.1}mm, bed_contact_ratio={bed_contact_ratio:.2})"
        ));
        return Classification {
            archetype: Archetype::CombThinTeeth,
            confidence: 0.94,
            reasons,
        };
    }

    // 2. Mechanism / clicker
    if has_kw(&[
        "clicker",
        "switch",
        "mx_",
        "keycap",
        "fidget",
        "hinge",
        "latch",
        "gear",
        "mechanism",
    ]) {
        reasons.push("Mechanical/clicker keyword detected in model/body names".to_string());
        reasons.push(format!(
            "Compact mechanical envelope ({bbox_x:.1}x{bbox_y:.1}x{bbox_z:.1}mm, {body_count} bodies)"
        ));
        return Classification {
            archetype: Archetype::MechanismClicker,
            confidence: 0.90,
            reasons,
        };
    }

    // 3. Tall figurines, trophies, statues, busts
    if bbox_z >= 60.0
        && (is_curved_top
            || height_to_contact_ratio >= 1.8
            || triangle_count >= 150_000
            || has_kw(&[
                "trophy",
                "figurine",
                "statue",
                "bust",
                "figure",
                "character",
                "doll",
                "holder",
            ]))
    {
        reasons.push(format!(
            "Tall 3D sculptural profile (Z={bbox_z:.1}mm, height/contact={height_to_contact_ratio:.2})"
        ));
        if is_curved_top {
            reasons.push("Curved/sculpted upper surfaces detected".to_string());
        }
        if overhangs.needs_support {
            reasons.push(format!(
                "Organic/sculpted overhangs ({true_ov65:.0}mm² >=65°, {true_ov55:.0}mm² 55-65°)"
            ));
        }
        return Classification {
            archetype: Archetype::FigurineTrophy,
            confidence: 0.91,
            reasons,
        };
    }

    // 4. Flat keychains / badges / emblems
    if bbox_z <= 12.0
        && bed_contact_ratio >= 0.45
        && true_ov65 < (0.06 * footprint_area_mm2).max(25.0)
    {
        reasons.push(format!(
            "Low-profile flat part (Z={bbox_z:.1}mm, bed_contact_ratio={bed_contact_ratio:.2})"
        ));
        if overhangs.mating_filtered_mm2 > 10.0 {
            reasons.push(format!(
                "Filtered {:.0}mm² multi-body mating faces (true >=65° overhang {true_ov65:.1}mm²)",
                overhangs.mating_filtered_mm2
            ));
        }
        if is_stepped_top {
            reasons.push("Stepped/raised relief text or multi-level top detected".to_string());
        }
        return Classification {
            archetype: Archetype::KeychainFlat,
            confidence: 0.92,
            reasons,
        };
    }

    // 5. Functional cases / enclosures
    if has_kw(&[
        "case",
        "enclosure",
        "housing",
        "shell",
        "cover",
        "box",
        "magsafe",
        "tray",
    ]) || ((12.0..=75.0).contains(&bbox_z)
        && bed_contact_ratio >= 0.45
        && flat_total_ratio >= 0.40
        && fill_ratio <= 0.65
        && !is_curved_top)
    {
        reasons.push(format!(
            "Geometric enclosure profile ({bbox_x:.1}x{bbox_y:.1}x{bbox_z:.1}mm, bed_contact_ratio={bed_contact_ratio:.2}, fill_ratio={fill_ratio:.2})"
        ));
        if flat_total_ratio >= 0.40 {
            reasons.push(format!(
                "Flat functional rims/floors ({flat_top_total_mm2:.0}mm² horizontal upward faces)"
            ));
        }
        return Classification {
            archetype: Archetype::FunctionalCase,
            confidence: 0.89,
            reasons,
        };
    }

    // 6. Structural brackets / mounts / clips / spools
    if has_kw(&[
        "bracket", "mount", "clamp", "hook", "stand", "spool", "scraper", "clip", "adapter",
    ]) {
        reasons.push("Structural/mounting functional geometry detected".to_string());
        reasons.push(format!("Envelope {bbox_x:.1}x{bbox_y:.1}x{bbox_z:.1}mm"));
        return Classification {
            archetype: Archetype::StructuralBracket,
            confidence: 0.86,
            reasons,
        };
    }

    // 7. 3D puffy charms
    if bbox_z > 12.0
        && bbox_z <= 65.0
        && max_xy <= 85.0
        && (is_curved_top
            || bed_contact_ratio < 0.25
            || has_kw(&["charm", "keychain", "cloud", "pendant"]))
    {
        reasons.push(format!(
            "Compact 3D curved charm ({bbox_x:.1}x{bbox_y:.1}x{bbox_z:.1}mm, bed_contact={bed_contact_mm2:.1}mm², ratio={bed_contact_ratio:.2})"
        ));
        if is_curved_top {
            reasons.push("Curved organic top surfaces".to_string());
        }
        return Classification {
            archetype: Archetype::Charm3d,
            confidence: 0.88,
            reasons,
        };
    }

    // 8. Fine-detail kits / micro parts / crowns / jewelry
    if thin_features.estimated_min_feature_mm <= 2.2
        || (body_count >= 4 && bbox_z <= 45.0)
        || bbox_x.max(bbox_y).max(bbox_z) <= 45.0
        || has_kw(&["crown", "mini", "ring", "jewelry", "button", "detail"])
    {
        reasons.push(format!(
            "Fine-detail part/kit (min_feature≈{:.1}mm, {body_count} bodies, Z={bbox_z:.1}mm)",
            thin_features.estimated_min_feature_mm
        ));
        return Classification {
            archetype: Archetype::FineDetail,
            confidence: 0.84,
            reasons,
        };
    }

    if is_curved_top {
        reasons.push("Curved 3D display geometry fallback".to_string());
        Classification {
            archetype: Archetype::FigurineTrophy,
            confidence: 0.72,
            reasons,
        }
    } else {
        reasons.push("Geometric functional part fallback".to_string());
        Classification {
            archetype: Archetype::FunctionalCase,
            confidence: 0.70,
            reasons,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_recommendations(
    archetype: Archetype,
    material: &str,
    nozzle: f64,
    bbox_z: f64,
    bed_contact_mm2: f64,
    bed_contact_ratio: f64,
    height_to_contact_ratio: f64,
    flat_top_zmax_mm2: f64,
    flat_top_ratio: f64,
    is_stepped_top: bool,
    is_curved_top: bool,
    overhangs: &OverhangMetrics,
    thin_features: &ThinFeatureMetrics,
    color_analysis: &ColorAnalysis,
    mesh_bloat: bool,
    triangle_count: usize,
    body_count: usize,
    footprint_area_mm2: f64,
) -> SlicingRecommendations {
    let mat = material.trim().to_uppercase();
    let is_pla_ironable = mat.contains("PLA") && !mat.contains("SILK");
    let is_silk = mat.contains("SILK");
    let is_petg = mat.contains("PETG");
    let is_tpu = mat.contains("TPU");

    let mut warnings: Vec<String> = Vec::new();

    // 1. Layer height
    let lh = if (nozzle - 0.4).abs() < 0.05 {
        match archetype {
            Archetype::FineDetail => 0.12,
            Archetype::Charm3d => {
                if bbox_z <= 48.0 {
                    0.12
                } else {
                    0.16
                }
            }
            Archetype::FigurineTrophy => {
                // Tall figurines with steep/broad undersides or dense meshes need 0.12 for clean overhangs.
                let complex = overhangs.true_overhang_65_plus_mm2 > 1000.0
                    || overhangs.overhangs_over_model_mm2 > 800.0
                    || triangle_count >= 150_000
                    || thin_features.needs_small_perimeter_slowdown;
                if bbox_z <= 65.0 || complex {
                    0.12
                } else {
                    0.16
                }
            }
            Archetype::CombThinTeeth => {
                if bbox_z >= 3.0 {
                    0.16
                } else {
                    0.12
                }
            }
            Archetype::KeychainFlat => {
                if thin_features.estimated_min_feature_mm <= 1.4
                    || (color_analysis.z_overlap_spans_mm > 0.0
                        && color_analysis.z_overlap_spans_mm <= 1.2)
                {
                    0.12
                } else {
                    0.16
                }
            }
            Archetype::MechanismClicker => 0.16,
            Archetype::FunctionalCase => {
                if bbox_z <= 25.0 || thin_features.estimated_min_feature_mm <= 2.0 {
                    0.16
                } else {
                    0.20
                }
            }
            Archetype::StructuralBracket => 0.20,
        }
    } else if nozzle <= 0.25 {
        0.10
    } else if nozzle >= 0.75 {
        0.40
    } else {
        0.30
    };

    // 2. Support mode & flags
    let needs_sup = overhangs.needs_support;
    let (support_mode, support_plate_only, support_critical) =
        if archetype == Archetype::CombThinTeeth {
            if needs_sup {
                warnings.push(
                    "Comb archetype detected with overhangs: verify flat XY orientation before printing (never print comb vertically)."
                        .to_string(),
                );
            }
            ("none".to_string(), true, true)
        } else if !needs_sup {
            ("none".to_string(), true, true)
        } else {
            let sm = overhangs.recommended_support_style.clone();
            let plate_only = !overhangs.needs_everywhere_support;
            let crit = sm != "normal-snug";
            if overhangs.needs_everywhere_support {
                warnings.push(format!(
                    "Overhangs above model geometry ({:.0}mm²): set support_on_build_plate_only=0 so floating/upper features are supported.",
                    overhangs.overhangs_over_model_mm2
                ));
            }
            (sm, plate_only, crit)
        };

    // 3. Brim mode & width
    let (brim_mode, brim_width) =
        if height_to_contact_ratio >= 8.0 || (bed_contact_mm2 < 60.0 && bbox_z >= 25.0) {
            warnings.push(format!(
                "Very small bed contact ({bed_contact_mm2:.1}mm² for Z={bbox_z:.1}mm, ratio={height_to_contact_ratio:.1}): strong 8mm outer brim required on bedslinger."
            ));
            ("strong", 8.0)
        } else if height_to_contact_ratio >= 2.2
            || (bbox_z >= 100.0 && bed_contact_ratio < 0.75)
            || (bed_contact_mm2 < 150.0 && bbox_z >= 20.0)
        {
            ("outer", if bbox_z < 120.0 { 5.0 } else { 6.0 })
        } else if height_to_contact_ratio >= 1.2
            || (body_count >= 5 && bed_contact_mm2 / (body_count.max(1) as f64) < 120.0)
        {
            ("auto", 5.0)
        } else {
            ("none", 0.0)
        };

    // 4. Ironing gate
    let iron_flat_top = is_pla_ironable
        && archetype == Archetype::KeychainFlat
        && flat_top_ratio >= 0.45
        && flat_top_zmax_mm2 >= 150.0
        && !is_stepped_top
        && !is_curved_top
        && !color_analysis.recommend_face_down;

    // 5. Scarf seam gate
    let enable_scarf_seam = matches!(archetype, Archetype::FigurineTrophy | Archetype::Charm3d)
        || (is_curved_top && !thin_features.has_thin_teeth_or_fins && bbox_z >= 15.0);

    // 6. Wall sequence
    let total_true_ov = overhangs.true_overhang_45_55_mm2
        + overhangs.true_overhang_55_65_mm2
        + overhangs.true_overhang_65_plus_mm2;
    let wall_sequence = if needs_sup || total_true_ov >= 80.0 || thin_features.recommended_wall_loops <= 2 {
        "inner wall/outer wall"
    } else if matches!(archetype, Archetype::FunctionalCase | Archetype::MechanismClicker) {
        "outer wall/inner wall"
    } else {
        "inner-outer-inner wall"
    };

    // 7. Infill pattern & density
    let (infill_pattern, infill_density_pct) = match archetype {
        Archetype::FigurineTrophy => {
            if footprint_area_mm2 >= 1200.0 && bbox_z >= 60.0 {
                ("lightning", 12)
            } else {
                ("adaptivecubic", 12)
            }
        }
        Archetype::CombThinTeeth => ("crosshatch", 20),
        Archetype::StructuralBracket => ("crosshatch", 25),
        Archetype::FunctionalCase | Archetype::MechanismClicker => ("crosshatch", 15),
        Archetype::Charm3d | Archetype::FineDetail => ("adaptivecubic", 15),
        Archetype::KeychainFlat => ("crosshatch", 15),
    };

    // 8. Actionable warnings
    if mesh_bloat {
        warnings.push(format!(
            "High-density mesh ({triangle_count} triangles >= 500k): enforce enable_arc_fitting=1 and resolution=0.012."
        ));
    }
    if color_analysis.color_mode == "multicolor-cfs" && color_analysis.estimated_swaps >= 40 {
        let swaps = color_analysis.estimated_swaps;
        warnings.push(format!(
            "High CFS swap budget (~{swaps} swaps across {:.1}mm Z overlap, ~{:.0} min swap overhead): batch 4-8 copies per plate or split/reorient to cut purge waste.",
            color_analysis.z_overlap_spans_mm,
            swaps as f64 * 95.0 / 60.0
        ));
    }
    if color_analysis.recommend_face_down {
        warnings.push(
            "Flat multi-color emblem detected: orient FACE-DOWN on Textured PEI so color swaps occur only on bottom 2-3 layers with zero ironing needed."
                .to_string(),
        );
    }
    if is_petg {
        warnings.push(
            "PETG on SPARKX i7: check filament tab — drop nozzle temp to 235-245C, reduce Z-hop to 0.2-0.3mm (avoid default 0.4mm Slope Lift stringing), fan 20-40% (70-80% overhangs)."
                .to_string(),
        );
    }
    if is_silk {
        warnings.push(
            "Silk PLA on SPARKX i7: lock outer wall speed to 40-50mm/s and cap filament max volumetric speed to 8-10mm3/s to prevent matte/glossy sheen banding."
                .to_string(),
        );
    }
    if is_tpu {
        warnings.push(
            "TPU on SPARKX i7: cap max volumetric speed <= 2.5mm3/s, disable supports where possible, and minimize retractions."
                .to_string(),
        );
    }
    if needs_sup && mat.contains("PLA") {
        warnings.push(
            "Easy-peel support filament-tab check: Creality CR-PLA defaults support_material_interface_fan_speed=-1 (80%); override to 100% in Filament Cooling for clean snap-off."
                .to_string(),
        );
    }

    SlicingRecommendations {
        layer_height: lh,
        support_mode,
        support_on_build_plate_only: support_plate_only,
        support_critical_regions_only: support_critical,
        brim_mode: brim_mode.to_string(),
        brim_width_mm: brim_width,
        iron_flat_top,
        enable_scarf_seam,
        wall_sequence: wall_sequence.to_string(),
        infill_pattern: infill_pattern.to_string(),
        infill_density_pct,
        warnings,
    }
}

/// One fully-read (unstrided) 3MF body with world-space vertices and outward-facing winding.
pub struct Raw3mfBody {
    pub name: String,
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Read every printable body of a `.3mf` without triangle sampling.
pub fn read_3mf_meshes(path: &Path) -> Result<Vec<Raw3mfBody>, String> {
    let loaded = load_3mf_instances(path, None)?;
    Ok(loaded
        .instances
        .into_iter()
        .map(|inst| Raw3mfBody {
            vertices: (0..inst.vx.len())
                .map(|i| [inst.vx[i] as f32, inst.vy[i] as f32, inst.vz[i] as f32])
                .collect(),
            triangles: inst
                .tris
                .iter()
                .map(|&(a, b, c)| {
                    let (a, b, c) = (a as u32, b as u32, c as u32);
                    if inst.flip_winding {
                        [a, c, b]
                    } else {
                        [a, b, c]
                    }
                })
                .collect(),
            name: inst.name,
        })
        .collect())
}

/// A fully-read 3MF body plus colour assignment (`tri_colors` empty = whole body uses `default_color_id`).
pub struct RawColored3mfBody {
    pub name: String,
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub default_color_id: u16,
    pub tri_colors: Vec<u16>,
}

pub struct RawColored3mfModel {
    pub palette: Vec<(u16, String)>,
    pub bodies: Vec<RawColored3mfBody>,
}

const FALLBACK_PALETTE: [&str; 12] = [
    "#D8D3C6", "#52779B", "#5F856E", "#B86F52", "#C7A35A", "#846A8C", "#E07A5F", "#3D405B", "#2A9D8F", "#F2CC8F", "#9C6644", "#6D597A",
];

/// Like [`read_3mf_meshes`] (identical geometry) but also resolves per-triangle filament colours.
pub fn read_3mf_colored_meshes(path: &Path) -> Result<RawColored3mfModel, String> {
    let loaded = load_3mf_instances(path, None)?;
    let max_slot = loaded
        .instances
        .iter()
        .flat_map(|i| std::iter::once(i.default_color).chain(i.tri_colors.iter().copied()))
        .max()
        .unwrap_or(1)
        .max(loaded.palette.len() as u16)
        .max(1);
    let palette = (1..=max_slot)
        .map(|id| {
            let hex = loaded
                .palette
                .get(id as usize - 1)
                .filter(|h| h.len() == 7 && h.starts_with('#'))
                .cloned()
                .unwrap_or_else(|| FALLBACK_PALETTE[(id as usize - 1) % FALLBACK_PALETTE.len()].to_string());
            (id, hex)
        })
        .collect();
    let bodies = loaded
        .instances
        .into_iter()
        .map(|inst| RawColored3mfBody {
            vertices: (0..inst.vx.len())
                .map(|i| [inst.vx[i] as f32, inst.vy[i] as f32, inst.vz[i] as f32])
                .collect(),
            triangles: inst
                .tris
                .iter()
                .map(|&(a, b, c)| {
                    let (a, b, c) = (a as u32, b as u32, c as u32);
                    if inst.flip_winding {
                        [a, c, b]
                    } else {
                        [a, b, c]
                    }
                })
                .collect(),
            name: inst.name,
            default_color_id: inst.default_color,
            tri_colors: inst.tri_colors,
        })
        .collect();
    Ok(RawColored3mfModel { palette, bodies })
}

/// Analyze a `.3mf` file and return complete geometry, overhang, thin-feature, color, archetype, and slicing metrics.
pub fn analyze_3mf(
    path: &Path,
    material: &str,
    nozzle: f64,
    hint_archetype: Option<Archetype>,
) -> Result<AnalysisReport, String> {
    let t0 = Instant::now();
    if !path.exists() {
        return Err(format!("3MF file not found: {}", path.display()));
    }

    let loaded = load_3mf_instances(path, Some(60_000))?;
    let instances = loaded.instances;
    if instances.is_empty() {
        return Err(format!(
            "No printable mesh geometry found in {}",
            path.display()
        ));
    }

    // Global & per-body bounding boxes
    let mut gx_min = f64::INFINITY;
    let mut gx_max = f64::NEG_INFINITY;
    let mut gy_min = f64::INFINITY;
    let mut gy_max = f64::NEG_INFINITY;
    let mut gz_min = f64::INFINITY;
    let mut gz_max = f64::NEG_INFINITY;
    let mut total_tris: usize = 0;
    let mut raw_body_bboxes: Vec<(f64, f64, f64, f64, f64, f64)> =
        Vec::with_capacity(instances.len());

    for inst in &instances {
        let mut bx0 = f64::INFINITY;
        let mut bx1 = f64::NEG_INFINITY;
        let mut by0 = f64::INFINITY;
        let mut by1 = f64::NEG_INFINITY;
        let mut bz0 = f64::INFINITY;
        let mut bz1 = f64::NEG_INFINITY;
        for &x in &inst.vx {
            if x < bx0 { bx0 = x; }
            if x > bx1 { bx1 = x; }
        }
        for &y in &inst.vy {
            if y < by0 { by0 = y; }
            if y > by1 { by1 = y; }
        }
        for &z in &inst.vz {
            if z < bz0 { bz0 = z; }
            if z > bz1 { bz1 = z; }
        }
        raw_body_bboxes.push((bx0, bx1, by0, by1, bz0, bz1));
        if bx0 < gx_min { gx_min = bx0; }
        if bx1 > gx_max { gx_max = bx1; }
        if by0 < gy_min { gy_min = by0; }
        if by1 > gy_max { gy_max = by1; }
        if bz0 < gz_min { gz_min = bz0; }
        if bz1 > gz_max { gz_max = bz1; }
        total_tris += inst.exact_tris;
    }

    let bbox_x = (gx_max - gx_min).max(0.0);
    let bbox_y = (gy_max - gy_min).max(0.0);
    let bbox_z = (gz_max - gz_min).max(0.0);
    let body_count = instances.len();
    let mesh_bloat = total_tris >= 500_000;

    let body_bboxes_rel: Vec<(f64, f64, f64, f64, f64, f64)> = raw_body_bboxes
        .iter()
        .map(|&(bx0, bx1, by0, by1, bz0, bz1)| (bx0, bx1, by0, by1, bz0 - gz_min, bz1 - gz_min))
        .collect();

    // Unified 2.5D spatial column grid
    let max_xy = bbox_x.max(bbox_y).max(1.0);
    let cell = (max_xy / 200.0).clamp(0.4, 1.0);
    let inv_cell = 1.0 / cell;
    let nx = ((bbox_x * inv_cell).ceil() as usize + 1).max(1);
    let ny = ((bbox_y * inv_cell).ceil() as usize + 1).max(1);
    let mut occ = vec![0u8; nx * ny];
    let mut cell_hits: Vec<Vec<CellHit>> = vec![Vec::new(); nx * ny];

    // Pass 1: volume, bed contact, flat top, curved top, and 2.5D grid rasterization
    let mut total_vol_mm3 = 0.0f64;
    let mut bed_contact_mm2 = 0.0f64;
    let mut flat_top_zmax_mm2 = 0.0f64;
    let mut flat_top_total_mm2 = 0.0f64;
    let mut upper_curved_up_mm2 = 0.0f64;
    let mut upper_flat_up_mm2 = 0.0f64;
    let mut z_plateau_bins: BTreeMap<i32, f64> = BTreeMap::new();
    let mut downward_candidates: Vec<(usize, f64, f64, f64, f64, f64)> = Vec::new();

    let z_bed_thresh = 0.30;
    let z_top_thresh = (bbox_z - 0.35).max(0.0);
    let z_upper_half = bbox_z * 0.50;

    for (b_idx, inst) in instances.iter().enumerate() {
        let step = inst.step as f64;
        let flip = if inst.flip_winding { -1.0 } else { 1.0 };
        let (bx0, bx1, by0, by1, bz0, bz1) = raw_body_bboxes[b_idx];
        let ref_x = 0.5 * (bx0 + bx1);
        let ref_y = 0.5 * (by0 + by1);
        let ref_z = 0.5 * (bz0 + bz1);
        let mut body_vol6 = 0.0f64;
        let nv = inst.vx.len();

        for &(i0, i1, i2) in &inst.tris {
            if i0 >= nv || i1 >= nv || i2 >= nv {
                continue;
            }
            let (x0, y0, z0) = (inst.vx[i0], inst.vy[i0], inst.vz[i0]);
            let (x1, y1, z1) = (inst.vx[i1], inst.vy[i1], inst.vz[i1]);
            let (x2, y2, z2) = (inst.vx[i2], inst.vy[i2], inst.vz[i2]);

            let e1x = x1 - x0;
            let e1y = y1 - y0;
            let e1z = z1 - z0;
            let e2x = x2 - x0;
            let e2y = y2 - y0;
            let e2z = z2 - z0;

            let nx_v = (e1y * e2z - e1z * e2y) * flip;
            let ny_v = (e1z * e2x - e1x * e2z) * flip;
            let nz_v = (e1x * e2y - e1y * e2x) * flip;

            let norm_len = (nx_v * nx_v + ny_v * ny_v + nz_v * nz_v).sqrt();
            if norm_len < 1e-12 {
                continue;
            }

            let area = 0.5 * norm_len * step;
            let nz = nz_v / norm_len;

            let ax = x0 - ref_x;
            let ay = y0 - ref_y;
            let az = z0 - ref_z;
            let bx = x1 - ref_x;
            let by = y1 - ref_y;
            let bz = z1 - ref_z;
            let cx_v = x2 - ref_x;
            let cy_v = y2 - ref_y;
            let cz_v = z2 - ref_z;
            body_vol6 += (ax * (by * cz_v - bz * cy_v)
                - ay * (bx * cz_v - bz * cx_v)
                + az * (bx * cy_v - by * cx_v))
                * flip
                * step;

            let z0r = z0 - gz_min;
            let z1r = z1 - gz_min;
            let z2r = z2 - gz_min;
            let cz_rel = (z0r + z1r + z2r) * (1.0 / 3.0);

            rasterize_tri_to_grid(
                x0,
                y0,
                z0r,
                x1,
                y1,
                z1r,
                x2,
                y2,
                z2r,
                nz,
                b_idx,
                gx_min,
                gy_min,
                inv_cell,
                nx,
                ny,
                &mut occ,
                &mut cell_hits,
            );

            if nz <= -std::f64::consts::FRAC_1_SQRT_2 {
                if cz_rel <= z_bed_thresh {
                    bed_contact_mm2 += area;
                } else {
                    let ov_deg = (-nz).min(1.0).asin().to_degrees();
                    let cx_t = (x0 + x1 + x2) * (1.0 / 3.0);
                    let cy_t = (y0 + y1 + y2) * (1.0 / 3.0);
                    downward_candidates.push((b_idx, cx_t, cy_t, cz_rel, area, ov_deg));
                }
            } else if nz >= 0.96 {
                if cz_rel > z_bed_thresh {
                    flat_top_total_mm2 += area;
                    let z_bin = (cz_rel * 2.0).round() as i32;
                    *z_plateau_bins.entry(z_bin).or_insert(0.0) += area;
                    if cz_rel >= z_top_thresh {
                        flat_top_zmax_mm2 += area;
                    }
                    if cz_rel >= z_upper_half {
                        upper_flat_up_mm2 += area;
                    }
                }
            } else if nz > 0.15 && cz_rel >= z_upper_half {
                upper_curved_up_mm2 += area;
            }
        }

        total_vol_mm3 += body_vol6.abs() / 6.0;
    }

    let volume_cm3 = total_vol_mm3 / 1000.0;

    // Project vertices + seal isolated interior pinholes when strided sampling occurred
    if instances.iter().any(|i| i.step > 1) {
        for inst in &instances {
            if inst.step <= 1 {
                continue;
            }
            let vstep = (inst.vx.len() / 90_000).max(1);
            let mut k = 0;
            while k < inst.vx.len() {
                let ix = (((inst.vx[k] - gx_min) * inv_cell).floor() as isize)
                    .clamp(0, (nx - 1) as isize) as usize;
                let iy = (((inst.vy[k] - gy_min) * inv_cell).floor() as isize)
                    .clamp(0, (ny - 1) as isize) as usize;
                occ[iy * nx + ix] = 1;
                k += vstep;
            }
        }
        for _ in 0..2 {
            let mut filled = occ.clone();
            if ny >= 3 && nx >= 3 {
                for iy in 1..(ny - 1) {
                    let row = iy * nx;
                    for ix in 1..(nx - 1) {
                        if occ[row + ix] != 0 {
                            continue;
                        }
                        let nbrs = occ[row + ix - 1]
                            + occ[row + ix + 1]
                            + occ[row - nx + ix]
                            + occ[row + nx + ix];
                        if nbrs >= 3 {
                            filled[row + ix] = 1;
                        }
                    }
                }
            }
            occ = filled;
        }
    }

    let (raw_footprint_mm2, p_to_a, has_thin_teeth_or_fins, est_min_feature_mm) =
        analyze_thin_features(&occ, nx, ny, cell);
    let footprint_area_mm2 = raw_footprint_mm2
        .max(bed_contact_mm2)
        .max(flat_top_zmax_mm2)
        .max(1e-6);

    let bed_contact_ratio = (bed_contact_mm2 / footprint_area_mm2.max(1e-6)).min(1.0);
    let height_to_contact_ratio = bbox_z / bed_contact_mm2.sqrt().max(1.0);
    let flat_top_ratio = (flat_top_zmax_mm2 / footprint_area_mm2.max(1e-6)).min(1.0);

    let sig_thresh = (0.06 * footprint_area_mm2).max(35.0);
    let significant_plateaus: Vec<f64> = z_plateau_bins
        .iter()
        .filter(|&(_, &area)| area >= sig_thresh)
        .map(|(&z_bin, _)| z_bin as f64 * 0.5)
        .collect();
    let is_stepped_top = significant_plateaus.len() >= 2
        && (significant_plateaus
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
            - significant_plateaus
                .iter()
                .copied()
                .fold(f64::INFINITY, f64::min))
            >= 0.6
        && (flat_top_total_mm2 - flat_top_zmax_mm2) >= (0.15 * flat_top_total_mm2).max(40.0);
    let is_curved_top =
        upper_curved_up_mm2 > (upper_flat_up_mm2 * 1.4).max(50.0) && flat_top_ratio < 0.30;

    // Pass 2: Multi-body mating-face filtering & overhang classification
    let mut raw_overhang_45_mm2 = 0.0f64;
    let mut mating_filtered_mm2 = 0.0f64;
    let mut true_ov_45_55 = 0.0f64;
    let mut true_ov_55_65 = 0.0f64;
    let mut true_ov_65_plus = 0.0f64;
    let mut overhangs_over_model = 0.0f64;
    let mut overhangs_over_plate = 0.0f64;
    let mut floating_island_mm2 = 0.0f64;

    let mut steep_cells: HashMap<(usize, usize), (f64, f64)> = HashMap::new();

    for (b_idx, cx_t, cy_t, cz_rel, area, ov_deg) in downward_candidates {
        raw_overhang_45_mm2 += area;
        let ix = (((cx_t - gx_min) * inv_cell).floor() as isize).clamp(0, (nx - 1) as isize) as usize;
        let iy = (((cy_t - gy_min) * inv_cell).floor() as isize).clamp(0, (ny - 1) as isize) as usize;

        let (is_mating, has_below) = check_mating_and_below(
            ix,
            iy,
            cz_rel,
            b_idx,
            &cell_hits,
            &body_bboxes_rel,
            cx_t,
            cy_t,
            nx,
            ny,
        );
        if is_mating {
            mating_filtered_mm2 += area;
            continue;
        }

        if ov_deg < 55.0 {
            true_ov_45_55 += area;
        } else if ov_deg < 65.0 {
            true_ov_55_65 += area;
        } else {
            true_ov_65_plus += area;
        }

        if ov_deg >= 55.0 {
            if has_below {
                overhangs_over_model += area;
            } else {
                overhangs_over_plate += area;
            }
        }

        if ov_deg >= 62.0 && cz_rel >= 1.0 {
            steep_cells
                .entry((ix, iy))
                .and_modify(|e| {
                    if cz_rel < e.0 {
                        e.0 = cz_rel;
                    }
                    e.1 += area;
                })
                .or_insert((cz_rel, area));
        }
    }

    for (&(ix, iy), &(z_ov, area_sum)) in &steep_cells {
        let mut has_attached_neighbor_below = false;
        'outer: for dx_n in -1isize..=1 {
            let qx = ix as isize + dx_n;
            if qx < 0 || qx >= nx as isize {
                continue;
            }
            for dy_n in -1isize..=1 {
                if dx_n == 0 && dy_n == 0 {
                    continue;
                }
                let qy = iy as isize + dy_n;
                if qy < 0 || qy >= ny as isize {
                    continue;
                }
                for h in &cell_hits[qy as usize * nx + qx as usize] {
                    if h.z >= z_ov - 1.8 && h.z <= z_ov - 0.15 {
                        has_attached_neighbor_below = true;
                        break 'outer;
                    }
                }
            }
        }
        if !has_attached_neighbor_below {
            floating_island_mm2 += area_sum;
        }
    }

    let needs_support =
        floating_island_mm2 >= 5.0 || true_ov_65_plus >= 25.0 || true_ov_55_65 >= 120.0;
    let total_steep_proj = overhangs_over_model + overhangs_over_plate;
    let needs_everywhere_support = needs_support
        && overhangs_over_model >= 25.0
        && (overhangs_over_model / total_steep_proj.max(1e-6) >= 0.15);

    let mut overhangs = OverhangMetrics {
        raw_overhang_45_mm2: round_dec(raw_overhang_45_mm2, 2),
        mating_filtered_mm2: round_dec(mating_filtered_mm2, 2),
        true_overhang_45_55_mm2: round_dec(true_ov_45_55, 2),
        true_overhang_55_65_mm2: round_dec(true_ov_55_65, 2),
        true_overhang_65_plus_mm2: round_dec(true_ov_65_plus, 2),
        floating_island_mm2: round_dec(floating_island_mm2, 2),
        overhangs_over_model_mm2: round_dec(overhangs_over_model, 2),
        overhangs_over_plate_mm2: round_dec(overhangs_over_plate, 2),
        needs_support,
        needs_everywhere_support,
        recommended_support_style: "none".to_string(),
    };

    let needs_small_perim =
        has_thin_teeth_or_fins || est_min_feature_mm <= 3.0 || p_to_a >= 0.20 || body_count >= 4;
    let mut thin_features = ThinFeatureMetrics {
        has_thin_teeth_or_fins,
        estimated_min_feature_mm: round_dec(est_min_feature_mm, 2),
        perimeter_to_area_ratio: round_dec(p_to_a, 4),
        needs_small_perimeter_slowdown: needs_small_perim,
        recommended_wall_loops: 3,
    };

    let classification = classify_archetype(
        path,
        &instances,
        bbox_x,
        bbox_y,
        bbox_z,
        volume_cm3,
        footprint_area_mm2,
        bed_contact_mm2,
        bed_contact_ratio,
        height_to_contact_ratio,
        flat_top_total_mm2,
        is_stepped_top,
        is_curved_top,
        &overhangs,
        &thin_features,
        total_tris,
        hint_archetype,
    );
    let archetype = classification.archetype;

    // Refine recommended_wall_loops by archetype
    thin_features.recommended_wall_loops = match archetype {
        Archetype::CombThinTeeth => {
            if est_min_feature_mm <= 2.4 {
                5
            } else {
                4
            }
        }
        Archetype::StructuralBracket => 4,
        Archetype::KeychainFlat => {
            if bbox_z >= 4.0 {
                3
            } else {
                2
            }
        }
        _ => 3,
    };

    // Refine recommended_support_style by archetype & overhang geometry
    overhangs.recommended_support_style =
        if !needs_support || archetype == Archetype::CombThinTeeth {
            "none".to_string()
        } else if matches!(
            archetype,
            Archetype::FunctionalCase | Archetype::StructuralBracket | Archetype::MechanismClicker
        ) {
            if true_ov_65_plus >= (true_ov_55_65 * 2.5).max(60.0) {
                "normal-snug".to_string()
            } else {
                "tree-hybrid".to_string()
            }
        } else if matches!(archetype, Archetype::FineDetail | Archetype::Charm3d) {
            if bbox_z <= 55.0 {
                "tree-slim".to_string()
            } else {
                "tree-organic".to_string()
            }
        } else if archetype == Archetype::FigurineTrophy {
            if true_ov_65_plus >= 300.0 && bbox_z >= 80.0 {
                if floating_island_mm2 >= 20.0 {
                    "tree-slim".to_string()
                } else {
                    "tree-organic".to_string()
                }
            } else {
                "tree-organic".to_string()
            }
        } else {
            "tree-hybrid".to_string()
        };

    let lh_est = if matches!(archetype, Archetype::FineDetail | Archetype::Charm3d) {
        0.12
    } else {
        0.16
    };
    let mut color_analysis = analyze_colors(
        &instances,
        &body_bboxes_rel,
        loaded.has_model_settings,
        lh_est,
        flat_top_ratio,
        bed_contact_ratio,
        bbox_z,
    );

    let recommendations = build_recommendations(
        archetype,
        material,
        nozzle,
        bbox_z,
        bed_contact_mm2,
        bed_contact_ratio,
        height_to_contact_ratio,
        flat_top_zmax_mm2,
        flat_top_ratio,
        is_stepped_top,
        is_curved_top,
        &overhangs,
        &thin_features,
        &color_analysis,
        mesh_bloat,
        total_tris,
        body_count,
        footprint_area_mm2,
    );

    if color_analysis.color_mode == "multicolor-cfs"
        && (recommendations.layer_height - lh_est).abs() > 1e-6
    {
        color_analysis = analyze_colors(
            &instances,
            &body_bboxes_rel,
            loaded.has_model_settings,
            recommendations.layer_height,
            flat_top_ratio,
            bed_contact_ratio,
            bbox_z,
        );
    }

    Ok(AnalysisReport {
        file: path.display().to_string(),
        schema_format: loaded.schema_format,
        body_count,
        triangle_count: total_tris,
        mesh_bloat,
        bbox_mm: BBoxMm {
            x: round_dec(bbox_x, 3),
            y: round_dec(bbox_y, 3),
            z: round_dec(bbox_z, 3),
            z_min: round_dec(gz_min, 3),
            z_max: round_dec(gz_max, 3),
        },
        volume_cm3: round_dec(volume_cm3, 3),
        footprint_area_mm2: round_dec(footprint_area_mm2, 2),
        bed_contact_mm2: round_dec(bed_contact_mm2, 2),
        bed_contact_ratio: round_dec(bed_contact_ratio, 4),
        height_to_contact_ratio: round_dec(height_to_contact_ratio, 3),
        flat_top_zmax_mm2: round_dec(flat_top_zmax_mm2, 2),
        flat_top_total_mm2: round_dec(flat_top_total_mm2, 2),
        flat_top_ratio: round_dec(flat_top_ratio, 4),
        is_stepped_top,
        is_curved_top,
        overhangs,
        thin_features,
        color_analysis,
        classification,
        recommendations,
        parse_ms: t0.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod color_tests {
    use super::decode_paint_color_slot as d;

    #[test]
    fn decode_paint_color_codes_and_subdivided() {
        assert_eq!(d("4", 9), 1);
        assert_eq!(d("8", 9), 2);
        assert_eq!(d("0C", 9), 3);
        assert_eq!(d("1C", 9), 4);
        assert_eq!(d("2C", 9), 5);
        assert_eq!(d("C", 9), 3);
        assert_eq!(d("0", 7), 7);
        assert_eq!(d("", 7), 7);
        assert_eq!(d("zz", 7), 7);
        // split into 2 children read back-to-front: "84" -> nibbles [4,8]: 4 is state 1, but sides=0 -> leaf 1
        // split(sides=1): nibbles [1, 8(=2), 4(=1)] area tie -> lowest non-base slot (1)
        assert_eq!(d("481", 9), 1);
        // 3 children: [2, 8, 8, 4] -> slot 2 has 2/3 area
        assert_eq!(d("4882", 9), 2);
    }
}
