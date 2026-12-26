//! Upgrade E2E: anatomical auto-split + thin fallback (R2), colour split + single-colour export (R3),
//! closed-contour stroke cuts (R4), colour-synced preview decimation.

use glam::Vec3;
use invora_print_studio::analyzer::decode_paint_color_slot;
use invora_print_studio::{
    load_colored_parts, load_parts, split, split_by_color, split_contour_cut, split_multi_ex, split_parts,
    suggest_cuts, write_3mf_colored, write_stl_binary, ColorPaletteItem, ColorSplitParams, ColoredPart, ContourCut,
    CutSpec, JointKind, LoadedModelColors, Mesh, MultiCutItem, PartMesh, SmallPatchPolicy, SplitMode, SplitParams,
};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use zip::write::SimpleFileOptions;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("invora_upgrade_{label}_{}_{id}", std::process::id()));
        std::fs::create_dir_all(&p).expect("create temp dir");
        Self(p)
    }
    fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const BUILD: [f32; 3] = [260.0, 260.0, 255.0];

fn sample(name: &str) -> Option<PathBuf> {
    let p = Path::new(r"C:\Users\Admin\Downloads").join(name);
    if p.exists() {
        Some(p)
    } else {
        eprintln!("skip: {} not found", p.display());
        None
    }
}

fn boxm(lo: Vec3, hi: Vec3) -> Mesh {
    let v = (0..8)
        .map(|i| Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }))
        .collect();
    let t = [
        [0, 2, 3], [0, 3, 1], [4, 5, 7], [4, 7, 6], [0, 1, 5], [0, 5, 4],
        [2, 6, 7], [2, 7, 3], [0, 4, 6], [0, 6, 2], [1, 3, 7], [1, 7, 5],
    ];
    Mesh { v, t: t.to_vec() }
}

/// T-pose humanoid as one voxel-surface manifold (2 mm cells, boxes unioned).
fn humanoid() -> PartMesh {
    let boxes: [([f32; 3], [f32; 3]); 7] = [
        ([-20.0, -10.0, 60.0], [20.0, 10.0, 110.0]),
        ([-8.0, -8.0, 110.0], [8.0, 8.0, 120.0]),
        ([-12.0, -12.0, 120.0], [12.0, 12.0, 160.0]),
        ([-60.0, -8.0, 92.0], [-20.0, 8.0, 108.0]),
        ([20.0, -8.0, 92.0], [60.0, 8.0, 108.0]),
        ([-16.0, -8.0, 0.0], [-2.0, 8.0, 60.0]),
        ([2.0, -8.0, 0.0], [16.0, 8.0, 60.0]),
    ];
    let solid = |i: [i32; 3]| {
        let c = i.map(|k| 2.0 * k as f32 + 1.0);
        boxes.iter().any(|(l, h)| (0..3).all(|a| c[a] > l[a] && c[a] < h[a]))
    };
    let (mut ids, mut m) = (HashMap::new(), Mesh::default());
    let mut vid = |p: [i32; 3], m: &mut Mesh| {
        *ids.entry(p).or_insert_with(|| {
            m.v.push(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2.0);
            m.v.len() as u32 - 1
        })
    };
    for x in -31..31 {
        for y in -7..7 {
            for z in 0..80 {
                if !solid([x, y, z]) {
                    continue;
                }
                for a in 0..3 {
                    for s in [-1, 1] {
                        let mut nb = [x, y, z];
                        nb[a] += s;
                        if solid(nb) {
                            continue;
                        }
                        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
                        let mut base = [x, y, z];
                        base[a] += (s > 0) as i32;
                        let q = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(du, dv)| {
                            let mut p = base;
                            p[u] += du;
                            p[v] += dv;
                            vid(p, &mut m)
                        });
                        let w = if s > 0 { [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] } else { [[q[0], q[2], q[1]], [q[0], q[3], q[2]]] };
                        m.t.extend(w);
                    }
                }
            }
        }
    }
    assert!(m.is_watertight());
    PartMesh { name: "humanoid".into(), mesh: m }
}

fn all_watertight(parts: &[PartMesh]) -> bool {
    parts.iter().all(|p| !p.mesh.t.is_empty() && p.mesh.is_watertight())
}

