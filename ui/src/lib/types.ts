export type Lang = "vi" | "en";
export type ThemeMode = "light" | "dark";
export type ViewportTool = "orbit" | "pick" | "brush" | "seam";
export type BrushShape = "auto" | "patch" | "ring";
export type WorkflowTab ="analyze" | "preset" | "split" | "cost" | "install";

export type Material =
  | "EnderPla"
  | "Pla"
  | "PlaPlus"
  | "PlaMatte"
  | "PlaSilk"
  | "HyperPla"
  | "Petg"
  | "PetgSilk"
  | "PetgMatte"
  | "Tpu"
  | "Abs"
  | "Asa"
  | "PetgCf";

export type LayerHeightChoice =
  | "Auto"
  | "Lh008"
  | "Lh012"
  | "Lh016"
  | "Lh020"
  | "Lh024"
  | "Lh028";

export type OrientationMode = "Auto" | "FaceDown" | "FaceUp";

export type SupportModeOverride =
  | "Auto"
  | "Off"
  | "TreeOrganic"
  | "TreeSlim"
  | "TreeHybrid"
  | "NormalSnug";

export type SupportInterfaceMaterial = "Same" | "PetgForPla" | "PlaForPetg";

export type BrimOverride =
  | "Auto"
  | "NoBrim"
  | "OuterOnly"
  | "AutoBrim"
  | "BrimEars"
  | "OuterAndInner";

export type ToggleOverride = "Auto" | "On" | "Off";

export type EvnTariff =
  | "Tier1"
  | "Tier2"
  | "Tier3"
  | "Tier4"
  | "Tier5"
  | "Commercial"
  | { Custom: number };

export interface PowerSettings {
  printer_watts: number;
  tariff: EvnTariff;
  vat_pct: number;
}

export interface PresetRequest {
  preset_name: string | null;
  printer: string;
  nozzle: string;
  material: Material;
  layer_height: LayerHeightChoice;
  archetype_override: string | null;
  orientation_mode: OrientationMode;
  support_mode: SupportModeOverride;
  support_on_build_plate_only: boolean | null;
  support_interface_material: SupportInterfaceMaterial;
  support_interface_filament_slot: number | null;
  brim_override: BrimOverride;
  brim_width_mm: number | null;
  color_mode_override: string | null;
  estimated_swaps_override: number | null;
  part_height_override_mm: number | null;
  light_colors: boolean;
  ironing: ToggleOverride;
  scarf_seam: ToggleOverride;
  wall_loops_override: number | null;
  infill_pattern_override: string | null;
  infill_density_override: number | null;
  custom_overrides: Record<string, string>;
  batch_qty: number;
  price_per_kg_vnd: number | null;
}

export const DEFAULT_PRESET_REQUEST: PresetRequest = {
  preset_name: null,
  printer: "SPARKX i7",
  nozzle: "0.4",
  material: "EnderPla",
  layer_height: "Auto",
  archetype_override: null,
  orientation_mode: "Auto",
  support_mode: "Auto",
  support_on_build_plate_only: null,
  support_interface_material: "Same",
  support_interface_filament_slot: null,
  brim_override: "Auto",
  brim_width_mm: null,
  color_mode_override: null,
  estimated_swaps_override: null,
  part_height_override_mm: null,
  light_colors: false,
  ironing: "Auto",
  scarf_seam: "Auto",
  wall_loops_override: null,
  infill_pattern_override: null,
  infill_density_override: null,
  custom_overrides: {},
  batch_qty: 1,
  price_per_kg_vnd: null,
};

export const DEFAULT_POWER_SETTINGS: PowerSettings = {
  printer_watts: 150,
  tariff: "Tier3",
  vat_pct: 8,
};

export interface CatalogItemDto {
  id: string;
  material: Material;
  name: string;
  min_vnd_per_kg: number;
  default_vnd_per_kg: number;
  max_vnd_per_kg: number;
  current_vnd_per_kg: number;
}

export interface SampleFileDto {
  name: string;
  path: string;
  ext: string;
  size_mb: number;
}

export interface CrealityEnv {
  installed: boolean;
  version_label: string;
  ver_dir: string | null;
  system_process_dir: string | null;
  system_filament_dir: string | null;
  user_dirs: string[];
  preset_version: string;
}

export interface EnvironmentDto {
  creality: CrealityEnv;
  slicer_name: string | null;
  slicer_path: string | null;
  solidcraft_path: string | null;
  evn_effective: string;
  catalog: CatalogItemDto[];
  samples: SampleFileDto[];
  app_version: string;
}

export interface PreviewPartDto {
  name: string;
  is_part_b: boolean;
  part_index: number;
  explode_dir: [number, number, number];
  triangle_count: number;
  positions: number[] | Float32Array;
  bbox_min: [number, number, number];
  bbox_max: [number, number, number];
  color_hex?: string | null;
  vertex_colors?: number[] | Float32Array | null;
  normals?: number[] | Float32Array | null;
}

export interface MeshSummaryDto {
  part_count: number;
  total_triangles: number;
  bbox_mm: [number, number, number];
  bbox_min: [number, number, number];
  bbox_max: [number, number, number];
  volume_cm3: number;
  all_watertight: boolean;
}

