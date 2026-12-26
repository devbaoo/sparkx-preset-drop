use glam::Vec3;
use invora_print_studio::{
    analyze_3mf, compute_cost_breakdown, discover_creality_env, discover_slicer,
    cut_from_stroke_classified_parts, export_and_launch_solidcraft, load_colored_parts, split_by_color, split_multi_ex,
    write_3mf_colored, write_stl_binary, ColorPaletteItem, ColorSplitParams, ColorSplitPart, ContourCut, LoadedModelColors,
    MultiCutItem, SmallPatchPolicy, export_next_to_3mf, export_preset_json, filament_catalog,
    find_solidcraft, generate_companion_filament_preset, generate_process_preset,
    install_filament_preset, install_process_preset,parse_3mf_slicer_metadata,
    reveal_in_explorer, slice_with_cli, split_parts, suggest_cuts, write_3mf, AnalysisReport,
    CalibrationStore, CostBreakdown, CostEstimate, CrealityEnv, CutSpec, GeneratedPresetBundle,
    JointKind, Material, Mesh, MultiSplitPart, PartMesh, PowerSettings, PresetRequest, PriceStore, SlicerBinary, SlicerMetrics, SplitMode,
    SplitParams, SplitReport, EVN_TARIFF_EFFECTIVE, MultiSplitResult,
    arrange_surface_parts, suggest_surface_seams, surface_seam_from_points, SurfaceSeam,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{ipc::Response, State};

mod geometry;
#[cfg(test)]
mod surface_tests;
use geometry::{check_destination, cut_items, prepare_multi, preview_packet, GeometryState, SplitOutput, BED};

struct AppState {
    current_file: Option<PathBuf>,
    is_3mf: bool,
    parts: Vec<PartMesh>,
    geometry: GeometryState,
    colored_model: Option<LoadedModelColors>,
    analysis: Option<AnalysisReport>,
    slicer_metrics: Option<SlicerMetrics>,
    env: CrealityEnv,
    slicer_bin: Option<SlicerBinary>,
    prices: PriceStore,
    calibration: CalibrationStore,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            current_file: None,
            is_3mf: false,
            parts: Vec::new(),
            geometry: GeometryState::default(),
            colored_model: None,
            analysis: None,
            slicer_metrics: None,
            env: discover_creality_env(),
            slicer_bin: discover_slicer(None),
            prices: PriceStore::load(),
            calibration: CalibrationStore::load(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CatalogItemDto {
    pub id: String,
    pub material: Material,
    pub name: String,
    pub min_vnd_per_kg: f64,
    pub default_vnd_per_kg: f64,
    pub max_vnd_per_kg: f64,
    pub current_vnd_per_kg: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SampleFileDto {
    pub name: String,
    pub path: String,
    pub ext: String,
    pub size_mb: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentDto {
    pub creality: CrealityEnv,
    pub slicer_name: Option<String>,
    pub slicer_path: Option<String>,
    pub solidcraft_path: Option<String>,
    pub evn_effective: String,
    pub catalog: Vec<CatalogItemDto>,
    pub samples: Vec<SampleFileDto>,
    pub app_version: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewPartDto {
    pub name: String,
    pub is_part_b: bool,
    pub part_index: usize,
    pub explode_dir: [f32; 3],
    pub triangle_count: usize,
    /// Flat `[x0, y0, z0, x1, y1, z1, ...]` non-indexed triangle vertices (already Y-up or Z-up raw mm).
    pub positions: Vec<f32>,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub color_hex: Option<String>,
    /// Normalized RGB per vertex, same length as `positions`; only when the part has >1 colors.
    pub vertex_colors: Option<Vec<f32>>,
    /// Crease-angle (45°) smooth vertex normals, same length/layout as `positions`.
    pub normals: Option<Vec<f32>>,
}

/// Area-weighted vertex normals per triangle corner, averaging only incident faces within 45° of the corner's own face.
fn crease_normals(m: &Mesh) -> Vec<f32> {
    use std::collections::HashMap;
    let key = |v: Vec3| [(v.x * 1e4).round() as i32, (v.y * 1e4).round() as i32, (v.z * 1e4).round() as i32];
    let fnorm: Vec<Vec3> = m
        .t
        .iter()
        .map(|t| (m.v[t[1] as usize] - m.v[t[0] as usize]).cross(m.v[t[2] as usize] - m.v[t[0] as usize]))
        .collect();
    let mut at: HashMap<[i32; 3], Vec<u32>> = HashMap::with_capacity(m.v.len());
    for (ti, t) in m.t.iter().enumerate() {
        for &i in t {
            let l = at.entry(key(m.v[i as usize])).or_default();
            if l.last() != Some(&(ti as u32)) {
                l.push(ti as u32);
            }
        }
    }
    let mut out = Vec::with_capacity(m.t.len() * 9);
    for (ti, t) in m.t.iter().enumerate() {
        let own = fnorm[ti].normalize_or_zero();
        for &i in t {
            let mut s = Vec3::ZERO;
            for &tj in &at[&key(m.v[i as usize])] {
                let f = fnorm[tj as usize];
                if f.normalize_or_zero().dot(own) >= 0.707 {
                    s += f;
                }
            }
            let n = s.try_normalize().unwrap_or(own);
            out.extend_from_slice(&[n.x, n.y, n.z]);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize)]
pub struct MeshSummaryDto {
    pub part_count: usize,
    pub total_triangles: usize,
    pub bbox_mm: [f64; 3],
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub volume_cm3: f64,
    pub all_watertight: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SlicerMetricsDto {
    pub filament_g: f64,
    pub print_hours: f64,
    pub source_label: String,
}

impl From<&SlicerMetrics> for SlicerMetricsDto {
    fn from(m: &SlicerMetrics) -> Self {
        Self {
            filament_g: m.filament_g,
            print_hours: m.print_hours,
            source_label: m.source_label.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadModelResponse {
    pub file_path: String,
    pub file_name: String,
    pub is_3mf: bool,
    pub mesh_summary: MeshSummaryDto,
    pub analysis: Option<AnalysisReport>,
    pub bundle: Option<GeneratedPresetBundle>,
    pub bundle_error: Option<String>,
    pub slicer_metrics: Option<SlicerMetricsDto>,
    pub cost: CostBreakdown,
    pub preview_parts: Vec<PreviewPartDto>,
    pub color_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SplitRequestDto {
    pub mode: String, // "auto" | "manual_z"
    pub z_mm: f32,
    pub joint: String, // "tapered" | "keyed" | "dovetail"
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub arrange_plate: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct JointSiteDto {
    pub id: usize,
    pub center: [f32; 3],
    pub radius_mm: f32,
    pub depth_mm: f32,
    pub wall_mm: f32,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitReportDto {
    pub plane_origin: [f32; 3],
    pub plane_normal: [f32; 3],
    pub cap_area_mm2: f32,
    pub joints: Vec<JointSiteDto>,
    pub min_wall_ok: bool,
    pub warnings: Vec<String>,
    pub watertight_a: bool,
    pub watertight_b: bool,
    pub orig_volume_mm3: f64,
    pub vol_a_mm3: f64,
    pub vol_b_mm3: f64,
    pub volume_error_pct: f64,
    pub min_measured_wall_mm: f32,
    pub cap_gap_mm: f32,
    pub measured_radial_clear_mm: f32,
    pub measured_axial_clear_mm: f32,
    pub interlock_depth_mm: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitResponseDto {
    pub result_id: u64,
    pub report: SplitReportDto,
    pub part_count: usize,
    pub preview_parts: Vec<PreviewPartDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutSpecDto {
    pub id: usize,
    pub label: String,
    pub origin: [f32; 3],
    pub normal: [f32; 3],
    pub radius_mm: Option<f32>,
    pub joint: String,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<Vec<[f32; 3]>>,
    #[serde(default)]
    pub closed_contour: bool,
    #[serde(default)]
    pub allow_unjointed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_normals: Option<Vec<[f32; 3]>>,
    /// `ring` (plane), `patch` (local contour) or `seam` (strict paired surface seam).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_kind: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MultiSplitResponseDto {
    pub result_id: u64,
    pub assembly_order: Vec<usize>,
    pub part_count: usize,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
    pub reports: Vec<SplitReportDto>,
    pub preview_parts: Vec<PreviewPartDto>,
}

fn joint_from_str(s: &str) -> JointKind {
    match s {
        "keyed" => JointKind::KeyedPeg,
        "dovetail" => JointKind::Dovetail,
        _ => JointKind::TaperedPeg,
    }
}

fn joint_to_str(j: JointKind) -> &'static str {
    match j {
        JointKind::KeyedPeg => "keyed",
        JointKind::Dovetail => "dovetail",
        JointKind::TaperedPeg => "tapered",
    }
}

impl From<&CutSpec> for CutSpecDto {
    fn from(c: &CutSpec) -> Self {
        Self {
            id: c.id,
            label: c.label.clone(),
            origin: c.origin.to_array(),
            normal: c.normal.to_array(),
            radius_mm: c.radius_mm,
            joint: joint_to_str(c.joint).to_string(),
            radial_clear: c.radial_clear,
            axial_clear: c.axial_clear,
            chamfer: c.chamfer,
            min_wall: c.min_wall,
            enabled: true,
            stroke: None,
            closed_contour: false,
            allow_unjointed: false,
            stroke_normals: None,
            stroke_kind: None,
        }
    }
}

impl From<CutSpecDto> for CutSpec {
    fn from(c: CutSpecDto) -> Self {
        Self {
            id: c.id,
            label: c.label,
            origin: Vec3::from(c.origin),
            normal: Vec3::from(c.normal),
            radius_mm: c.radius_mm,
            joint: joint_from_str(&c.joint),
            radial_clear: c.radial_clear,
            axial_clear: c.axial_clear,
            chamfer: c.chamfer,
            min_wall: c.min_wall,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionOutcomeDto {
    pub ok: bool,
    pub message: String,
    pub paths: Vec<String>,
}

fn build_preview_parts(parts: &[PartMesh]) -> Vec<PreviewPartDto> {
    preview_dtos(parts.iter().map(|p| (p, None)), false)
}

fn build_multi_preview_parts(parts: &[MultiSplitPart], full_resolution: bool) -> Vec<PreviewPartDto> {
    preview_dtos(parts.iter().map(|p| (&p.part, Some(p.explode_dir))), full_resolution)
}

fn preview_dtos<'a>(
    parts: impl Iterator<Item = (&'a PartMesh, Option<Vec3>)>,
    full_resolution: bool,
) -> Vec<PreviewPartDto> {
    const MAX_TRIS_PER_PART: usize = 160_000;
    parts
        .enumerate()
        .map(|(part_index, (p, dir))| {
            let total = p.mesh.t.len();
            let decimated;
            let m = if !full_resolution && total > MAX_TRIS_PER_PART {
                decimated = p.mesh.decimate_for_preview(MAX_TRIS_PER_PART);
                &decimated
            } else {
                &p.mesh
            };
            let mut positions = Vec::with_capacity(m.t.len() * 9);
            for tri in &m.t {
                let a = m.v[tri[0] as usize];
                let b = m.v[tri[1] as usize];
                let c = m.v[tri[2] as usize];
                positions.extend_from_slice(&[a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z]);
            }
            let (bmin, bmax) = p
                .mesh
                .bbox()
                .unwrap_or((Vec3::ZERO, Vec3::ZERO));
            let is_part_b = p.name.ends_with("_B");
            let dir = dir.unwrap_or(if is_part_b { Vec3::Z } else { Vec3::ZERO });
            PreviewPartDto {
                name: p.name.clone(),
                is_part_b,
                part_index,
                explode_dir: dir.to_array(),
                triangle_count: total,
                positions,
                bbox_min: [bmin.x, bmin.y, bmin.z],
                bbox_max: [bmax.x, bmax.y, bmax.z],
                color_hex: None,
                vertex_colors: None,
                normals: Some(crease_normals(m)),
            }
        })
        .collect()
}

fn hex_to_rgb(hex: &str) -> [f32; 3] {
    let h = hex.trim_start_matches('#');
    let c = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(200) as f32 / 255.0;
    [c(0), c(2), c(4)]
}

fn colored_preview_dto(
    p: &PartMesh,
    part_index: usize,
    dir: Option<Vec3>,
    tri_colors: &[u16],
    palette: &[ColorPaletteItem],
    fallback_hex: &str,
    full_resolution: bool,
) -> PreviewPartDto {
    use std::borrow::Cow;
    const MAX_TRIS_PER_PART: usize = 160_000;
    let total = p.mesh.t.len();
    let hex_of = |id: u16| {
        palette.iter().find(|c| c.id == id).map(|c| c.hex.clone()).unwrap_or_else(|| fallback_hex.to_string())
    };
    let (m, cols): (Cow<Mesh>, Vec<u16>) = if !full_resolution && total > MAX_TRIS_PER_PART {
        if tri_colors.len() == total {
            let (dm, dc) = p.mesh.decimate_for_preview_colored(tri_colors, MAX_TRIS_PER_PART);
            (Cow::Owned(dm), dc)
        } else {
            (Cow::Owned(p.mesh.decimate_for_preview(MAX_TRIS_PER_PART)), Vec::new())
        }
    } else {
        (Cow::Borrowed(&p.mesh), if tri_colors.len() == total { tri_colors.to_vec() } else { Vec::new() })
    };
    let mut positions = Vec::with_capacity(m.t.len() * 9);
    for tri in &m.t {
        for &i in tri {
            let v = m.v[i as usize];
            positions.extend_from_slice(&[v.x, v.y, v.z]);
        }
    }
    let multi = cols.len() == m.t.len() && cols.iter().any(|&c| c != cols[0]);
    let (color_hex, vertex_colors) = if multi {
        let mut vc = Vec::with_capacity(positions.len());
        for &c in &cols {
            let rgb = hex_to_rgb(&hex_of(c));
            for _ in 0..3 {
                vc.extend_from_slice(&rgb);
            }
        }
        (Some(fallback_hex.to_string()), Some(vc))
    } else {
        (Some(cols.first().map(|&c| hex_of(c)).unwrap_or_else(|| fallback_hex.to_string())), None)
    };
    let (bmin, bmax) = p.mesh.bbox().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let is_part_b = p.name.ends_with("_B");
    let dir = dir.unwrap_or(if is_part_b { Vec3::Z } else { Vec3::ZERO });
    PreviewPartDto {
        name: p.name.clone(),
        is_part_b,
        part_index,
        explode_dir: dir.to_array(),
        triangle_count: total,
        positions,
        bbox_min: bmin.to_array(),
        bbox_max: bmax.to_array(),
        color_hex,
        vertex_colors,
        normals: Some(crease_normals(&m)),
    }
}

fn build_colored_preview_parts(model: &LoadedModelColors) -> Vec<PreviewPartDto> {
    model
        .parts
        .iter()
        .enumerate()
        .map(|(i, cp)| {
            let fb = model
                .palette
                .iter()
                .find(|c| c.id == cp.default_color_id)
                .map(|c| c.hex.as_str())
                .unwrap_or("#D8D3C6");
            colored_preview_dto(&cp.part, i, None, &cp.tri_colors, &model.palette, fb, model.parts.len() == 1)
        })
        .collect()
}

fn build_split_color_preview_parts(parts: &[ColorSplitPart]) -> Vec<PreviewPartDto> {
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| colored_preview_dto(&p.part, i, Some(p.explode_dir), &[], &[], &p.color_hex, false))
        .collect()
}

fn mesh_volume_mm3(m: &Mesh) -> f64 {
    let mut sum = 0.0f64;
    for &[i0, i1, i2] in &m.t {
        let a = m.v[i0 as usize].as_dvec3();
        let b = m.v[i1 as usize].as_dvec3();
        let c = m.v[i2 as usize].as_dvec3();
        sum += a.dot(b.cross(c));
    }
    (sum / 6.0).abs()
}

fn summarize_parts(parts: &[PartMesh]) -> MeshSummaryDto {
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut total_tris = 0usize;
    let mut vol_mm3 = 0.0f64;
    let mut all_wt = !parts.is_empty();

    for p in parts {
        total_tris += p.mesh.t.len();
        vol_mm3 += mesh_volume_mm3(&p.mesh);
        if !p.mesh.is_watertight() {
            all_wt = false;
        }
        if let Some((lo, hi)) = p.mesh.bbox() {
            bmin = bmin.min(lo);
            bmax = bmax.max(hi);
        }
    }
    if !bmin.is_finite() {
        bmin = Vec3::ZERO;
        bmax = Vec3::ZERO;
    }
    let ext = bmax - bmin;
    MeshSummaryDto {
        part_count: parts.len(),
        total_triangles: total_tris,
        bbox_mm: [ext.x as f64, ext.y as f64, ext.z as f64],
        bbox_min: [bmin.x as f64, bmin.y as f64, bmin.z as f64],
        bbox_max: [bmax.x as f64, bmax.y as f64, bmax.z as f64],
        volume_cm3: vol_mm3 / 1000.0,
        all_watertight: all_wt,
    }
}

fn synthetic_cost_estimate_from_parts(parts: &[PartMesh], req: &PresetRequest) -> CostEstimate {
    let summary = summarize_parts(parts);
    let lh = req
        .layer_height
        .as_mm_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.16);
    let density = req.material.density_g_cm3();
    // Shell + 15% infill heuristic (~0.42 fill factor on solid volume)
    let fill_factor = 0.42;
    let part_g = (summary.volume_cm3 * fill_factor * density).max(0.5);
    let support_g = part_g * 0.08;
    let total_g = (part_g + support_g) * req.batch_qty.max(1) as f64;
    let per_unit_g = part_g + support_g;
    // Rough flow rate heuristic for SPARKX i7 (~8.5 cm3/h at 0.16mm)
    let cm3_per_hour = (8.5 * (lh / 0.16)).clamp(4.0, 18.0);
    let extrusion_minutes = ((summary.volume_cm3 * fill_factor * 1.08) / cm3_per_hour * 60.0)
        * req.batch_qty.max(1) as f64;
    let total_print_hours = (extrusion_minutes / 60.0).max(0.1);
    let price = req
        .price_per_kg_vnd
        .unwrap_or_else(|| req.material.default_price_per_kg_vnd());
    let total_cost_vnd = (total_g / 1000.0) * price;
    CostEstimate {
        material: req.material.display_name().to_string(),
        layer_height_mm: lh,
        batch_qty: req.batch_qty.max(1),
        part_g,
        support_g,
        purge_g: 0.0,
        total_g,
        per_unit_g,
        waste_pct: 8.0,
        extrusion_minutes,
        cfs_swap_minutes: 0.0,
        total_print_minutes: extrusion_minutes,
        total_print_hours,
        total_cost_vnd,
        cost_per_unit_vnd: total_cost_vnd / req.batch_qty.max(1) as f64,
        warnings: vec!["STL/OBJ geometry heuristic (no 3MF metadata)".to_string()],
    }
}

fn compute_current_cost(
    st: &AppState,
    req: &PresetRequest,
    power: &PowerSettings,
    price_override: Option<f64>,
) -> CostBreakdown {
    let est = st
        .analysis
        .as_ref()
        .and_then(|analysis| generate_process_preset(req, Some(analysis), &st.env).ok())
        .and_then(|b| b.cost_estimate)
        .unwrap_or_else(|| synthetic_cost_estimate_from_parts(&st.parts, req));
    compute_cost_breakdown(
        &est,
        req.material,
        price_override,
        &st.prices,
        &st.calibration,
        st.slicer_metrics.as_ref(),
        power,
    )
}

fn discover_sample_files() -> Vec<SampleFileDto> {
    let mut dirs = Vec::new();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let h = PathBuf::from(home);
        dirs.push(h.join("Downloads"));
        dirs.push(h.join("Desktop").join("3D-print"));
        dirs.push(h.join("Desktop").join("3D Print"));
    }
    let mut found = Vec::new();
    for dir in dirs {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.filter_map(|e| e.ok()) {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_default();
                if matches!(ext.as_str(), "3mf" | "stl" | "obj") {
                    let size_mb = entry.metadata().map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("model")
                        .to_string();
                    found.push(SampleFileDto {
                        name,
                        path: p.to_string_lossy().to_string(),
                        ext,
                        size_mb: (size_mb * 100.0).round() / 100.0,
                    });
                }
            }
        }
    }
    // Prioritize Goku / Comb / smaller quick files first, cap at 6
    found.sort_by(|a, b| {
        let rank = |n: &str| {
            let l = n.to_lowercase();
            if l.contains("goku") && !l.contains("200mm") {
                0
            } else if l.contains("comb") {
                1
            } else if l.contains("goku") {
                2
            } else {
                3
            }
        };
        rank(&a.name).cmp(&rank(&b.name)).then_with(|| a.name.cmp(&b.name))
    });
    found.truncate(6);
    found
}

fn split_report_to_dto(r: &SplitReport) -> SplitReportDto {
    SplitReportDto {
        plane_origin: [r.plane_origin.x, r.plane_origin.y, r.plane_origin.z],
        plane_normal: [r.plane_normal.x, r.plane_normal.y, r.plane_normal.z],
        cap_area_mm2: r.cap_area_mm2,
        joints: r
            .joints
            .iter()
            .map(|j| JointSiteDto {
                id: j.id,
                center: [j.center_3d.x, j.center_3d.y, j.center_3d.z],
                radius_mm: j.radius_mm,
                depth_mm: j.depth_mm,
                wall_mm: j.wall_mm,
                kind: format!("{:?}", j.kind),
            })
            .collect(),
        min_wall_ok: r.min_wall_ok,
        warnings: r.warnings.clone(),
        watertight_a: r.watertight_a,
        watertight_b: r.watertight_b,
        orig_volume_mm3: r.orig_volume_mm3,
        vol_a_mm3: r.vol_a_mm3,
        vol_b_mm3: r.vol_b_mm3,
        volume_error_pct: r.volume_error_pct,
        min_measured_wall_mm: r.min_measured_wall_mm,
        cap_gap_mm: r.cap_gap_mm,
        measured_radial_clear_mm: r.measured_radial_clear_mm,
        measured_axial_clear_mm: r.measured_axial_clear_mm,
        interlock_depth_mm: r.interlock_depth_mm,
    }
}

fn initial_file(path: Option<PathBuf>) -> Option<String> {
    let path = path?;
    let ext = path.extension()?.to_str()?;
    if !["3mf", "stl", "obj"].iter().any(|e| ext.eq_ignore_ascii_case(e)) || !path.is_file() {
        return None;
    }
    path.into_os_string().into_string().ok()
}

#[tauri::command]
fn get_initial_file() -> Option<String> {
    initial_file(std::env::args_os().nth(1).map(PathBuf::from))
}

#[tauri::command]
fn get_environment(state: State<'_, Mutex<AppState>>) -> Result<EnvironmentDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let catalog = filament_catalog()
        .iter()
        .map(|s| CatalogItemDto {
            id: format!("{:?}", s.material),
            material: s.material,
            name: s.name.to_string(),
            min_vnd_per_kg: s.min_vnd_per_kg,
            default_vnd_per_kg: s.default_vnd_per_kg,
            max_vnd_per_kg: s.max_vnd_per_kg,
            current_vnd_per_kg: st.prices.price_per_kg(s.material),
        })
        .collect();
    Ok(EnvironmentDto {
        creality: st.env.clone(),
        slicer_name: st.slicer_bin.as_ref().map(|b| format!("{:?}", b.kind)),
        slicer_path: st
            .slicer_bin
            .as_ref()
            .map(|b| b.path.to_string_lossy().to_string()),
        solidcraft_path: find_solidcraft().map(|p| p.to_string_lossy().to_string()),
        evn_effective: EVN_TARIFF_EFFECTIVE.to_string(),
        catalog,
        samples: discover_sample_files(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

#[tauri::command]
async fn load_model(
    request_id: u64,
    path: String,
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<Response, String> {
    let env = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_load(request_id)?;
        st.env.clone()
    };
    let result = load_geometry(path, req, power, request_id, env, &state).await;
    if result.is_err() {
        state.lock().map_err(|_| "State lock poisoned")?.geometry.fail_load(request_id);
    }
    result
}

async fn load_geometry(
    path: String, req: PresetRequest, power: PowerSettings, request_id: u64,
    env: CrealityEnv, state: &Mutex<AppState>,
) -> Result<Response, String> {
    let pb = PathBuf::from(&path);
    if !pb.is_file() {
        return Err(format!("Không tìm thấy file: {path}"));
    }
    // Run heavy mesh / 3MF analysis off the main thread
    let pb_clone = pb.clone();
    let req_clone = req.clone();
    let (is_3mf, parts, analysis, metrics, bundle_res, preview_parts, mesh_summary, colored, color_count) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let is_3mf = pb_clone
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
            let colored = load_colored_parts(&pb_clone)?;
            let parts: Vec<PartMesh> = colored.parts.iter().map(|c| c.part.clone()).collect();
            let mut ids = std::collections::BTreeSet::new();
            for c in &colored.parts {
                if c.tri_colors.is_empty() {
                    ids.insert(c.default_color_id);
                } else {
                    ids.extend(c.tri_colors.iter().copied());
                }
            }
            let color_count = ids.len();
            let mesh_summary = summarize_parts(&parts);
            let preview_parts = build_colored_preview_parts(&colored);
            if !is_3mf {
                return Ok((false, parts, None, None, None, preview_parts, mesh_summary, colored, color_count));
            }
            let analysis = analyze_3mf(&pb_clone, req_clone.material.process_class(), 0.4, None)?;
            let metrics = parse_3mf_slicer_metadata(&pb_clone);
            let bundle_res = Some(generate_process_preset(&req_clone, Some(&analysis), &env));
            Ok((
                true,
                parts,
                Some(analysis),
                metrics,
                bundle_res,
                preview_parts,
                mesh_summary,
                colored,
                color_count,
            ))
        })
        .await
        .map_err(|e| format!("Task join error: {e}"))??;

    let (bundle, bundle_error) = match bundle_res {
        Some(Ok(b)) => (Some(b), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };

    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.finish_load(request_id)?;
    st.current_file = Some(pb.clone());
    st.is_3mf = is_3mf;
    st.parts = parts;
    st.colored_model = Some(colored);
    st.analysis = analysis.clone();
    st.slicer_metrics = metrics.clone();

    let cost = compute_current_cost(&st, &req, &power, None);
    drop(st);
    let file_name = pb
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("model")
        .to_string();

    let result = LoadModelResponse {
        file_path: path,
        file_name,
        is_3mf,
        mesh_summary,
        analysis,
        bundle,
        bundle_error,
        slicer_metrics: metrics.as_ref().map(SlicerMetricsDto::from),
        cost,
        preview_parts,
        color_count,
    };
    preview_packet(result, |r| &mut r.preview_parts).map(Response::new)
}

#[tauri::command]
fn generate_preset_cmd(
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<(GeneratedPresetBundle, CostBreakdown), String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let bundle = generate_process_preset(&req, st.analysis.as_ref(), &st.env)?;
    let cost = compute_current_cost(&st, &req, &power, None);
    Ok((bundle, cost))
}

#[tauri::command]
fn export_preset_cmd(
    req: PresetRequest,
    next_to_file: bool,
    custom_path: Option<String>,
    overwrite: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let bundle = generate_process_preset(&req, st.analysis.as_ref(), &st.env)?;
    let out_path = if let Some(p) = custom_path {
        let dest = PathBuf::from(p);
        export_preset_json(&bundle.preset, &dest, overwrite)?;
        dest
    } else if next_to_file {
        let src = st
            .current_file
            .as_ref()
            .ok_or("Chưa mở file mô hình nào.")?;
        export_next_to_3mf(&bundle.preset, src, overwrite)?
    } else {
        return Err("Cần chọn đường dẫn lưu hoặc xuất cạnh file gốc.".to_string());
    };
    let _ = reveal_in_explorer(&out_path);
    Ok(ActionOutcomeDto {
        ok: true,
        message: format!("Đã xuất preset tới {}", out_path.display()),
        paths: vec![out_path.to_string_lossy().to_string()],
    })
}

#[tauri::command]
fn install_preset_cmd(
    req: PresetRequest,
    include_filament: bool,
    overwrite: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    if !st.env.installed {
        return Err("Không tìm thấy Creality Print 7.3 trên máy này.".to_string());
    }
    let bundle = generate_process_preset(&req, st.analysis.as_ref(), &st.env)?;
    let proc_rep = install_process_preset(&bundle.preset, &st.env, overwrite)?;
    let mut paths: Vec<String> = proc_rep
        .written_json_paths
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect();
    if include_filament {
        let fil = generate_companion_filament_preset(req.material, &req.printer, &req.nozzle, &st.env);
        let fil_rep = install_filament_preset(&fil.preset, &st.env, overwrite)?;
        paths.extend(
            fil_rep
                .written_json_paths
                .iter()
                .map(|p| p.to_string_lossy().to_string()),
        );
    }
    Ok(ActionOutcomeDto {
        ok: true,
        message: format!(
            "Đã cài {} file preset vào Creality Print {}. Hãy khởi động lại Creality Print để thấy preset mới.",
            paths.len(),
            st.env.version_label
        ),
        paths,
    })
}

#[tauri::command]
async fn invalidate_split_cmd(request_id: u64, state: State<'_, Mutex<AppState>>) -> Result<(), String> {
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    // A delayed invalidation can safely be ignored if a newer request has already arrived.
    let _ = st.geometry.invalidate(request_id);
    Ok(())
}

#[tauri::command]
async fn split_model_cmd(
    model_id: u64,
    request_id: u64,
    params: SplitRequestDto,
    state: State<'_, Mutex<AppState>>,
) -> Result<SplitResponseDto, String> {
    let parts = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        if st.parts.is_empty() {
            return Err("Chưa có mô hình nào để cắt khớp.".to_string());
        }
        st.parts.clone()
    };

    let (split_out, report_dto, preview_parts) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            for p in &parts {
                if let Some((lo, hi)) = p.mesh.bbox() {
                    bmin = bmin.min(lo);
                    bmax = bmax.max(hi);
                }
            }
            let mode = if params.mode == "manual_z" {
                let cx = 0.5 * (bmin.x + bmax.x);
                let cy = 0.5 * (bmin.y + bmax.y);
                let cz = bmin.z + params.z_mm;
                SplitMode::ManualPlane {
                    origin: Vec3::new(cx, cy, cz),
                    normal: Vec3::Z,
                }
            } else {
                SplitMode::Auto
            };
            let joint = joint_from_str(&params.joint);
            let sp = SplitParams {
                mode,
                joint,
                radial_clear: params.radial_clear,
                axial_clear: params.axial_clear,
                chamfer: params.chamfer,
                min_wall: params.min_wall,
                arrange_plate: params.arrange_plate,
                ..SplitParams::default()
            };
            let (out_parts, reports) = split_parts(&parts, &sp)?;
            let first_rep = reports
                .first()
                .ok_or("Không tạo được báo cáo cắt khớp.")?;
            let report_dto = split_report_to_dto(first_rep);
            let preview_parts = build_preview_parts(&out_parts);
            Ok((out_parts, report_dto, preview_parts))
        })
        .await
        .map_err(|e| format!("Split task error: {e}"))??;

    let part_count = split_out.len();
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.publish(model_id, request_id, SplitOutput { parts: split_out, colors: None, surface: false })?;

    Ok(SplitResponseDto {
        result_id: request_id,
        report: report_dto,
        part_count,
        preview_parts,
    })
}

#[tauri::command]
async fn suggest_cuts_cmd(
    surface: bool,
    model_id: u64,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CutSpecDto>, String> {
    let parts = {
        let st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.check_model(model_id)?;
        st.parts.clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        if surface {
            return suggest_surface_seams(&parts).iter().map(CutSpecDto::from).collect();
        }
        suggest_cuts(&parts)
            .iter()
            .map(|c| CutSpecDto { allow_unjointed: true, ..CutSpecDto::from(c) })
            .collect()
    })
    .await
    .map_err(|e| format!("Suggest task error: {e}"))
}

#[tauri::command]
fn stroke_to_cut_cmd(
    surface: bool,
    model_id: u64,
    points: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    view_dir: [f32; 3],
    closed_contour: Option<bool>,
    state: State<'_, Mutex<AppState>>,
) -> Result<CutSpecDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.check_model(model_id)?;
    let pts: Vec<Vec3> = points.into_iter().map(Vec3::from).collect();
    if surface {
        if closed_contour != Some(true) {
            return Err("Bấm điểm đầu để khép kín đường tách.".into());
        }
        let seam = surface_seam_from_points(&st.parts, &pts)?;
        return Ok(CutSpecDto::from(&seam));
    }
    let nrm: Vec<Vec3> = normals.into_iter().map(Vec3::from).collect();
    let (spec, detected_closed) =
        cut_from_stroke_classified_parts(&st.parts, &pts, &nrm, Vec3::from(view_dir))?;
    let is_closed = closed_contour.unwrap_or(detected_closed);
    let mut dto = CutSpecDto::from(&spec);
    dto.closed_contour = is_closed;
    dto.stroke_kind = Some(if is_closed { "patch" } else { "ring" }.to_string());
    Ok(dto)
}

#[tauri::command]
async fn split_multi_cmd(
    model_id: u64,
    request_id: u64,
    cuts: Vec<CutSpecDto>,
    arrange_plate: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<Response, String> {
    let parts = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        if st.parts.is_empty() {
            return Err("Chưa có mô hình nào để cắt khớp.".to_string());
        }
        st.parts.clone()
    };
    let (surface, items) = cut_items(cuts)?;
    if surface && parts.len() != 1 {
        return Err("Đường tách bề mặt yêu cầu một khối liền.".into());
    }
    let (packet, output) = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let result = split_multi_ex(&parts, &items, arrange_plate && !surface, BED)?;
        let (dto, output) = prepare_multi(result, surface, arrange_plate, request_id)?;
        Ok((preview_packet(dto, |r| &mut r.preview_parts)?, output))
    })
    .await
    .map_err(|e| format!("Split task error: {e}"))??;
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.publish(model_id, request_id, output)?;
    Ok(Response::new(packet))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ColorSplitRequestDto {
    pub joint: String,
    pub radial_clear: f32,
    pub axial_clear: f32,
    pub chamfer: f32,
    pub min_wall: f32,
    pub arrange_plate: bool,
    #[serde(default)]
    pub small_patch_policy: SmallPatchPolicy,
}

#[derive(Debug, Clone, Serialize)]
pub struct ColorSplitResponseDto {
    pub result_id: u64,
    pub part_count: usize,
    pub color_count: usize,
    pub merged_patch_count: usize,
    pub unjointed_patch_count: usize,
    pub all_watertight: bool,
    pub warnings: Vec<String>,
    pub reports: Vec<SplitReportDto>,
    pub preview_parts: Vec<PreviewPartDto>,
}

#[tauri::command]
async fn split_by_color_cmd(
    model_id: u64,
    request_id: u64,
    params: ColorSplitRequestDto,
    state: State<'_, Mutex<AppState>>,
) -> Result<ColorSplitResponseDto, String> {
    let model = {
        let mut st = state.lock().map_err(|_| "State lock poisoned")?;
        st.geometry.start_split(model_id, request_id)?;
        st.colored_model.clone().ok_or("Chưa có mô hình nào để tách màu.")?
    };
    let res = tauri::async_runtime::spawn_blocking(move || {
        let p = ColorSplitParams {
            joint: joint_from_str(&params.joint),
            radial_clear: params.radial_clear,
            axial_clear: params.axial_clear,
            chamfer: params.chamfer,
            min_wall: params.min_wall,
            arrange_plate: params.arrange_plate,
            small_patch_policy: params.small_patch_policy,
            ..ColorSplitParams::default()
        };
        split_by_color(&model, &p)
    })
    .await
    .map_err(|e| format!("Split task error: {e}"))??;

    let result = ColorSplitResponseDto {
        result_id: request_id,
        part_count: res.parts.len(),
        color_count: res.color_count,
        merged_patch_count: res.merged_patch_count,
        unjointed_patch_count: res.unjointed_patch_count,
        all_watertight: res.all_watertight,
        warnings: res.warnings,
        reports: res.reports.iter().map(split_report_to_dto).collect(),
        preview_parts: build_split_color_preview_parts(&res.parts),
    };
    let colors = res.parts.iter().map(|p| (p.color_id, p.color_hex.clone())).collect();
    let parts = res.parts.into_iter().map(|p| p.part).collect();
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.geometry.publish(model_id, request_id, SplitOutput { parts, colors: Some(colors), surface: false })?;
    Ok(result)
}

/// Windows-safe file-name fragment for a part name.
fn sanitize_file_part(name: &str, i: usize) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let s = s.trim_end_matches(['.', ' ']);
    if s.is_empty() { format!("part{i}") } else { s.to_string() }
}

/// Sanitized part name that is unique (case-insensitively) within `used`.
fn unique_part_stem(raw: &str, idx: usize, used: &mut std::collections::HashSet<String>) -> String {
    let base = sanitize_file_part(raw, idx);
    if used.insert(base.to_lowercase()) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|c| used.insert(c.to_lowercase()))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stems(names: &[&str]) -> Vec<String> {
        let mut used = std::collections::HashSet::new();
        names.iter().enumerate().map(|(i, n)| unique_part_stem(n, i, &mut used)).collect()
    }

    #[test]
    fn source_for_seam_picking_keeps_every_triangle_and_color() {
        let mut mesh = Mesh::default();
        for x in 0..=400 {
            for y in 0..=400 {
                let i = mesh.v.len() as u32;
                mesh.v.push(Vec3::new(x as f32, y as f32, 0.0));
                if x > 0 && y > 0 {
                    mesh.t.extend([[i-402, i-1, i], [i-402, i, i-401]]);
                }
            }
        }
        let mut colors = vec![0; mesh.t.len()];
        colors[0] = 1;
        let mut preview = build_colored_preview_parts(&LoadedModelColors {
            palette: vec![],
            parts: vec![invora_print_studio::ColoredPart {
                part: PartMesh { name: "grid".into(), mesh },
                default_color_id: 0, tri_colors: colors,
            }],
        });
        let p = preview.pop().unwrap();
        assert_eq!(p.positions.len(), 320_000 * 9);
        assert_eq!(p.vertex_colors.unwrap().len(), 320_000 * 9);
    }

    #[test]
    fn stale_outputs_never_replace_or_export_the_current_result() {
        let mut g = GeometryState::default();
        g.start_load(1).unwrap();
        g.finish_load(1).unwrap();
        g.start_split(1, 2).unwrap();
        g.start_split(1, 3).unwrap();
        let output = || SplitOutput { parts: vec![PartMesh { name: "part".into(), mesh: Mesh::default() }], colors: None, surface: true };
        g.publish(1, 3, output()).unwrap();
        assert!(g.publish(1, 2, output()).is_err());
        assert!(g.for_export(2).is_err());
        assert!(g.for_export(3).is_ok());
        g.invalidate(4).unwrap();
        assert!(g.for_export(3).is_err());
        assert!(g.start_split(1, 2).is_err());
        g.start_split(1, 5).unwrap();
        g.start_load(6).unwrap();
        assert!(g.start_split(1, 7).is_err());
        g.start_load(7).unwrap();
        assert!(g.finish_load(6).is_err());
        g.finish_load(7).unwrap();
        assert!(g.publish(1, 5, output()).is_err());
        assert!(g.start_split(1, 8).is_err());
        assert!(g.for_export(5).is_err());
    }

    #[test]
    fn packet_preserves_triangle_positions_normals_and_index_order() {
        let mesh = Mesh { v: vec![Vec3::ZERO, Vec3::X, Vec3::Y], t: vec![[2,0,1]] };
        let p = build_preview_parts(&[PartMesh { name: "Thân".into(), mesh }]);
        let bytes = preview_packet(p, |p| p).unwrap();
        let floats: Vec<_> = bytes[..72].as_chunks::<4>().0.iter().copied().map(f32::from_le_bytes).collect();
        assert_eq!(floats, [0.,1.,0., 0.,0.,0., 1.,0.,0., 0.,0.,1., 0.,0.,1., 0.,0.,1.]);
        let end = bytes.len() - 4;
        let len = u32::from_le_bytes(bytes[end..].try_into().unwrap()) as usize;
        assert_eq!(end - len, 72);
        let metadata: serde_json::Value = serde_json::from_slice(&bytes[72..end]).unwrap();
        assert_eq!(metadata[0][0]["name"], "Thân");
        assert_eq!(metadata[1], serde_json::json!([[9, 9, 0]]));
    }

    #[test]
    fn initial_file_requires_a_supported_existing_model_path() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(initial_file(None), None);
        assert_eq!(initial_file(Some(dir.to_path_buf())), None);
        assert_eq!(initial_file(Some(dir.join("Cargo.toml"))), None);
        assert_eq!(initial_file(Some(dir.join("missing.3mf"))), None);
        for ext in ["3mf", "StL", "OBJ"] {
            let file = std::env::temp_dir().join(format!("Invora mở {}.{ext}", std::process::id()));
            std::fs::File::create_new(&file).unwrap();
            let result = initial_file(Some(file.clone()));
            std::fs::remove_file(&file).unwrap();
            assert_eq!(result.as_deref(), file.to_str());
        }
    }

    #[test]
    fn part_stems_never_collide() {
        for names in [&["part", "PART_2", "part"][..], &["a&b <one>", ""][..]] {
            let s = stems(names);
            let lower: std::collections::HashSet<_> = s.iter().map(|x| x.to_lowercase()).collect();
            assert_eq!(lower.len(), s.len(), "{s:?}");
            assert!(s.iter().all(|x| !x.is_empty() && !x.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*'])));
        }
        assert_eq!(stems(&["part", "PART_2", "part"]), ["part", "PART_2", "part_3"]);
    }
}

#[tauri::command]
fn export_split_cmd(
    result_id: u64,
    out_path: Option<String>,
    launch_solidcraft: bool,
    smooth: Option<bool>,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    let output = st.geometry.for_export(result_id)?;
    let dest = if let Some(p) = out_path {
        PathBuf::from(p)
    } else if let Some(src) = &st.current_file {
        let stem = src
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model");
        src.with_file_name(format!("{stem}_split.3mf"))
    } else {
        std::env::temp_dir().join("invora_split.3mf")
    };
    check_destination(st.current_file.as_deref(), &dest)?;
    let parts = output.export_parts(smooth.unwrap_or(true));
    let refs: Vec<(&str, &Mesh)> = parts.iter().map(|p| (p.name.as_str(), &p.mesh)).collect();
    let is_stl = dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl"));
    if is_stl && !launch_solidcraft {
        let mut paths = Vec::new();
        if parts.len() == 1 {
            write_stl_binary(&dest, &parts[0].mesh)?;
        } else {
            let dir = dest.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
            let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("model");
            let mut used = std::collections::HashSet::new();
            let mut destinations = Vec::with_capacity(parts.len());
            for (i, p) in parts.iter().enumerate() {
                let name = unique_part_stem(&p.name, i, &mut used);
                let path = dir.join(format!("{stem}_{name}.stl"));
                check_destination(st.current_file.as_deref(), &path)?;
                destinations.push(path);
            }
            let mut all = Mesh::default();
            for p in parts.iter() {
                let off = all.v.len() as u32;
                all.v.extend_from_slice(&p.mesh.v);
                all.t.extend(p.mesh.t.iter().map(|t| t.map(|i| i + off)));
            }
            write_stl_binary(&dest, &all)?;
            for (p, path) in parts.iter().zip(destinations) {
                write_stl_binary(&path, &p.mesh)?;
                paths.push(path.to_string_lossy().to_string());
            }
        }
        paths.insert(0, dest.to_string_lossy().to_string());
        let _ = reveal_in_explorer(&dest);
        return Ok(ActionOutcomeDto {
            ok: true,
            message: format!("Đã xuất STL ({} file): {}", paths.len(), dest.display()),
            paths,
        });
    }
    if launch_solidcraft {
        let outcome = export_and_launch_solidcraft(&refs, &dest, true)?;
        Ok(ActionOutcomeDto {
            ok: true,
            message: outcome.message,
            paths: vec![outcome.exported_3mf.to_string_lossy().to_string()],
        })
    } else {
        match &output.colors {
            Some(colors) if colors.len() == parts.len() => {
                let cref: Vec<(&str, &Mesh, u16, &str)> = parts
                    .iter()
                    .zip(colors)
                    .map(|(p, (id, hex))| (p.name.as_str(), &p.mesh, *id, hex.as_str()))
                    .collect();
                write_3mf_colored(&dest, &cref)?;
            }
            _ => write_3mf(&dest, &refs)?,
        }
        let _ = reveal_in_explorer(&dest);
        Ok(ActionOutcomeDto {
            ok: true,
            message: format!("Đã xuất file tách khớp: {}", dest.display()),
            paths: vec![dest.to_string_lossy().to_string()],
        })
    }
}

#[tauri::command]
fn compute_cost_cmd(
    req: PresetRequest,
    power: PowerSettings,
    price_override: Option<f64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<CostBreakdown, String> {
    let st = state.lock().map_err(|_| "State lock poisoned")?;
    Ok(compute_current_cost(&st, &req, &power, price_override))
}

#[tauri::command]
async fn run_slicer_cmd(
    req: PresetRequest,
    power: PowerSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<(SlicerMetricsDto, CostBreakdown), String> {
    let (file, slicer, bundle) = {
        let st = state.lock().map_err(|_| "State lock poisoned")?;
        let file = st
            .current_file
            .clone()
            .ok_or("Chưa mở file mô hình nào.")?;
        let slicer = st
            .slicer_bin
            .clone()
            .ok_or("Không tìm thấy CLI slicer (OrcaSlicer / Bambu Studio / PrusaSlicer) trên máy.")?;
        let bundle = generate_process_preset(&req, st.analysis.as_ref(), &st.env)?;
        (file, slicer, bundle)
    };
    let metrics =
        tauri::async_runtime::spawn_blocking(move || slice_with_cli(&slicer, &file, &bundle, 60))
            .await
            .map_err(|e| format!("Slicer task error: {e}"))??;
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    let dto = SlicerMetricsDto::from(&metrics);
    st.slicer_metrics = Some(metrics);
    let cost = compute_current_cost(&st, &req, &power, None);
    Ok((dto, cost))
}

#[tauri::command]
fn save_prices_cmd(
    prices: BTreeMap<String, f64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<ActionOutcomeDto, String> {
    let mut st = state.lock().map_err(|_| "State lock poisoned")?;
    st.prices.prices = prices;
    st.prices
        .save()
        .map_err(|e| format!("Không lưu được bảng giá: {e}"))?;
    Ok(ActionOutcomeDto {
        ok: true,
        message: "Đã lưu bảng giá nhựa vào %APPDATA%\\Invora\\prices.json".to_string(),
        paths: vec![],
    })
}

#[tauri::command]
fn reveal_path_cmd(path: String) -> Result<(), String> {
    reveal_in_explorer(Path::new(&path))
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfoDto {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub release_notes: String,
    pub published_at: String,
    pub repo_used: String,
}

const DEFAULT_REPO: &str = "devbaoo/invora-print-studio";
const FALLBACK_REPO: &str = "devbaoo/sparkx-preset-drop";

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("invora-print-studio/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
}

/// Numeric `major.minor.patch` tuple; a leading `v` and any `-pre`/`+build` suffix are ignored.
fn parse_version(v: &str) -> (u64, u64, u64) {
    let core = v.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or("");
    let mut it = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

fn fetch_latest_release(repo: &str) -> Result<serde_json::Value, Box<ureq::Error>> {
    http_agent()
        .get(&format!("https://api.github.com/repos/{repo}/releases/latest"))
        .set("Accept", "application/vnd.github+json")
        .call()?
        .into_json::<serde_json::Value>()
        .map_err(|e| Box::new(ureq::Error::from(e)))
}

#[tauri::command]
async fn check_for_updates(repo: Option<String>) -> Result<UpdateInfoDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let primary = repo.unwrap_or_else(|| DEFAULT_REPO.to_string());
        let (repo_used, release) = match fetch_latest_release(&primary) {
            Ok(r) => (primary, r),
            Err(e) if matches!(*e, ureq::Error::Status(404, _)) && primary != FALLBACK_REPO => {
                let r = fetch_latest_release(FALLBACK_REPO)
                    .map_err(|e| format!("Không kiểm tra được bản cập nhật: {e}"))?;
                (FALLBACK_REPO.to_string(), r)
            }
            Err(e) => return Err(format!("Không kiểm tra được bản cập nhật: {e}")),
        };

        let str_of = |k: &str| release[k].as_str().unwrap_or_default().to_string();
        let current_version = env!("CARGO_PKG_VERSION").to_string();
        let latest_version = str_of("tag_name").trim_start_matches(['v', 'V']).to_string();

        let exes: Vec<(&str, &str)> = release["assets"]
            .as_array()
            .map(|a| a.iter().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|a| Some((a["name"].as_str()?, a["browser_download_url"].as_str()?)))
            .filter(|(n, _)| n.to_lowercase().ends_with(".exe"))
            .collect();
        let best = exes
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case("invora-print-studio.exe"))
            .or(exes.first());

        Ok(UpdateInfoDto {
            has_update: parse_version(&latest_version) > parse_version(&current_version),
            current_version,
            latest_version,
            release_url: str_of("html_url"),
            download_url: best.map(|(_, u)| u.to_string()),
            asset_name: best.map(|(n, _)| n.to_string()),
            release_notes: str_of("body"),
            published_at: str_of("published_at"),
            repo_used,
        })
    })
    .await
    .map_err(|e| format!("Update task error: {e}"))?
}

#[cfg(windows)]
fn download_update(download_url: &str, dest: &Path) -> Result<(), String> {
    use std::io::Read;
    let resp = http_agent()
        .get(download_url)
        .call()
        .map_err(|e| format!("Tải bản cập nhật thất bại: {e}"))?;
    let mut buf = Vec::new();
    resp.into_reader()
        .take(512 * 1024 * 1024)
        .read_to_end(&mut buf)
        .map_err(|e| format!("Tải bản cập nhật thất bại: {e}"))?;
    if buf.len() < 100 * 1024 || !buf.starts_with(b"MZ") {
        return Err("File tải về không phải bản cài đặt hợp lệ (.exe).".to_string());
    }
    std::fs::write(dest, &buf).map_err(|e| format!("Không ghi được file tạm: {e}"))
}

const UPDATE_SCRIPT: &str = r#"param([int]$ProcId, [string]$Src, [string]$Dst)
try { Wait-Process -Id $ProcId -Timeout 60 -ErrorAction SilentlyContinue } catch {}
for ($i = 0; $i -lt 30; $i++) {
  try { Move-Item -LiteralPath $Src -Destination $Dst -Force -ErrorAction Stop; break }
  catch { Start-Sleep -Milliseconds 500 }
}
Start-Process -FilePath $Dst
"#;

#[tauri::command]
async fn apply_update(
    app: tauri::AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<ActionOutcomeDto, String> {
    #[cfg(not(windows))]
    {
        let _ = (app, download_url, asset_name);
        Err("Tự động cập nhật chỉ hỗ trợ Windows.".to_string())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if !download_url.starts_with("https://") || !asset_name.to_lowercase().ends_with(".exe") {
            return Err("Nguồn cập nhật không hợp lệ.".to_string());
        }
        let pid = std::process::id();
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let tmp = std::env::temp_dir();
        let new_exe = tmp.join(format!("invora_update_{pid}.exe"));
        let script = tmp.join("invora_apply_update.ps1");

        let (dl_url, dl_path) = (download_url, new_exe.clone());
        tauri::async_runtime::spawn_blocking(move || download_update(&dl_url, &dl_path))
            .await
            .map_err(|e| format!("Update task error: {e}"))??;

        std::fs::write(&script, UPDATE_SCRIPT).map_err(|e| format!("Không ghi được script: {e}"))?;
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
            .arg(&script)
            .args(["-ProcId", &pid.to_string(), "-Src"])
            .arg(&new_exe)
            .arg("-Dst")
            .arg(&exe)
            .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("Không chạy được trình cập nhật: {e}"))?;

        app.exit(0);
        Ok(ActionOutcomeDto {
            ok: true,
            message: "Đang cập nhật và khởi động lại…".to_string(),
            paths: vec![],
        })
    }
}

/// Records a fatal startup error in `%LOCALAPPDATA%\Invora\startup.log` and, on Windows,
/// shows a message box (the release build has no console under `windows_subsystem = "windows"`).
fn report_startup_error(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Invora");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup.log"), format!("{msg}\n"));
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(AppState::default()))
        .invoke_handler(tauri::generate_handler![
            get_environment,
            get_initial_file,
            load_model,
            generate_preset_cmd,
            export_preset_cmd,
            install_preset_cmd,
            invalidate_split_cmd,
            split_model_cmd,
            suggest_cuts_cmd,
            stroke_to_cut_cmd,
            split_multi_cmd,
            split_by_color_cmd,
            export_split_cmd,
            compute_cost_cmd,
            run_slicer_cmd,
            save_prices_cmd,
            reveal_path_cmd,
            check_for_updates,
            apply_update,
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        report_startup_error(&format!("error while running Invora Print Studio: {e}"));
        std::process::exit(1);
    }
}