#[test]
fn e2e_r2_anatomical_neck_auto_and_comb_fallback() {
    // Synthetic humanoid: Auto finds the neck and splits into jointed watertight halves.
    let h = humanoid();
    let cuts = suggest_cuts(std::slice::from_ref(&h));
    let h_neck = cuts
        .iter()
        .find(|c| c.label.contains("Neck") || c.label.contains("Cổ"))
        .unwrap_or_else(|| panic!("no neck in {cuts:?}"));
    assert!((108.0..122.0).contains(&h_neck.origin.z), "humanoid suggested neck {:?}", h_neck.origin);
    let r = split(&h.mesh, &SplitParams::default()).unwrap();
    assert!(r.report.watertight_a && r.report.watertight_b && r.part_a.is_watertight() && r.part_b.is_watertight());
    assert!(!r.report.joints.is_empty());
    assert!((108.0..122.0).contains(&r.report.plane_origin.z), "{:?}", r.report.plane_origin);

    // Real Goku bust (optional): R1 neck-base cut (85..=88 mm) + R2 3-part split preserving Base + emblem.
    if let Some(p) = sample("Goku+bust.3mf") {
        let parts = load_parts(&p).unwrap();
        let cuts = suggest_cuts(&parts);
        assert_eq!(cuts.len(), 2, "expected Neck + Pedestal cuts on Goku, got {cuts:?}");
        let neck = cuts
            .iter()
            .find(|c| c.label.starts_with("Neck /") || c.label.contains("Cổ"))
            .expect("Goku neck suggestion");
        assert!(
            (85.0..=88.0).contains(&neck.origin.z),
            "expected Goku neck in 85..=88 mm, got {}",
            neck.origin.z
        );
        let pedestal = cuts
            .iter()
            .find(|c| c.label.starts_with("Neck/waist") || c.label.starts_with("Pedestal"))
            .expect("Goku pedestal suggestion");
        assert!(
            (25.0..=30.0).contains(&pedestal.origin.z),
            "expected Goku pedestal near 27.4 mm, got {}",
            pedestal.origin.z
        );
        assert!(pedestal.normal.z < -0.99, "expected pedestal normal -Z, got {:?}", pedestal.normal);

        let items: Vec<MultiCutItem> = cuts
            .iter()
            .map(|c| MultiCutItem::Plane { spec: c.clone(), allow_unjointed: false })
            .collect();
        let multi = split_multi_ex(&parts, &items, true, BUILD).unwrap();
        assert_eq!(
            multi.parts.len(),
            3,
            "expected 3 parts (Base, Torso, Head), got {:?}",
            multi.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>()
        );
        assert!(
            multi.all_watertight && multi.parts.iter().all(|p| p.part.mesh.is_watertight()),
            "Goku 3-part split not watertight: {:?}",
            multi.warnings
        );
        assert!(
            multi.parts.iter().all(|p| !p.part.name.starts_with("logo_0")),
            "logo_0 emblem must be merged into Base: {:?}",
            multi.parts.iter().map(|p| &p.part.name).collect::<Vec<_>>()
        );
        let bboxes: Vec<(Vec3, Vec3)> = multi.parts.iter().map(|p| p.part.mesh.bbox().unwrap()).collect();
        assert!(bboxes.iter().all(|(lo, _)| lo.z.abs() < 1e-3), "all parts must rest at z=0: {bboxes:?}");
        for i in 0..bboxes.len() {
            for j in i + 1..bboxes.len() {
                assert!(
                    bboxes[i].1.x <= bboxes[j].0.x
                        || bboxes[j].1.x <= bboxes[i].0.x
                        || bboxes[i].1.y <= bboxes[j].0.y
                        || bboxes[j].1.y <= bboxes[i].0.y,
                    "XY bbox overlap between part {i} and {j}: {:?} vs {:?}",
                    bboxes[i],
                    bboxes[j]
                );
            }
        }
        let dirs: Vec<Vec3> = multi.parts.iter().map(|p| p.explode_dir).collect();
        assert!(
            dirs.contains(&-Vec3::Z) && dirs.contains(&Vec3::ZERO) && dirs.contains(&Vec3::Z),
            "expected -Z, ZERO, +Z explode dirs, got {dirs:?}"
        );

        let (out, reports) = split_parts(&parts, &SplitParams { mode: SplitMode::Auto, ..Default::default() }).unwrap();
        assert!(all_watertight(&out) && !reports.is_empty());
    }

    // Thin 3 mm plate: Auto never errors; ManualPlane still reports the missing joint room.
    let plate = PartMesh { name: "plate".into(), mesh: boxm(Vec3::ZERO, Vec3::new(100.0, 60.0, 3.0)) };
    let (out, reports) = split_parts(std::slice::from_ref(&plate), &SplitParams { mode: SplitMode::Auto, ..Default::default() })
        .expect("Auto must fall back, never Err(No room)");
    assert!(out.len() >= 2 && all_watertight(&out));
    assert!(reports.iter().all(|r| r.joints.is_empty()));
    let manual = SplitParams {
        mode: SplitMode::ManualPlane { origin: Vec3::new(50.0, 30.0, 1.5), normal: Vec3::X },
        ..Default::default()
    };
    let e = split(&plate.mesh, &manual).unwrap_err();
    assert!(e.contains("No room"), "{e}");

    // Real comb (optional).
    if let Some(p) = sample("Comb_Gia_Han.3mf") {
        let parts = load_parts(&p).unwrap();
        assert_eq!(parts.len(), 4, "expected 4 parts in Comb_Gia_Han.3mf");
        let (out, reports) = split_parts(&parts, &SplitParams { mode: SplitMode::Auto, ..Default::default() }).unwrap();
        assert!(!out.is_empty() && out.iter().all(|p| !p.mesh.t.is_empty()));
        assert!(all_watertight(&out));
        assert!(reports.iter().all(|r| r.plane_normal.z.abs() < 0.5), "comb must not be cut along 3 mm Z: {reports:?}");
    }

    // R1 humanoid neck clearance above torso step (110.0 mm).
    assert!(h_neck.origin.z >= 111.0, "humanoid suggested neck z={} < 111.0", h_neck.origin.z);
    assert!(r.report.plane_origin.z >= 111.0, "humanoid auto split z={} < 111.0", r.report.plane_origin.z);
}