export interface AnalysisReport {
  bbox_mm: {
    x?: number;
    y?: number;
    z?: number;
    z_min?: number;
    z_max?: number;
    size_x?: number;
    size_y?: number;
    size_z?: number;
    min_x?: number;
    max_x?: number;
    min_y?: number;
    max_y?: number;
    min_z?: number;
    max_z?: number;
  };
  volume_cm3: number;
  triangle_count?: number;
  total_triangles?: number;
  overhangs: {
    area_over_45_mm2?: number;
    area_over_55_mm2?: number;
    area_over_65_mm2?: number;
    true_overhang_45_55_mm2?: number;
    true_overhang_55_65_mm2?: number;
    true_overhang_65_plus_mm2?: number;
    needs_support: boolean;
  };
  color_analysis?: {
    body_or_extruder_count: number;
    estimated_swaps: number;
    color_mode: string;
    has_paint_color?: boolean;
  };
  colors?: {
    distinct_colors: number;
    estimated_swaps: number;
    color_mode: string;
  };
  classification: {
    archetype: string;
    confidence: number;
    reasons: string[];
  };
  fits_build_volume?: boolean;
}

export interface EffectiveSummary {
  preset_name: string;
  inherits: string;
  archetype: string;
  material: Material;
  layer_height_mm: string;
  part_height_mm: number;
  orientation_mode: string;
  support_mode: string;
  support_on_build_plate_only: boolean;
  support_critical_regions_only: boolean;
  brim_type: string;
  brim_width_mm: number;
  iron_flat_top: boolean;
  enable_scarf: boolean;
  wall_loops: number;
  wall_sequence: string;
  infill_pattern: string;
  infill_density_pct: number;
  color_mode: string;
  estimated_swaps: number;
}

export interface ValidationResult {
  valid: boolean;
  errors: string[];
  warnings: string[];
}

export interface GeneratedPresetBundle {
  preset: Record<string, unknown>;
  preset_json_pretty: string;
  effective: EffectiveSummary;
  validation: ValidationResult;
  warnings: string[];
}

export interface SlicerMetrics {
  filament_g: number;
  print_hours: number;
  source_label: string;
}

export interface CostBreakdown {
  filament_g: number;
  filament_vnd: number;
  kwh: number;
  power_vnd: number;
  total_vnd: number;
  per_unit_vnd: number;
  print_hours: number;
  vat_pct: number;
  watts: number;
  rate_vnd_per_kwh: number;
  source: "Slicer" | "SlicerMetadata3mf" | "Calibrated" | "Estimate";
  source_detail: string;
}

export interface LoadModelResponse {
  file_path: string;
  file_name: string;
  is_3mf: boolean;
  mesh_summary: MeshSummaryDto;
  analysis: AnalysisReport | null;
  bundle: GeneratedPresetBundle | null;
  bundle_error: string | null;
  slicer_metrics: SlicerMetrics | null;
  cost: CostBreakdown;
  preview_parts: PreviewPartDto[];
  color_count?: number;
}

export interface SplitRequestDto {
  mode: "auto" | "manual_z";
  z_mm: number;
  joint: "tapered" | "keyed" | "dovetail";
  radial_clear: number;
  axial_clear: number;
  chamfer: number;
  min_wall: number;
  arrange_plate: boolean;
}

export interface JointSiteDto {
  id: number;
  center: [number, number, number];
  radius_mm: number;
  depth_mm: number;
  wall_mm: number;
  kind: string;
}

export interface SplitReportDto {
  plane_origin: [number, number, number];
  plane_normal: [number, number, number];
  cap_area_mm2: number;
  joints: JointSiteDto[];
  min_wall_ok: boolean;
  warnings: string[];
  watertight_a: boolean;
  watertight_b: boolean;
  orig_volume_mm3: number;
  vol_a_mm3: number;
  vol_b_mm3: number;
  volume_error_pct: number;
  min_measured_wall_mm: number;
  cap_gap_mm: number;
  measured_radial_clear_mm: number;
  measured_axial_clear_mm: number;
  interlock_depth_mm: number;
}

export interface SplitResponseDto {
  result_id: number;
  report: SplitReportDto;
  part_count: number;
  preview_parts: PreviewPartDto[];
}

export interface CutSpecDto {
  id: number;
  label: string;
  origin: [number, number, number];
  normal: [number, number, number];
  radius_mm: number | null;
  joint: "tapered" | "keyed" | "dovetail";
  radial_clear: number;
  axial_clear: number;
  chamfer: number;
  min_wall: number;
  enabled: boolean;
  /** Ordered CAD-mm points. Surface seams close implicitly, without repeating the first knot. */
  stroke?: [number, number, number][];
  closed_contour?: boolean;
  allow_unjointed?: boolean;
  stroke_normals?: [number, number, number][];
  /** Planar cut, local contour patch, or a strict paired surface seam. */
  stroke_kind?: "ring" | "patch" | "seam";
}

export type CameraPreset = "iso" | "front" | "back" | "left" | "right" | "top" | "bottom" | "home" | "fit";

export type SmallPatchPolicy = "separate_unjointed" | "merge_adjacent";

export interface ColorSplitRequestDto {
  joint: "tapered" | "keyed" | "dovetail";
  radial_clear: number;
  axial_clear: number;
  chamfer: number;
  min_wall: number;
  arrange_plate: boolean;
  small_patch_policy: SmallPatchPolicy;
}

export interface ColorSplitResponseDto {
  result_id: number;
  part_count: number;
  color_count: number;
  merged_patch_count: number;
  unjointed_patch_count: number;
  all_watertight: boolean;
  warnings: string[];
  reports: SplitReportDto[];
  preview_parts: PreviewPartDto[];
}

export interface MultiSplitResponseDto {
  result_id: number;
  /** Detached part indices in collision-free insertion order for surface seams. */
  assembly_order?: number[];
  part_count: number;
  all_watertight: boolean;
  warnings: string[];
  reports: SplitReportDto[];
  preview_parts: PreviewPartDto[];
}

export interface ActionOutcomeDto {
  ok: boolean;
  message: string;
  paths: string[];
}

export interface UpdateInfoDto {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  release_url: string;
  download_url: string | null;
  asset_name: string | null;
  release_notes: string;
  published_at: string;
  repo_used: string;
}
