pub mod analyzer;
pub mod costing;
pub mod color_split;
pub(crate) mod contour_cut;
pub mod installer;
pub mod mesh;
pub mod preset;
pub mod preview3d;
pub mod slicer;
pub mod solidcraft;
pub mod splitter;
mod seam_seat;
mod seam_sweep;
pub use splitter::surface::{arrange_surface_parts, suggest_surface_seams, surface_seam_from_points, SurfaceSeam};
pub mod validator;

pub use analyzer::{
    analyze_3mf, AnalysisReport, Archetype, BBoxMm, Classification, ColorAnalysis,
    OverhangMetrics, SlicingRecommendations, ThinFeatureMetrics,
};
pub use costing::{
    compute_cost_breakdown, filament_catalog, CalFactor, CalibrationStore, CostBreakdown,
    CostSource, EvnTariff, FilamentSpec, PowerSettings, PriceStore, EVN_TARIFF_EFFECTIVE,
};
pub use installer::{
    discover_creality_env, export_next_to_3mf, export_preset_json, format_preset_json_pretty,
    install_filament_preset, install_process_preset, resolve_filament_base_id, resolve_inherits,
    reveal_in_explorer, CrealityEnv, InstallReport,
};
pub use color_split::{split_by_color, ColorSplitParams, ColorSplitPart, ColorSplitResult, SmallPatchPolicy};
pub use mesh::{
    load_colored_parts, load_parts, write_3mf, write_3mf_colored, write_stl_binary, ColorPaletteItem, ColoredPart, LoadedModelColors, Mesh, PartMesh,
};
pub use preview3d::{OrbitCamera, PreviewPart, Viewport3D};
pub use preset::{
    estimate_cost, generate_companion_filament_preset, generate_process_preset,
    sanitize_preset_name_from_path, snap_layer_height, BrimOverride, CompanionChecks,
    CompanionFilamentPreset, CostEstimate, EffectiveSummary, GeneratedPresetBundle,
    LayerHeightChoice, Material, OrientationMode, PresetRequest, SupportInterfaceMaterial,
    SupportModeOverride, ToggleOverride,
};
pub use slicer::{
    discover_slicer, parse_3mf_slicer_metadata, parse_gcode_footer, slice_with_cli, SlicerBinary,
    SlicerKind, SlicerMetrics,
};
pub use solidcraft::{export_and_launch_solidcraft, find_solidcraft, SolidCraftLaunchOutcome};
pub use splitter::{
    arrange_for_plate, cut_from_stroke, cut_from_stroke_classified, cut_from_stroke_classified_parts, split, split_contour_cut, split_multi, split_multi_ex, split_parts, split_plane_only,
    suggest_cuts, ContourCut, CutSpec, JointKind, MultiCutItem,
    JointSite, MultiSplitPart, MultiSplitResult, SplitMode, SplitParams, SplitReport, SplitResult,
};
pub use validator::{
    schema, validate_filament_preset, validate_preset, validate_preset_json_str, CrealitySchema, ValidationResult,
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map, Value};
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempPath {
        path: PathBuf,
    }

    impl TempPath {
        fn new_file(file_name: &str) -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "invora_studio_test_{}_{}",
                std::process::id(),
                seq
            ));
            std::fs::create_dir_all(&dir).expect("create temp test dir");
            Self {
                path: dir.join(file_name),
            }
        }

        fn new_dir(label: &str) -> Self {
            let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "invora_studio_{}_{}_{}",
                label,
                std::process::id(),
                seq
            ));
            std::fs::create_dir_all(&dir).expect("create temp dir");
            Self { path: dir }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            if self.path.is_dir() {
                let _ = std::fs::remove_dir_all(&self.path);
            } else if let Some(parent) = self.path.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }

    #[derive(Default)]
    struct MeshBuilder {
        verts: Vec<(f64, f64, f64)>,
        tris: Vec<(usize, usize, usize)>,
    }

    impl MeshBuilder {
        fn add_box(&mut self, x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) {
            let b = self.verts.len();
            self.verts.extend_from_slice(&[
                (x0, y0, z0),
                (x1, y0, z0),
                (x1, y1, z0),
                (x0, y1, z0),
                (x0, y0, z1),
                (x1, y0, z1),
                (x1, y1, z1),
                (x0, y1, z1),
            ]);
            // Outward-facing CCW triangles
            self.tris.extend_from_slice(&[
                // Bottom (nz = -1)
                (b, b + 2, b + 1),
                (b, b + 3, b + 2),
                // Top (nz = +1)
                (b + 4, b + 5, b + 6),
                (b + 4, b + 6, b + 7),
                // Front y=y0 (ny = -1)
                (b, b + 1, b + 5),
                (b, b + 5, b + 4),
                // Back y=y1 (ny = +1)
                (b + 3, b + 7, b + 6),
                (b + 3, b + 6, b + 2),
                // Left x=x0 (nx = -1)
                (b, b + 4, b + 7),
                (b, b + 7, b + 3),
                // Right x=x1 (nx = +1)
                (b + 1, b + 2, b + 6),
                (b + 1, b + 6, b + 5),
            ]);
        }

        fn add_pyramid(
            &mut self,
            x0: f64,
            x1: f64,
            y0: f64,
            y1: f64,
            z_base: f64,
            z_apex: f64,
        ) {
            let b = self.verts.len();
            let cx = 0.5 * (x0 + x1);
            let cy = 0.5 * (y0 + y1);
            self.verts.extend_from_slice(&[
                (x0, y0, z_base),
                (x1, y0, z_base),
                (x1, y1, z_base),
                (x0, y1, z_base),
                (cx, cy, z_apex),
            ]);
            // Outward-facing CCW triangles (4 sloped faces + base)
            self.tris.extend_from_slice(&[
                (b, b + 2, b + 1),
                (b, b + 3, b + 2),
                (b, b + 1, b + 4),
                (b + 1, b + 2, b + 4),
                (b + 2, b + 3, b + 4),
                (b + 3, b, b + 4),
            ]);
        }

        fn to_mesh_xml(&self) -> String {
            let mut s = String::from("<mesh><vertices>");
            for &(x, y, z) in &self.verts {
                s.push_str(&format!(r#"<vertex x="{x:.4}" y="{y:.4}" z="{z:.4}"/>"#));
            }
            s.push_str("</vertices><triangles>");
            for &(v1, v2, v3) in &self.tris {
                s.push_str(&format!(r#"<triangle v1="{v1}" v2="{v2}" v3="{v3}"/>"#));
            }
            s.push_str("</triangles></mesh>");
            s
        }
    }

    fn write_zip_entries(dest: &Path, entries: &[(&str, &str)]) {
        let file = std::fs::File::create(dest).expect("create synthetic 3mf");
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for &(name, body) in entries {
            zip.start_file(name, opts).expect("start zip entry");
            zip.write_all(body.as_bytes()).expect("write zip entry");
        }
        zip.finish().expect("finish synthetic 3mf");
    }

    fn write_standard_3mf(dest: &Path, bodies: &[(&str, &MeshBuilder)]) {
        let mut objects_xml = String::new();
        let mut build_xml = String::new();
        for (idx, &(name, mesh)) in bodies.iter().enumerate() {
            let id = idx + 1;
            objects_xml.push_str(&format!(
                r#"<object id="{id}" name="{name}" type="model">{}</object>"#,
                mesh.to_mesh_xml()
            ));
            build_xml.push_str(&format!(r#"<item objectid="{id}"/>"#));
        }
        let model_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>{objects_xml}</resources>
  <build>{build_xml}</build>
</model>"#
        );
        write_zip_entries(dest, &[("3D/3dmodel.model", &model_xml)]);
    }

    fn get_str<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
        match m.get(k) {
            Some(Value::String(s)) => s.as_str(),
            Some(Value::Array(a)) => a.first().and_then(|v| v.as_str()).unwrap_or(""),
            _ => "",
        }
    }

    #[test]
    fn test_synthetic_flat_multibody_keychain_mating_filter_and_zband() {
        let mut base = MeshBuilder::default();
        base.add_box(0.0, 50.0, 0.0, 25.0, 0.0, 3.0);

        let mut text = MeshBuilder::default();
        text.add_box(10.0, 40.0, 8.0, 17.0, 3.0, 4.2);

        let tmp = TempPath::new_file("synthetic_flat_keychain.3mf");
        write_standard_3mf(tmp.path(), &[("base_black", &base), ("text_white", &text)]);

        let report = analyze_3mf(tmp.path(), "PLA", 0.4, None).expect("analyze synthetic keychain");
        assert_eq!(report.body_count, 2);
        assert_eq!(report.classification.archetype, Archetype::KeychainFlat);
        assert_eq!(report.color_analysis.color_mode, "z-band");
        assert!(
            report.overhangs.mating_filtered_mm2 > 200.0,
            "expected multi-body mating faces to be filtered, got {}",
            report.overhangs.mating_filtered_mm2
        );
        assert!(
            !report.overhangs.needs_support,
            "stacked keychain text must not falsely trigger support"
        );

        let env = CrealityEnv::default();
        let req = PresetRequest {
            material: Material::EnderPla,
            ..Default::default()
        };
        let bundle = generate_process_preset(&req, Some(&report), &env)
            .expect("generate keychain preset");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        assert_eq!(get_str(&bundle.preset, "enable_support"), "0");
        assert_eq!(get_str(&bundle.preset, "overhang_3_4_speed"), "10");
        assert!(
            bundle
                .companion_checks
                .filament_tab
                .iter()
                .any(|s| s.contains("Ender-PLA")),
            "EnderPla material should emit Ender-PLA companion tip"
        );
    }

    #[test]
    fn test_synthetic_thin_tooth_comb_safety_gates() {
        let mut comb = MeshBuilder::default();
        // Solid spine + 20 elongated thin teeth (1.6mm wide x 26mm long)
        comb.add_box(0.0, 100.0, 0.0, 10.0, 0.0, 4.0);
        for i in 0..20 {
            let x0 = 1.0 + i as f64 * 5.0;
            comb.add_box(x0, x0 + 1.6, 10.0, 36.0, 0.0, 4.0);
        }

        // Neutral filename (no "comb" keyword) proves pure geometric thin-fin detection
        let tmp = TempPath::new_file("synthetic_thin_fins_part.3mf");
        write_standard_3mf(tmp.path(), &[("body_main", &comb)]);

        let report = analyze_3mf(tmp.path(), "PLA", 0.4, None).expect("analyze synthetic comb");
        assert!(report.thin_features.has_thin_teeth_or_fins);
        assert_eq!(report.classification.archetype, Archetype::CombThinTeeth);
        assert!(!report.overhangs.needs_support);

        let env = CrealityEnv::default();
        let req = PresetRequest {
            material: Material::Pla,
            ..Default::default()
        };
        let bundle =
            generate_process_preset(&req, Some(&report), &env).expect("generate comb preset");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        let wl: u32 = get_str(&bundle.preset, "wall_loops").parse().unwrap_or(0);
        assert!(wl >= 4, "comb must have wall_loops >= 4, got {wl}");
        assert_eq!(get_str(&bundle.preset, "enable_support"), "0");
        assert_eq!(get_str(&bundle.preset, "ironing_type"), "no ironing");
        assert_eq!(get_str(&bundle.preset, "seam_slope_type"), "none");
        assert_eq!(get_str(&bundle.preset, "elefant_foot_compensation"), "0.14");
    }

    #[test]
    fn test_synthetic_tall_figurine_everywhere_organic_lightning() {
        let mut fig = MeshBuilder::default();
        // Wide base plinth (>= 1200 mm^2 footprint)
        fig.add_box(0.0, 45.0, 0.0, 45.0, 0.0, 20.0);
        // Central torso stem
        fig.add_box(12.0, 33.0, 12.0, 33.0, 20.0, 90.0);
        // Cantilevered overhang shelf sitting above base plinth -> triggers everywhere support
        fig.add_box(2.0, 43.0, 2.0, 43.0, 90.0, 98.0);
        // Sloped pyramidal crown up to Z=150mm -> triggers curved/sculpted top + tall bedslinger guards
        fig.add_pyramid(2.0, 43.0, 2.0, 43.0, 98.0, 150.0);

        let tmp = TempPath::new_file("synthetic_tall_figurine.3mf");
        write_standard_3mf(tmp.path(), &[("sculpture", &fig)]);

        let report =
            analyze_3mf(tmp.path(), "PLA", 0.4, None).expect("analyze synthetic tall figurine");
        assert!((report.bbox_mm.z - 150.0).abs() < 0.1);
        assert_eq!(report.classification.archetype, Archetype::FigurineTrophy);
        assert!(report.overhangs.needs_support);
        assert!(report.overhangs.needs_everywhere_support);

        let env = CrealityEnv::default();
        let req = PresetRequest {
            material: Material::Pla,
            ..Default::default()
        };
        let bundle =
            generate_process_preset(&req, Some(&report), &env).expect("generate figurine preset");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        assert_eq!(get_str(&bundle.preset, "enable_support"), "1");
        assert_eq!(get_str(&bundle.preset, "support_on_build_plate_only"), "0");
        assert_eq!(get_str(&bundle.preset, "support_style"), "organic");
        assert_eq!(get_str(&bundle.preset, "sparse_infill_pattern"), "lightning");
        assert_eq!(
            get_str(&bundle.preset, "tree_support_adaptive_layer_height"),
            "0"
        );
        assert_eq!(
            get_str(&bundle.preset, "independent_support_layer_height"),
            "1"
        );
        assert_eq!(get_str(&bundle.preset, "support_line_width"), "0.36");
        assert_eq!(get_str(&bundle.preset, "tree_support_wall_count"), "0");
        assert_eq!(
            get_str(&bundle.preset, "tree_support_branch_diameter_double_wall"),
            "2.8"
        );
        assert_eq!(get_str(&bundle.preset, "travel_acceleration"), "2800");
        assert_eq!(get_str(&bundle.preset, "support_interface_pattern"), "rectilinear");
        assert_eq!(get_str(&bundle.preset, "support_interface_top_layers"), "3");
        assert_eq!(get_str(&bundle.preset, "support_base_pattern"), "hollow");
        assert_eq!(get_str(&bundle.preset, "speed_limit_to_height_enable"), "1");
        assert_eq!(get_str(&bundle.preset, "wipe_before_external_loop"), "0");
        assert!(bundle.cost_estimate.is_some());
    }

    #[test]
    fn test_synthetic_functional_case_enclosure() {
        let mut enclosure = MeshBuilder::default();
        // Open-top hollow box (80 x 50 x 28 mm, 3 mm walls & floor, zero internal overhang seams)
        enclosure.add_box(3.0, 77.0, 3.0, 47.0, 0.0, 3.0); // inset floor
        enclosure.add_box(0.0, 80.0, 0.0, 3.0, 0.0, 28.0); // front wall
        enclosure.add_box(0.0, 80.0, 47.0, 50.0, 0.0, 28.0); // back wall
        enclosure.add_box(0.0, 3.0, 3.0, 47.0, 0.0, 28.0); // left wall
        enclosure.add_box(77.0, 80.0, 3.0, 47.0, 0.0, 28.0); // right wall

        // Neutral filename proves pure geometric enclosure detection
        let tmp = TempPath::new_file("synthetic_hollow_part.3mf");
        write_standard_3mf(tmp.path(), &[("shell_body", &enclosure)]);

        let report =
            analyze_3mf(tmp.path(), "PETG", 0.4, None).expect("analyze synthetic enclosure");
        assert_eq!(report.classification.archetype, Archetype::FunctionalCase);
        assert!(!report.overhangs.needs_support);

        let env = CrealityEnv::default();
        let req = PresetRequest {
            material: Material::Petg,
            ..Default::default()
        };
        let bundle =
            generate_process_preset(&req, Some(&report), &env).expect("generate case preset");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        assert_eq!(get_str(&bundle.preset, "enable_support"), "0");
        assert_eq!(
            get_str(&bundle.preset, "wall_sequence"),
            "outer wall/inner wall"
        );
        assert_eq!(get_str(&bundle.preset, "elefant_foot_compensation"), "0.13");
        assert_eq!(get_str(&bundle.preset, "sparse_infill_pattern"), "crosshatch");
        assert_eq!(get_str(&bundle.preset, "seam_slope_type"), "none");
    }

    #[test]
    fn test_synthetic_3mf_production_extension_components_and_transform() {
        let mut unit_box = MeshBuilder::default();
        // 20 x 15 x 10 mm local box
        unit_box.add_box(0.0, 20.0, 0.0, 15.0, 0.0, 10.0);

        let mut neg_box = MeshBuilder::default();
        neg_box.add_box(0.0, 100.0, 0.0, 100.0, 0.0, 100.0);

        let part_model_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <resources>
    <object id="1" type="model">{}</object>
    <object id="2" type="model">{}</object>
  </resources>
</model>"#,
            unit_box.to_mesh_xml(),
            neg_box.to_mesh_xml()
        );

        // Component applies 2x uniform scale + translate(10, 20, 5);
        // Build item applies translate(0, 0, 10) -> final bbox: 40 x 30 x 20 mm, Z in [15, 35].
        let root_model_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter"
       xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"
       xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"
       requiredextensions="p">
  <resources>
    <object id="10" type="model">
      <components>
        <component p:path="/3D/Objects/part_mesh.model" objectid="1" transform="2 0 0 0 2 0 0 0 2 10 20 5"/>
        <component p:path="/3D/Objects/part_mesh.model" objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>
      </components>
    </object>
  </resources>
  <build>
    <item objectid="10" transform="1 0 0 0 1 0 0 0 1 0 0 10"/>
  </build>
</model>"#;

        let model_settings_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<config>
  <object id="10">
    <metadata key="name" value="ProductionAssembly"/>
    <part id="1" subtype="normal_part">
      <metadata key="name" value="ScaledBody"/>
      <metadata key="extruder" value="1"/>
    </part>
    <part id="2" subtype="negative_part">
      <metadata key="name" value="CutoutVolume"/>
    </part>
  </object>
</config>"#;

        let tmp = TempPath::new_file("synthetic_prod_ext.3mf");
        write_zip_entries(
            tmp.path(),
            &[
                ("3D/3dmodel.model", root_model_xml),
                ("3D/Objects/part_mesh.model", &part_model_xml),
                ("Metadata/model_settings.config", model_settings_xml),
            ],
        );

        let report =
            analyze_3mf(tmp.path(), "PLA", 0.4, None).expect("analyze production-extension 3mf");
        assert_eq!(report.schema_format, "production_extension");
        assert_eq!(report.body_count, 1, "negative_part must be excluded");
        assert!(
            (report.bbox_mm.x - 40.0).abs() < 0.05,
            "expected X=40mm, got {}",
            report.bbox_mm.x
        );
        assert!(
            (report.bbox_mm.y - 30.0).abs() < 0.05,
            "expected Y=30mm, got {}",
            report.bbox_mm.y
        );
        assert!(
            (report.bbox_mm.z - 20.0).abs() < 0.05,
            "expected Z=20mm, got {}",
            report.bbox_mm.z
        );
        assert!(
            (report.bbox_mm.z_min - 15.0).abs() < 0.05,
            "expected z_min=15mm (composed component + build transform), got {}",
            report.bbox_mm.z_min
        );
        assert!(
            (report.bbox_mm.z_max - 35.0).abs() < 0.05,
            "expected z_max=35mm, got {}",
            report.bbox_mm.z_max
        );
        assert!(
            (report.volume_cm3 - 24.0).abs() < 0.1,
            "expected 24.0 cm^3 scaled volume, got {}",
            report.volume_cm3
        );

        let env = CrealityEnv::default();
        let req = PresetRequest {
            material: Material::EnderPla,
            layer_height: LayerHeightChoice::Lh012,
            ..Default::default()
        };
        let bundle =
            generate_process_preset(&req, Some(&report), &env).expect("generate prod-ext preset");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        assert_eq!(
            get_str(&bundle.preset, "inherits"),
            "0.12mm Fine @SPARKX i7 0.4 nozzle"
        );
    }

    #[test]
    fn test_companion_filament_preset_format() {
        let env = CrealityEnv::default();
        for mat in [
            Material::EnderPla,
            Material::Pla,
            Material::PlaMatte,
            Material::PlaSilk,
            Material::Petg,
        ] {
            let fp = generate_companion_filament_preset(mat, "SPARKX i7", "0.4", &env);
            assert!(fp.name.contains("@SPARKX i7 0.4 nozzle"));
            assert_eq!(
                fp.preset.get("filament_settings_id"),
                Some(&json!([fp.name]))
            );
            assert!(fp
                .preset
                .get("support_material_interface_fan_speed")
                .unwrap()
                .is_array());
            assert!(fp.preset.get("overhang_fan_threshold").unwrap().is_array());
            assert!(fp.preset.get("nozzle_temperature").unwrap().is_array());
            if matches!(mat, Material::EnderPla | Material::Pla | Material::PlaMatte) {
                assert_eq!(
                    fp.preset.get("support_material_interface_fan_speed"),
                    Some(&json!(["100"]))
                );
                assert_eq!(fp.preset.get("fan_max_speed"), Some(&json!(["100"])));
            }
        }
    }

    #[test]
    fn test_dissimilar_support_interface_guards() {
        let env = CrealityEnv::default();
        let req = PresetRequest {
            preset_name: Some("Test Dissimilar".to_string()),
            material: Material::Pla,
            support_mode: SupportModeOverride::TreeOrganic,
            support_interface_material: SupportInterfaceMaterial::PetgForPla,
            support_interface_filament_slot: Some(2),
            ..Default::default()
        };
        let bundle = generate_process_preset(&req, None, &env).expect("generate dissimilar");
        assert!(
            bundle.validation.valid,
            "validation errors: {:?}",
            bundle.validation.errors
        );
        assert_eq!(get_str(&bundle.preset, "support_top_z_distance"), "0");
        assert_eq!(get_str(&bundle.preset, "flush_into_infill"), "0");
        assert_eq!(get_str(&bundle.preset, "flush_into_support"), "0");
        assert!(bundle.warnings.iter().any(|w| w.contains("700-900")));
    }

    #[test]
    fn test_validator_rejects_invalid_and_legacy_patterns() {
        let env = CrealityEnv::default();
        let req = PresetRequest {
            preset_name: Some("Valid Base".to_string()),
            material: Material::Pla,
            support_mode: SupportModeOverride::TreeOrganic,
            ..Default::default()
        };
        let base = generate_process_preset(&req, None, &env)
            .expect("valid base")
            .preset;
        assert!(validate_preset(&base).valid);

        // 1. Bare number rejected
        let mut bad_num = base.clone();
        bad_num.insert("wall_loops".to_string(), json!(3));
        let res = validate_preset(&bad_num);
        assert!(!res.valid);
        assert!(res.errors.iter().any(|e| e.contains("wall_loops")));

        // 2. Forbidden key support_ironing rejected
        let mut bad_key = base.clone();
        bad_key.insert("support_ironing".to_string(), json!("1"));
        let res = validate_preset(&bad_key);
        assert!(!res.valid);
        assert!(res.errors.iter().any(|e| e.contains("support_ironing")));

        // 3. Invalid ironing_pattern="rectilinear" rejected
        let mut bad_iron = base.clone();
        bad_iron.insert("ironing_pattern".to_string(), json!("rectilinear"));
        let res = validate_preset(&bad_iron);
        assert!(!res.valid);
        assert!(res.errors.iter().any(|e| e.contains("zig-zag")));

        // 4. Grid infill rejected
        let mut bad_grid = base.clone();
        bad_grid.insert("sparse_infill_pattern".to_string(), json!("grid"));
        let res = validate_preset(&bad_grid);
        assert!(!res.valid);
        assert!(res.errors.iter().any(|e| e.contains("grid")));

        // 5. tree_support_adaptive_layer_height="1" rejected
        let mut bad_tree = base.clone();
        bad_tree.insert("tree_support_adaptive_layer_height".to_string(), json!("1"));
        let res = validate_preset(&bad_tree);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("tree_support_adaptive_layer_height")));

        // 6. overhang_3_4_speed > 10 rejected
        let mut bad_ov = base.clone();
        bad_ov.insert("overhang_3_4_speed".to_string(), json!(["25"]));
        let res = validate_preset(&bad_ov);
        assert!(!res.valid);
        assert!(res.errors.iter().any(|e| e.contains("overhang_3_4_speed")));

        // 7. Single-material dense interface spacing < 0.25 rejected
        let mut bad_sp = base.clone();
        bad_sp.insert("support_interface_spacing".to_string(), json!("0.10"));
        let res = validate_preset(&bad_sp);
        assert!(!res.valid);
        assert!(res
            .errors
            .iter()
            .any(|e| e.contains("support_interface_spacing")));
    }

    #[test]
    fn test_validator_hardening_and_filament() {
        let env = CrealityEnv::default();
        let fp = generate_companion_filament_preset(Material::Petg, "SPARKX i7", "0.4", &env);
        let res = validate_filament_preset(&fp.preset);
        assert!(res.valid, "{:?}", res.errors);
        let mut bad = fp.preset.clone();
        bad.insert("fan_max_speed".to_string(), json!("100"));
        bad.insert("bogus".to_string(), json!("1"));
        assert_eq!(validate_filament_preset(&bad).errors.len(), 2);

        let base = generate_process_preset(&PresetRequest::default(), None, &env)
            .expect("gen")
            .preset;
        let mut p = base.clone();
        p.insert("resolution".to_string(), json!("0.5"));
        p.insert("seam_gap".to_string(), json!("abc%"));
        p.insert("version".to_string(), json!("1.2.3"));
        p.insert("from".to_string(), json!("custom"));
        let res = validate_preset(&p);
        for key in ["resolution", "seam_gap", "version", "'from'"] {
            assert!(res.errors.iter().any(|e| e.contains(key)), "{key}: {:?}", res.errors);
        }

        let mut s = base;
        s.insert("enable_support".to_string(), json!("1"));
        s.insert("support_style".to_string(), json!("organic"));
        s.insert("support_type".to_string(), json!("normal(auto)"));
        assert!(validate_preset(&s).errors.iter().any(|e| e.contains("support_type")));
    }

    #[test]
    fn test_export_json_and_overwrite_guard() {
        let env = CrealityEnv::default();
        let req = PresetRequest {
            preset_name: Some("Export Test".to_string()),
            ..Default::default()
        };
        let bundle = generate_process_preset(&req, None, &env).expect("gen");
        let tmp = TempPath::new_file("export_test.json");

        let written = export_preset_json(&bundle.preset, tmp.path(), false).expect("first export");
        assert_eq!(written, tmp.path());
        // Second write without overwrite must fail safely
        assert!(export_preset_json(&bundle.preset, tmp.path(), false).is_err());
        // Overwrite=true succeeds
        export_preset_json(&bundle.preset, tmp.path(), true).expect("overwrite export");
        let text = std::fs::read_to_string(tmp.path()).expect("read back");
        assert!(validate_preset_json_str(&text).valid);
    }

    #[test]
    fn test_install_into_mock_creality_env_and_reveal_guard() {
        let mock_root = TempPath::new_dir("mock_creality");
        let user_default = mock_root.path().join("user").join("default");
        std::fs::create_dir_all(&user_default).expect("create mock user dir");

        let env = CrealityEnv {
            installed: true,
            version_label: "7.3".to_string(),
            ver_dir: Some(mock_root.path().to_path_buf()),
            system_process_dir: None,
            system_filament_dir: None,
            user_dirs: vec![user_default],
            preset_version: "26.11.25.20".to_string(),
        };

        let req = PresetRequest {
            preset_name: Some("Mock Install".to_string()),
            ..Default::default()
        };
        let bundle = generate_process_preset(&req, None, &env).expect("gen");
        let proc_report =
            install_process_preset(&bundle.preset, &env, false).expect("install process");
        assert_eq!(proc_report.written_json_paths.len(), 1);
        assert_eq!(proc_report.written_info_paths.len(), 1);
        assert!(proc_report.written_json_paths[0].exists());
        assert!(proc_report.written_info_paths[0].exists());
        // Overwrite guard must block duplicate install when overwrite=false
        assert!(install_process_preset(&bundle.preset, &env, false).is_err());
        // Overwrite=true succeeds
        assert!(install_process_preset(&bundle.preset, &env, true).is_ok());

        let fil = generate_companion_filament_preset(Material::EnderPla, "SPARKX i7", "0.4", &env);
        let fil_report =
            install_filament_preset(&fil.preset, &env, false).expect("install filament");
        assert_eq!(fil_report.written_json_paths.len(), 1);
        assert!(fil_report.written_info_paths[0].exists());

        // reveal_in_explorer must reject missing paths safely without launching a process
        let missing = mock_root.path().join("does_not_exist_12345.json");
        assert!(reveal_in_explorer(&missing).is_err());
    }
}