/// 80 mm bar (20x20 section) in 10 mm slabs painted slots 1..8, plus a 0.3 mm sliver (slot 9) at the end.
fn write_painted_bar(path: &Path) {
    let paints = ["4", "8", "0C", "1C", "2C", "3C", "4C", "5C", "6C"];
    let mut xs: Vec<f32> = (0..=8).map(|i| i as f32 * 10.0).collect();
    xs.push(80.3);
    let (mut verts, mut tris) = (String::new(), String::new());
    for x in &xs {
        for (y, z) in [(0, 0), (20, 0), (20, 20), (0, 20)] {
            verts.push_str(&format!("<vertex x=\"{x}\" y=\"{y}\" z=\"{z}\"/>"));
        }
    }
    let tri = |a: usize, b: usize, c: usize, p: &str| format!("<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\" paint_color=\"{p}\"/>");
    for (i, p) in paints.iter().enumerate() {
        for k in 0..4 {
            let (a, b) = (4 * i + k, 4 * i + (k + 1) % 4);
            let (c, d) = (4 * (i + 1) + (k + 1) % 4, 4 * (i + 1) + k);
            tris.push_str(&tri(a, b, c, p));
            tris.push_str(&tri(a, c, d, p));
        }
    }
    let n = 4 * (xs.len() - 1);
    tris.push_str(&tri(0, 2, 1, paints[0]));
    tris.push_str(&tri(0, 3, 2, paints[0]));
    tris.push_str(&tri(n, n + 1, n + 2, paints[7]));
    tris.push_str(&tri(n, n + 2, n + 3, paints[7]));
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><object id=\"1\" name=\"bar\" type=\"model\"><mesh><vertices>{verts}</vertices><triangles>{tris}</triangles></mesh></object></resources><build><item objectid=\"1\"/></build></model>"
    );
    let ct = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let opts = SimpleFileOptions::default();
    for (name, body) in [("[Content_Types].xml", ct), ("_rels/.rels", rels), ("3D/3dmodel.model", model.as_str())] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn read_zip_entry(path: &Path, name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// Export colour-split parts as single-colour objects and assert the XML/reload invariants.
fn assert_single_color_roundtrip(dir: &TempDir, file: &str, res: &invora_print_studio::ColorSplitResult) {
    let named: Vec<(String, &Mesh, u16, String)> =
        res.parts.iter().map(|p| (p.part.name.clone(), &p.part.mesh, p.color_id, p.color_hex.clone())).collect();
    let refs: Vec<(&str, &Mesh, u16, &str)> = named.iter().map(|(n, m, c, h)| (n.as_str(), *m, *c, h.as_str())).collect();
    let out = dir.join(file);
    write_3mf_colored(&out, &refs).unwrap();
    let xml = read_zip_entry(&out, "3D/3dmodel.model");
    assert!(!xml.contains("paint_color"), "exported XML must carry no paint_color");
    let objects = xml.matches("<object ").count();
    assert_eq!(objects, res.parts.len());
    assert_eq!(xml.matches("pindex=").count(), objects, "exactly one material per object");
    let back = load_colored_parts(&out).unwrap();
    assert_eq!(back.parts.len(), res.parts.len());
    assert!(back.parts.iter().all(|p| p.tri_colors.iter().all(|&c| c == p.default_color_id || p.tri_colors.is_empty())));
}

#[test]
fn e2e_r3_color_split_and_single_color_export() {
    let dir = TempDir::new("color");
    let bar = dir.join("bar.3mf");
    write_painted_bar(&bar);
    let model = load_colored_parts(&bar).unwrap();
    assert_eq!(model.parts.len(), 1);
    let distinct: std::collections::BTreeSet<u16> = model.parts[0].tri_colors.iter().copied().collect();
    assert!(distinct.len() >= 8, "painted slots: {distinct:?}");

    let sep = split_by_color(&model, &ColorSplitParams { small_patch_policy: SmallPatchPolicy::SeparateUnjointed, ..Default::default() }).unwrap();
    assert!(sep.color_count >= 8 && sep.parts.len() >= 8, "{} parts, {:?}", sep.parts.len(), sep.warnings);
    assert!(sep.all_watertight && all_watertight(&sep.parts.iter().map(|p| p.part.clone()).collect::<Vec<_>>()));
    assert_single_color_roundtrip(&dir, "sep.3mf", &sep);

    let merged = split_by_color(&model, &ColorSplitParams { small_patch_policy: SmallPatchPolicy::MergeAdjacent, ..Default::default() }).unwrap();
    assert!(merged.parts.len() >= 8 && merged.parts.len() <= sep.parts.len(), "merged {} sep {} {:?}", merged.parts.len(), sep.parts.len(), merged.warnings);
    assert!(merged.all_watertight, "{:?}", merged.warnings);
    assert_single_color_roundtrip(&dir, "merged.3mf", &merged);

    if let Some(p) = sample("dog+multicolor.3mf") {
        let m = load_colored_parts(&p).unwrap();
        let sep_res = split_by_color(
            &m,
            &ColorSplitParams {
                small_patch_policy: SmallPatchPolicy::SeparateUnjointed,
                arrange_plate: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sep_res.parts.len(), 4, "{:?}", sep_res.warnings);
        assert!(sep_res.all_watertight, "{:?}", sep_res.warnings);
        let placed_joints: Vec<_> = sep_res.reports.iter().flat_map(|r| &r.joints).collect();
        assert!(!placed_joints.is_empty(), "expected >= 1 adaptive micro-joint on dog+multicolor.3mf");
        assert!(
            placed_joints.iter().all(|j| j.radius_mm >= 0.55),
            "micro-joint radius below 0.55 mm: {placed_joints:?}"
        );
        assert!(sep_res.parts.iter().filter(|part| part.has_joints).count() >= 1);

        let merged_res = split_by_color(
            &m,
            &ColorSplitParams { small_patch_policy: SmallPatchPolicy::MergeAdjacent, ..Default::default() },
        )
        .unwrap();
        assert_eq!(merged_res.parts.len(), 1);
        assert_eq!(merged_res.merged_patch_count, 3);
        assert!(merged_res.all_watertight);

        // Smooth + 3MF + STL roundtrip preserves watertightness and z_min bed contact.
        let mut smoothed = sep_res.parts.clone();
        for sp in &mut smoothed {
            let z_before = sp.part.mesh.bbox().unwrap().0.z;
            sp.part.mesh.smooth_surface(4);
            assert!(sp.part.mesh.is_watertight(), "smoothed {} not watertight", sp.part.name);
            let z_after = sp.part.mesh.bbox().unwrap().0.z;
            assert!((z_after - z_before).abs() < 1e-4 && z_after.abs() < 1e-3, "z_min shifted: {z_before} -> {z_after}");
        }
        let smoothed_refs: Vec<(&str, &Mesh, u16, &str)> = smoothed
            .iter()
            .map(|sp| (sp.part.name.as_str(), &sp.part.mesh, sp.color_id, sp.color_hex.as_str()))
            .collect();
        let smoothed_3mf = dir.join("dog_smoothed.3mf");
        write_3mf_colored(&smoothed_3mf, &smoothed_refs).unwrap();
        let reloaded_3mf = load_colored_parts(&smoothed_3mf).unwrap();
        assert_eq!(reloaded_3mf.parts.len(), 4);
        for rp in &reloaded_3mf.parts {
            assert!(rp.part.mesh.is_watertight(), "3MF roundtrip {} not watertight", rp.part.name);
            let z_lo = rp.part.mesh.bbox().unwrap().0.z;
            assert!(z_lo.abs() < 1e-3, "3MF roundtrip {} lost bed contact: z_min={z_lo}", rp.part.name);
        }

        for (i, sp) in smoothed.iter().enumerate() {
            let stl_path = dir.join(&format!("dog_smoothed_{i}.stl"));
            write_stl_binary(&stl_path, &sp.part.mesh).unwrap();
            let stl_loaded = Mesh::load(&stl_path).unwrap();
            assert!(stl_loaded.is_watertight(), "STL roundtrip part {i} not watertight: {:?}", stl_loaded.edge_stats());
            let z_lo = stl_loaded.bbox().unwrap().0.z;
            assert!(z_lo.abs() < 1e-3, "STL roundtrip part {i} lost bed contact: z_min={z_lo}");
        }
    }

    if let Some(p) = sample("Goku+bust.3mf") {
        let m = load_colored_parts(&p).unwrap();
        let res = split_by_color(&m, &ColorSplitParams::default()).unwrap();
        assert!(!res.parts.is_empty() && res.parts.iter().all(|p| !p.part.mesh.t.is_empty()), "Goku+bust.3mf");
        assert_single_color_roundtrip(&dir, "Goku+bust.3mf.out.3mf", &res);
    }
}

fn circle_cut(center: Vec3, r: f32) -> ContourCut {
    let points: Vec<Vec3> = (0..12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            center + Vec3::new(r * a.cos(), r * a.sin(), 0.0)
        })
        .collect();
    ContourCut {
        spec: CutSpec {
            id: 0,
            label: "Contour".into(),
            origin: center,
            normal: Vec3::Z,
            radius_mm: Some(r),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![Vec3::Z; points.len()],
        points,
    }
}

#[test]
fn e2e_r4_closed_contour_stroke_and_multi_ex() {
    let part = |m: Mesh| [PartMesh { name: "p".into(), mesh: m }];

    let cube = part(boxm(Vec3::ZERO, Vec3::splat(40.0)));
    let out = split_multi_ex(&cube, &[MultiCutItem::Contour(circle_cut(Vec3::new(20.0, 20.0, 40.0), 10.0))], false, BUILD).unwrap();
    assert_eq!(out.parts.len(), 2, "{:?}", out.warnings);
    assert!(out.all_watertight && out.parts.iter().all(|p| p.part.mesh.is_watertight()));
    let rep = &out.reports[0];
    assert!(!rep.joints.is_empty(), "{rep:?}");
    assert!(rep.volume_error_pct <= 0.5, "{}", rep.volume_error_pct);
    assert!(rep.cap_gap_mm < 1e-3, "{}", rep.cap_gap_mm);

    let plate = part(boxm(Vec3::ZERO, Vec3::new(40.0, 40.0, 2.0)));
    let out = split_multi_ex(&plate, &[MultiCutItem::Contour(circle_cut(Vec3::new(20.0, 20.0, 2.0), 10.0))], false, BUILD).unwrap();
    assert_eq!(out.parts.len(), 2, "{:?}", out.warnings);
    assert!(out.all_watertight);
    assert!(out.reports[0].joints.is_empty());
    assert!(!out.warnings.is_empty() || !out.reports[0].warnings.is_empty());
}

#[test]
fn e2e_r3_preview_decimate_color_sync() {
    const N: u32 = 80;
    let mut v = Vec::new();
    for y in 0..=N {
        for x in 0..=N {
            v.push(Vec3::new(x as f32, y as f32, ((x * y) % 7) as f32 * 0.1));
        }
    }
    let mut t = Vec::new();
    for y in 0..N {
        for x in 0..N {
            let a = y * (N + 1) + x;
            t.push([a, a + 1, a + N + 2]);
            t.push([a, a + N + 2, a + N + 1]);
        }
    }
    let mesh = Mesh { v, t };
    assert!(mesh.t.len() > 10_000);
    let colors: Vec<u16> = (0..mesh.t.len()).map(|i| (i % 5) as u16 + 1).collect();
    let (out, out_colors) = mesh.decimate_for_preview_colored(&colors, 2_000);
    assert!(!out.t.is_empty() && out.t.len() < mesh.t.len());
    assert_eq!(out_colors.len(), out.t.len());
    assert!(out_colors.iter().all(|c| (1..=5).contains(c)));
}

#[test]
fn probe_r2_goku_release_latency_comb_all_parts_and_manual_plate() {
    if let Some(p) = sample("Goku+bust.3mf") {
        let parts = load_parts(&p).unwrap();
        let t0 = std::time::Instant::now();
        let cuts = suggest_cuts(&parts);
        let suggest_s = t0.elapsed().as_secs_f64();

        let neck = cuts
            .iter()
            .find(|c| c.label.contains("Neck") || c.label.contains("Cổ"))
            .unwrap_or_else(|| panic!("no neck detected in {cuts:?}"));
        assert!(
            (85.0..=88.0).contains(&neck.origin.z),
            "expected Goku neck z in 85..=88 mm, got {}",
            neck.origin.z
        );

        let main = parts.iter().max_by_key(|p| p.mesh.t.len()).unwrap();
        let t1 = std::time::Instant::now();
        let r = split(&main.mesh, &SplitParams { mode: SplitMode::Auto, ..Default::default() }).unwrap();
        let split_s = t1.elapsed().as_secs_f64();
        eprintln!(
            "Goku+bust.3mf ({} tris): suggest_cuts={:.3}s, split(Auto)={:.3}s, neck_z={:.2}mm, split_z={:.2}mm",
            main.mesh.t.len(),
            suggest_s,
            split_s,
            neck.origin.z,
            r.report.plane_origin.z
        );
        assert!(r.report.watertight_a && r.report.watertight_b && !r.report.joints.is_empty());
        assert!((85.0..=88.0).contains(&r.report.plane_origin.z), "{:?}", r.report.plane_origin);
        let limit = if cfg!(debug_assertions) { 10.0 } else { 2.0 };
        assert!(suggest_s < limit, "suggest_cuts took {suggest_s:.3}s (>= {limit}s)");
        assert!(split_s < limit, "split(Auto) took {split_s:.3}s (>= {limit}s)");
    }

    if let Some(p) = sample("Comb_Gia_Han.3mf") {
        let parts = load_parts(&p).unwrap();
        assert_eq!(parts.len(), 4, "expected 4 parts in Comb_Gia_Han.3mf");
        for (i, part) in parts.iter().enumerate() {
            let r = split(&part.mesh, &SplitParams { mode: SplitMode::Auto, ..Default::default() })
                .unwrap_or_else(|e| panic!("Comb part {i} ({}) failed Auto split: {e}", part.name));
            assert!(
                !r.part_a.t.is_empty() && !r.part_b.t.is_empty(),
                "Comb part {i} produced empty half"
            );
            assert!(
                r.part_a.is_watertight() && r.part_b.is_watertight(),
                "Comb part {i} non-watertight: A={:?} B={:?}",
                r.part_a.edge_stats(),
                r.part_b.edge_stats()
            );
            assert!(
                r.report.plane_normal.z.abs() < 0.5,
                "Comb part {i} cut along Z axis: {:?}",
                r.report.plane_normal
            );
        }
    }

    // Thin 3 mm plate: ManualPlane must still return Err (no regression).
    let plate = boxm(Vec3::ZERO, Vec3::new(100.0, 60.0, 3.0));
    for n in [Vec3::X, Vec3::Y, Vec3::Z] {
        let manual = SplitParams {
            mode: SplitMode::ManualPlane { origin: Vec3::new(50.0, 30.0, 1.5), normal: n },
            ..Default::default()
        };
        let err = split(&plate, &manual).unwrap_err();
        assert!(err.contains("No room"), "expected No room error for {n:?}, got: {err}");
    }
}

/// Helper: subdivided box where every face is a `div x div` grid, painted by `color(face, i, j)`.
fn gridded_box_colors(size: Vec3, div: usize, color: impl Fn(usize, usize, usize) -> u16) -> LoadedModelColors {
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::new(0., 0., size.z), Vec3::X * (size.x / div as f32), Vec3::Y * (size.y / div as f32)),
        (Vec3::ZERO, Vec3::Y * (size.y / div as f32), Vec3::X * (size.x / div as f32)),
        (Vec3::new(size.x, 0., 0.), Vec3::Y * (size.y / div as f32), Vec3::Z * (size.z / div as f32)),
        (Vec3::ZERO, Vec3::Z * (size.z / div as f32), Vec3::Y * (size.y / div as f32)),
        (Vec3::new(0., size.y, 0.), Vec3::Z * (size.z / div as f32), Vec3::X * (size.x / div as f32)),
        (Vec3::ZERO, Vec3::X * (size.x / div as f32), Vec3::Z * (size.z / div as f32)),
    ];
    let mut v = Vec::new();
    let mut map: HashMap<[i32; 3], u32> = HashMap::new();
    let mut vid = |p: Vec3, v: &mut Vec<Vec3>| -> u32 {
        let k = [(p.x * 100.0).round() as i32, (p.y * 100.0).round() as i32, (p.z * 100.0).round() as i32];
        *map.entry(k).or_insert_with(|| {
            v.push(p);
            v.len() as u32 - 1
        })
    };
    let (mut t, mut tc) = (Vec::new(), Vec::new());
    for (f, (o, a, b)) in faces.iter().enumerate() {
        for i in 0..div {
            for j in 0..div {
                let p = |di: usize, dj: usize| *o + *a * (i + di) as f32 + *b * (j + dj) as f32;
                let ids = [vid(p(0, 0), &mut v), vid(p(1, 0), &mut v), vid(p(1, 1), &mut v), vid(p(0, 1), &mut v)];
                t.push([ids[0], ids[1], ids[2]]);
                t.push([ids[0], ids[2], ids[3]]);
                let c = color(f, i, j);
                tc.extend([c, c]);
            }
        }
    }
    let mut mesh = Mesh { v, t };
    if mesh.volume_mm3() < 0.0 {
        mesh.t.iter_mut().for_each(|x| x.swap(1, 2));
    }
    let palette = (1..=8u16)
        .map(|id| ColorPaletteItem { id, hex: format!("#{:02X}66{:02X}", id * 28, 250 - id * 24), label: format!("Color {id}") })
        .collect();
    LoadedModelColors {
        palette,
        parts: vec![ColoredPart {
            part: PartMesh { name: "gridded".into(), mesh },
            default_color_id: 1,
            tri_colors: tc,
        }],
    }
}

#[test]
fn probe_r3_decode_paint_color_and_edge_cases() {
    // Tricky, malformed, extended, and subdivided paint_color strings.
    assert_eq!(decode_paint_color_slot("", 5), 5);
    assert_eq!(decode_paint_color_slot("   ", 5), 5);
    assert_eq!(decode_paint_color_slot("Z", 5), 5);
    assert_eq!(decode_paint_color_slot("0", 5), 5);
    assert_eq!(decode_paint_color_slot("4", 9), 1);
    assert_eq!(decode_paint_color_slot("8", 9), 2);
    assert_eq!(decode_paint_color_slot("C", 9), 3);
    assert_eq!(decode_paint_color_slot("0C", 9), 3);
    assert_eq!(decode_paint_color_slot("1C", 9), 4);
    assert_eq!(decode_paint_color_slot("2C", 9), 5);
    assert_eq!(decode_paint_color_slot("3C", 9), 6);
    assert_eq!(decode_paint_color_slot("3F48C", 9), 11);
    assert_eq!(decode_paint_color_slot("4883", 9), 2);
    // Truncated subdivision trees must never panic and fall back cleanly.
    for s in ["1", "2", "3", "F", "3F", "0000", "FFFFFFFFFFFFFFFFFFFF", "3F48C", "0G"] {
        let _ = decode_paint_color_slot(s, 1);
    }

    // 1. Multi-body .3mf (2 separate objects with different colors).
    let dir = TempDir::new("multibody_color");
    let mb_path = dir.join("two_bodies.3mf");
    let b1 = boxm(Vec3::ZERO, Vec3::splat(25.0));
    let b2 = boxm(Vec3::new(35.0, 0.0, 0.0), Vec3::new(60.0, 25.0, 25.0));
    write_3mf_colored(&mb_path, &[("BodyA", &b1, 1, "#FF0000"), ("BodyB", &b2, 2, "#0000FF")]).unwrap();
    let mb_loaded = load_colored_parts(&mb_path).unwrap();
    let mb_res = split_by_color(&mb_loaded, &ColorSplitParams::default()).unwrap();
    assert_eq!(mb_res.color_count, 2);
    assert_eq!(mb_res.parts.len(), 2);
    assert!(mb_res.all_watertight);

    // 2. Concave L-shaped painted patch on a 40x40x30 box (8x8 grid on top face -> 5 mm cells).
    let l_model = gridded_box_colors(Vec3::new(40.0, 40.0, 30.0), 8, |f, i, j| {
        if f == 0 && ((i == 2 && (2..=5).contains(&j)) || ((2..=5).contains(&i) && j == 2)) {
            2
        } else {
            1
        }
    });
    let l_res = split_by_color(&l_model, &ColorSplitParams::default()).unwrap();
    assert_eq!(l_res.color_count, 2, "{:?}", l_res.warnings);
    assert_eq!(l_res.parts.len(), 2, "{:?}", l_res.warnings);
    assert!(l_res.all_watertight, "L-shaped patch must stay watertight: {:?}", l_res.warnings);

    // 3. Open / non-watertight input mesh with a painted patch (must not panic).
    let mut open_model = gridded_box_colors(Vec3::new(40.0, 40.0, 30.0), 6, |f, i, j| {
        if f == 0 && (2..=4).contains(&i) && (2..=4).contains(&j) {
            2
        } else {
            1
        }
    });
    // Drop the bottom-face triangles (first 72 tris are face 0, next 72 are face 1 bottom).
    open_model.parts[0].part.mesh.t.drain(72..144);
    open_model.parts[0].tri_colors.drain(72..144);
    assert!(!open_model.parts[0].part.mesh.is_watertight());
    let open_res = split_by_color(&open_model, &ColorSplitParams::default());
    assert!(open_res.is_ok(), "open mesh should not fail/panic: {open_res:?}");
    let open_res = open_res.unwrap();
    assert!(!open_res.all_watertight);

    // 4. Single-object mesh with 2 disconnected shells of different colors.
    let s1 = boxm(Vec3::ZERO, Vec3::splat(25.0));
    let s2 = boxm(Vec3::new(35.0, 0.0, 0.0), Vec3::new(60.0, 25.0, 25.0));
    let mut combined = s1.clone();
    let off = combined.v.len() as u32;
    combined.v.extend(&s2.v);
    combined.t.extend(s2.t.iter().map(|t| t.map(|i| i + off)));
    let mut tc = vec![1u16; s1.t.len()];
    tc.extend(vec![2u16; s2.t.len()]);
    let two_shells_one_obj = LoadedModelColors {
        palette: vec![
            ColorPaletteItem { id: 1, hex: "#FF0000".into(), label: "Red".into() },
            ColorPaletteItem { id: 2, hex: "#0000FF".into(), label: "Blue".into() },
        ],
        parts: vec![ColoredPart {
            part: PartMesh { name: "two_shells".into(), mesh: combined },
            default_color_id: 1,
            tri_colors: tc,
        }],
    };
    let ts_res = split_by_color(&two_shells_one_obj, &ColorSplitParams::default()).unwrap();
    assert_eq!(ts_res.color_count, 2, "2 disconnected shells in 1 object must split into 2 colors: {:?}", ts_res.warnings);
    assert_eq!(ts_res.parts.len(), 2, "{:?}", ts_res.warnings);
    assert!(ts_res.all_watertight);
}

#[test]
fn probe_r4_contour_cut_concave_tilted_and_self_crossing() {
    let cube = boxm(Vec3::ZERO, Vec3::splat(40.0));

    // 1. Concave L-shaped contour on top face (Z = 40, normal +Z).
    let l_pts = vec![
        Vec3::new(8.0, 8.0, 40.0),
        Vec3::new(32.0, 8.0, 40.0),
        Vec3::new(32.0, 16.0, 40.0),
        Vec3::new(16.0, 16.0, 40.0),
        Vec3::new(16.0, 32.0, 40.0),
        Vec3::new(8.0, 32.0, 40.0),
    ];
    let l_cut = ContourCut {
        spec: CutSpec {
            id: 0,
            label: "L-contour".into(),
            origin: Vec3::new(18.0, 18.0, 40.0),
            normal: Vec3::Z,
            radius_mm: Some(20.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![Vec3::Z; l_pts.len()],
        points: l_pts,
    };
    let l_res = split_contour_cut(&cube, &l_cut).unwrap();
    assert!(l_res.report.watertight_a && l_res.report.watertight_b, "L-contour not watertight: {:?}", l_res.report);
    assert!(l_res.report.volume_error_pct <= 0.5, "{}", l_res.report.volume_error_pct);

    // 2. Concave 5-point star contour on top face (centroid at 20,20,40; inner/outer radii 6 and 14).
    let star_pts: Vec<Vec3> = (0..10)
        .map(|i| {
            let a = i as f32 / 10.0 * std::f32::consts::TAU;
            let r = if i % 2 == 0 { 14.0 } else { 6.0 };
            Vec3::new(20.0 + r * a.cos(), 20.0 + r * a.sin(), 40.0)
        })
        .collect();
    let star_cut = ContourCut {
        spec: CutSpec {
            id: 1,
            label: "Star".into(),
            origin: Vec3::new(20.0, 20.0, 40.0),
            normal: Vec3::Z,
            radius_mm: Some(15.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![Vec3::Z; star_pts.len()],
        points: star_pts,
    };
    let star_res = split_contour_cut(&cube, &star_cut).unwrap();
    assert!(star_res.report.watertight_a && star_res.report.watertight_b, "Star contour not watertight: {:?}", star_res.report);

    // 3. Side-face contour (normal +X on x = 40 face).
    let side_n = Vec3::X;
    let side_c = Vec3::new(40.0, 20.0, 20.0);
    let side_pts: Vec<Vec3> = (0..12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            side_c + Vec3::new(0.0, 10.0 * a.cos(), 10.0 * a.sin())
        })
        .collect();
    let side_cut = ContourCut {
        spec: CutSpec {
            id: 2,
            label: "SideX".into(),
            origin: side_c,
            normal: side_n,
            radius_mm: Some(12.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![side_n; side_pts.len()],
        points: side_pts,
    };
    let side_res = split_contour_cut(&cube, &side_cut).unwrap();
    assert!(side_res.report.watertight_a && side_res.report.watertight_b, "Side +X contour: {:?}", side_res.report);
    assert!(!side_res.report.joints.is_empty());

    // 4. Tilted-face contour on a 45° beveled prism (normal (1, 0, 1).normalize()).
    // Build a 40x40x40 box rotated 45 deg around Y so one flat face has exact normal (1,0,1).normalize().
    let rot = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
    let rot_cube = Mesh {
        v: cube.v.iter().map(|&p| rot * (p - Vec3::splat(20.0)) + Vec3::splat(30.0)).collect(),
        t: cube.t.clone(),
    };
    let diag_n = Vec3::new(1.0, 0.0, 1.0).normalize();
    let diag_c = rot * Vec3::new(0.0, 0.0, 20.0) + Vec3::splat(30.0);
    let diag_u = rot * Vec3::X;
    let diag_w = rot * Vec3::Y;
    let diag_pts: Vec<Vec3> = (0..12)
        .map(|i| {
            let a = i as f32 / 12.0 * std::f32::consts::TAU;
            diag_c + diag_u * (10.0 * a.cos()) + diag_w * (10.0 * a.sin())
        })
        .collect();
    let diag_cut = ContourCut {
        spec: CutSpec {
            id: 3,
            label: "Tilted45".into(),
            origin: diag_c,
            normal: diag_n,
            radius_mm: Some(12.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![diag_n; diag_pts.len()],
        points: diag_pts,
    };
    let diag_res = split_contour_cut(&rot_cube, &diag_cut).unwrap();
    assert!(diag_res.report.watertight_a && diag_res.report.watertight_b, "Tilted 45° contour: {:?}", diag_res.report);
    assert!(!diag_res.report.joints.is_empty());

    // 5. Noisy jittered stroke with duplicate & NaN points must sanitize cleanly or return Err, never panic.
    let mut noisy_pts: Vec<Vec3> = (0..24)
        .map(|i| {
            let a = i as f32 / 24.0 * std::f32::consts::TAU;
            let r = 10.0 + if i % 2 == 0 { 0.8 } else { -0.8 };
            Vec3::new(20.0 + r * a.cos(), 20.0 + r * a.sin(), 40.0)
        })
        .collect();
    noisy_pts.insert(4, noisy_pts[3]);
    noisy_pts.insert(10, Vec3::new(f32::NAN, 20.0, 40.0));
    let noisy_cut = ContourCut {
        spec: CutSpec {
            id: 5,
            label: "Noisy".into(),
            origin: Vec3::new(20.0, 20.0, 40.0),
            normal: Vec3::Z,
            radius_mm: Some(12.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![Vec3::Z; noisy_pts.len()],
        points: noisy_pts,
    };
    match split_contour_cut(&cube, &noisy_cut) {
        Ok(res) => assert!(res.report.watertight_a && res.report.watertight_b, "Noisy Ok must be watertight: {:?}", res.report),
        Err(e) => assert!(!e.is_empty()),
    }

    // 6. Self-crossing bowtie & asymmetric bowtie: must either produce watertight parts or descriptive Err, never panic!
    let bowtie_pts = vec![
        Vec3::new(10.0, 10.0, 40.0),
        Vec3::new(30.0, 10.0, 40.0),
        Vec3::new(10.0, 30.0, 40.0),
        Vec3::new(30.0, 30.0, 40.0),
    ];
    let bowtie_cut = ContourCut {
        spec: CutSpec {
            id: 4,
            label: "Bowtie".into(),
            origin: Vec3::new(20.0, 20.0, 40.0),
            normal: Vec3::Z,
            radius_mm: Some(15.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![Vec3::Z; bowtie_pts.len()],
        points: bowtie_pts,
    };
    match split_contour_cut(&cube, &bowtie_cut) {
        Ok(res) => assert!(res.report.watertight_a && res.report.watertight_b, "Bowtie Ok must be watertight: {:?}", res.report),
        Err(e) => assert!(!e.is_empty()),
    }

    let asym_bowtie = vec![
        Vec3::new(8.0, 8.0, 40.0),
        Vec3::new(32.0, 8.0, 40.0),
        Vec3::new(16.0, 28.0, 40.0),
        Vec3::new(24.0, 28.0, 40.0),
    ];
    let asym_cut = ContourCut {
        spec: bowtie_cut.spec.clone(),
        normals: vec![Vec3::Z; asym_bowtie.len()],
        points: asym_bowtie,
    };
    match split_contour_cut(&cube, &asym_cut) {
        Ok(res) => assert!(res.report.watertight_a && res.report.watertight_b, "Asym bowtie Ok must be watertight: {:?}", res.report),
        Err(e) => assert!(!e.is_empty()),
    }
}

#[test]
fn goku_chest_contour_watertight() {
    let Some(p) = sample("Goku+bust.3mf") else { return };
    let parts = load_parts(&p).unwrap();
    let vs = || parts.iter().flat_map(|p| p.mesh.v.iter().copied());
    let cx = vs().map(|v| v.x).sum::<f32>() / vs().count() as f32;
    let chest_y = vs().filter(|v| (v.x - cx).abs() < 12.0 && (v.z - 65.0).abs() < 3.0).map(|v| v.y).fold(f32::MAX, f32::min);
    assert!(chest_y.is_finite() && chest_y < f32::MAX, "no chest surface near z=65");
    let (c, r) = (Vec3::new(cx, chest_y, 65.0), 12.0);
    let points: Vec<Vec3> = (0..16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::TAU;
            let pt = c + Vec3::new(r * a.cos(), 0.0, r * a.sin());
            vs().filter(|v| v.y < chest_y + 15.0)
                .min_by(|a, b| {
                    let d = |v: &Vec3| (v.x - pt.x).powi(2) + (v.z - pt.z).powi(2);
                    d(a).total_cmp(&d(b))
                })
                .unwrap_or(pt)
        })
        .collect();
    let cut = ContourCut {
        spec: CutSpec {
            id: 0,
            label: "Chest".into(),
            origin: c,
            normal: -Vec3::Y,
            radius_mm: Some(r),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        normals: vec![-Vec3::Y; points.len()],
        points,
    };
    let out = split_multi_ex(&parts, &[MultiCutItem::Contour(cut)], false, BUILD).unwrap();
    assert!(out.all_watertight && out.parts.iter().all(|p| p.part.mesh.is_watertight()), "{:?}", out.warnings);
    assert!(!out.reports[0].joints.is_empty(), "{:?}", out.reports[0]);
}

#[test]
fn probe_r4_limb_ring_contour_cut_routes_to_plane() {
    // Closed ring stroke around a cylinder waist: surface normals are radial (|n·Z| = 0), yet it must still cut.
    const N: u32 = 48;
    let mut v: Vec<Vec3> = (0..2 * N)
        .map(|k| {
            let a = (k % N) as f32 / N as f32 * std::f32::consts::TAU;
            Vec3::new(15.0 * a.cos(), 15.0 * a.sin(), if k < N { 0.0 } else { 60.0 })
        })
        .collect();
    v.extend([Vec3::ZERO, Vec3::new(0.0, 0.0, 60.0)]);
    let (cb, ct) = (2 * N, 2 * N + 1);
    let mut t = Vec::new();
    for i in 0..N {
        let j = (i + 1) % N;
        t.extend([[i, j, N + j], [i, N + j, N + i], [cb, j, i], [ct, N + i, N + j]]);
    }
    let cyl = Mesh { v, t };

    let angles: Vec<f32> = (0..16).map(|i| i as f32 / 16.0 * std::f32::consts::TAU).collect();
    let ring_cut = ContourCut {
        spec: CutSpec {
            id: 0,
            label: "Ring".into(),
            origin: Vec3::new(0.0, 0.0, 30.0),
            normal: Vec3::Z,
            radius_mm: Some(18.0),
            joint: JointKind::TaperedPeg,
            radial_clear: 0.2,
            axial_clear: 0.2,
            chamfer: 0.5,
            min_wall: 1.2,
        },
        points: angles.iter().map(|a| Vec3::new(15.0 * a.cos(), 15.0 * a.sin(), 30.0)).collect(),
        normals: angles.iter().map(|a| Vec3::new(a.cos(), a.sin(), 0.0)).collect(),
    };

    let res = split_multi_ex(&[PartMesh { name: "cyl".into(), mesh: cyl }], &[MultiCutItem::Contour(ring_cut)], false, [260.0, 260.0, 255.0]).unwrap();
    assert_eq!(res.parts.len(), 2, "{:?}", res.warnings);
    assert!(res.all_watertight);
    assert!(!res.reports[0].joints.is_empty(), "{:?}", res.reports[0]);
}

fn shell_count(m: &Mesh) -> usize {
    let mut up: Vec<usize> = (0..m.v.len()).collect();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for t in &m.t {
        for k in 1..3 {
            let (x, y) = (root(&mut up, t[0] as usize), root(&mut up, t[k] as usize));
            up[x] = y;
        }
    }
    m.t.iter().map(|t| root(&mut up, t[0] as usize)).collect::<std::collections::HashSet<_>>().len()
}

#[test]
fn goku_head_has_no_floating_collar_islands() {
    let Some(p) = sample("Goku+bust.3mf") else { return };
    let parts = load_parts(&p).unwrap();
    let items: Vec<MultiCutItem> = suggest_cuts(&parts).into_iter().map(|c| MultiCutItem::Plane { spec: c, allow_unjointed: false }).collect();
    let multi = split_multi_ex(&parts, &items, false, BUILD).unwrap();
    assert_eq!(multi.parts.len(), 3);
    assert!(multi.all_watertight && multi.parts.iter().all(|p| p.part.mesh.is_watertight()), "{:?}", multi.warnings);
    let head = multi.parts.iter().max_by(|a, b| a.part.mesh.bbox().unwrap().0.z.total_cmp(&b.part.mesh.bbox().unwrap().0.z)).unwrap();
    assert_eq!(shell_count(&head.part.mesh), 1, "Head must be one connected component: {}", head.part.name);
    assert!(multi.reports.iter().all(|r| r.joints.len() == 1), "{:?}", multi.reports.iter().map(|r| r.joints.iter().map(|j| (j.center_3d, j.radius_mm)).collect::<Vec<_>>()).collect::<Vec<_>>());
}
