//! Indexed triangle mesh: load (3MF/STL/OBJ), weld, topology checks, write (3MF/STL).

use glam::Vec3;
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub const DEFAULT_WELD_TOL_MM: f32 = 5e-4;

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub v: Vec<Vec3>,
    pub t: Vec<[u32; 3]>,
}

#[derive(Clone, Debug)]
pub struct PartMesh {
    pub name: String,
    pub mesh: Mesh,
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "part".into())
}

impl Mesh {
    /// Load any supported file as one merged mesh.
    pub fn load(path: &Path) -> Result<Mesh, String> {
        let mut out = Mesh::default();
        for p in load_parts(path)? {
            let off = out.v.len() as u32;
            out.v.extend(p.mesh.v);
            out.t.extend(p.mesh.t.iter().map(|t| t.map(|i| i + off)));
        }
        Ok(out)
    }

    /// Merge vertices closer than ~`tol_mm` (same grid cell) and drop degenerate triangles.
    /// shortcut: exact-cell match only, so points straddling a cell border stay split; upgrade to 27-cell lookup if needed.
    pub fn weld(&mut self, tol_mm: f32) {
        let mut cells: HashMap<(i64, i64, i64), u32> = HashMap::with_capacity(self.v.len());
        let mut nv: Vec<Vec3> = Vec::new();
        let remap: Vec<u32> = self
            .v
            .iter()
            .map(|p| {
                let k = (
                    (p.x / tol_mm).round() as i64,
                    (p.y / tol_mm).round() as i64,
                    (p.z / tol_mm).round() as i64,
                );
                *cells.entry(k).or_insert_with(|| {
                    nv.push(*p);
                    (nv.len() - 1) as u32
                })
            })
            .collect();
        self.v = nv;
        self.t = self
            .t
            .iter()
            .map(|t| t.map(|i| remap[i as usize]))
            .filter(|&[a, b, c]| a != b && b != c && a != c)
            .collect();
    }

    /// `(boundary_edges, non_manifold_edges)`. A watertight edge has one `(u,v)` and one `(v,u)`.
    pub fn edge_stats(&self) -> (usize, usize) {
        let mut m: HashMap<(u32, u32), [u32; 2]> = HashMap::with_capacity(self.t.len() * 3 / 2);
        for t in &self.t {
            for k in 0..3 {
                let (u, v) = (t[k], t[(k + 1) % 3]);
                let (key, dir) = if u < v { ((u, v), 0) } else { ((v, u), 1) };
                m.entry(key).or_default()[dir] += 1;
            }
        }
        m.values().fold((0, 0), |(b, n), &[f, r]| match (f, r) {
            (1, 1) => (b, n),
            (1, 0) | (0, 1) => (b + 1, n),
            _ => (b, n + 1),
        })
    }

    pub fn is_watertight(&self) -> bool {
        !self.t.is_empty() && self.edge_stats() == (0, 0)
    }

    pub fn volume_mm3(&self) -> f64 {
        let Some(&o) = self.v.first() else { return 0.0 };
        let p = |i: u32| (self.v[i as usize] - o).as_dvec3();
        self.t
            .iter()
            .map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2]))))
            .sum::<f64>()
            / 6.0
    }

    pub fn bbox(&self) -> Option<(Vec3, Vec3)> {
        let first = *self.v.first()?;
        Some(self.v.iter().fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p))))
    }

    /// Vertex-clustering decimation to a connected low-poly shell of roughly `max_tris` triangles:
    /// vertices snap to a cubic grid, cluster positions are averaged, collapsed/duplicate triangles dropped.
    pub fn decimate_for_preview(&self, max_tris: usize) -> Mesh {
        if max_tris == 0 {
            return Mesh::default();
        }
        let Some((lo, hi)) = self.bbox().filter(|_| self.t.len() > max_tris) else {
            return self.clone();
        };
        let n = (max_tris as f32 / 2.0).sqrt().clamp(24.0, 96.0);
        let cell = ((hi - lo).max_element() / n).max(f32::EPSILON);
        let mut ids: HashMap<[i32; 3], u32> = HashMap::new();
        let mut acc: Vec<(Vec3, u32)> = Vec::new();
        let vmap: Vec<u32> = self
            .v
            .iter()
            .map(|&p| {
                let c = ((p - lo) / cell).floor();
                let id = *ids.entry([c.x as i32, c.y as i32, c.z as i32]).or_insert_with(|| {
                    acc.push((Vec3::ZERO, 0));
                    (acc.len() - 1) as u32
                });
                let a = &mut acc[id as usize];
                a.0 += p;
                a.1 += 1;
                id
            })
            .collect();
        let mut seen = std::collections::HashSet::new();
        let t = self
            .t
            .iter()
            .map(|t| t.map(|i| vmap[i as usize]))
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .filter(|t| {
                let mut k = *t;
                k.sort_unstable();
                seen.insert(k)
            })
            .collect();
        Mesh { v: acc.into_iter().map(|(s, c)| s / c as f32).collect(), t }
    }
}

/// Load a `.3mf`, `.stl` or `.obj` as named parts.
pub fn load_parts(path: &Path) -> Result<Vec<PartMesh>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "3mf" => Ok(crate::analyzer::read_3mf_meshes(path)?
            .into_iter()
            .map(|b| PartMesh {
                // analyzer returns the raw (still XML-escaped) attribute
                name: quick_xml::escape::unescape(&b.name).map(|s| s.into_owned()).unwrap_or(b.name),
                mesh: Mesh {
                    v: b.vertices.into_iter().map(Vec3::from).collect(),
                    t: b.triangles,
                },
            })
            .collect()),
        "stl" => {
            let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut mesh = parse_stl(&bytes)?;
            mesh.weld(DEFAULT_WELD_TOL_MM);
            Ok(vec![PartMesh { name: file_stem(path), mesh }])
        }
        "obj" => {
            let (models, _) = tobj::load_obj(
                path,
                &tobj::LoadOptions { triangulate: true, single_index: true, ..Default::default() },
            )
            .map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(models
                .into_iter()
                .map(|m| PartMesh {
                    name: m.name,
                    mesh: Mesh {
                        v: m.mesh.positions.as_chunks::<3>().0.iter().map(|c| Vec3::new(c[0], c[1], c[2])).collect(),
                        t: m.mesh.indices.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]).collect(),
                    },
                })
                .collect())
        }
        _ => Err(format!("Unsupported mesh format: {}", path.display())),
    }
}

fn parse_stl(b: &[u8]) -> Result<Mesh, String> {
    let count = if b.len() >= 84 { u32::from_le_bytes([b[80], b[81], b[82], b[83]]) as usize } else { 0 };
    let bin_len = 84 + count * 50;
    let is_binary = b.len() == bin_len || (b.len() > bin_len && !b.starts_with(b"solid"));
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    if is_binary {
        let f = |o: usize| f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        for i in 0..count {
            let base = 84 + i * 50 + 12;
            let p = |k: usize| Vec3::new(f(base + k * 12), f(base + k * 12 + 4), f(base + k * 12 + 8));
            tris.push([p(0), p(1), p(2)]);
        }
    } else {
        let text = std::str::from_utf8(b).map_err(|_| "STL is neither valid binary nor ASCII".to_string())?;
        let mut pts: Vec<Vec3> = Vec::new();
        let mut it = text.split_whitespace();
        while let Some(tok) = it.next() {
            if tok == "vertex" {
                let mut n = || it.next().and_then(|s| s.parse::<f32>().ok());
                match (n(), n(), n()) {
                    (Some(x), Some(y), Some(z)) => pts.push(Vec3::new(x, y, z)),
                    _ => return Err("Malformed ASCII STL vertex".into()),
                }
            }
        }
        if pts.is_empty() || !pts.len().is_multiple_of(3) {
            return Err("Malformed ASCII STL: vertex count is not a multiple of 3".into());
        }
        tris.extend(pts.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2]]));
    }
    let mut mesh = Mesh::default();
    for [a, b, c] in tris {
        if (b - a).cross(c - a).length_squared() == 0.0 || !(a + b + c).is_finite() {
            continue;
        }
        let i = mesh.v.len() as u32;
        mesh.v.extend([a, b, c]);
        mesh.t.push([i, i + 1, i + 2]);
    }
    Ok(mesh)
}

pub fn write_stl_binary(path: &Path, mesh: &Mesh) -> Result<(), String> {
    let mut out = vec![0u8; 80];
    out.extend((mesh.t.len() as u32).to_le_bytes());
    for t in &mesh.t {
        let [a, b, c] = t.map(|i| mesh.v[i as usize]);
        let n = (b - a).cross(c - a).normalize_or_zero();
        for p in [n, a, b, c] {
            for x in p.to_array() {
                out.extend(x.to_le_bytes());
            }
        }
        out.extend([0u8; 2]);
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/// Write a standard 3MF (millimeter) with one object per part.
pub fn write_3mf(path: &Path, parts: &[(&str, &Mesh)]) -> Result<(), String> {
    let mut objects = String::new();
    let mut build = String::new();
    let mut cfg = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n");
    for (i, (name, m)) in parts.iter().enumerate() {
        let id = i + 1;
        let n = xml_esc(name);
        objects.push_str(&format!("<object id=\"{id}\" name=\"{n}\" type=\"model\"><mesh><vertices>"));
        for p in &m.v {
            objects.push_str(&format!("<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", p.x, p.y, p.z));
        }
        objects.push_str("</vertices><triangles>");
        for t in &m.t {
            objects.push_str(&format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]));
        }
        objects.push_str("</triangles></mesh></object>");
        build.push_str(&format!("<item objectid=\"{id}\"/>"));
        cfg.push_str(&format!("<object id=\"{id}\"><metadata key=\"name\" value=\"{n}\"/></object>\n"));
    }
    cfg.push_str("</config>\n");
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources>{objects}</resources><build>{build}</build></model>"
    );
    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/><Default Extension=\"config\" ContentType=\"text/xml\"/></Types>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>";

    let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = std::fs::File::create(path).map_err(|e| err(&e))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in [
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", rels),
        ("3D/3dmodel.model", model.as_str()),
        ("Metadata/model_settings.config", cfg.as_str()),
    ] {
        zip.start_file(name, opts).map_err(|e| err(&e))?;
        zip.write_all(body.as_bytes()).map_err(|e| err(&e))?;
    }
    zip.finish().map_err(|e| err(&e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 mm cube, outward CCW, 8 shared vertices.
    fn cube() -> Mesh {
        let v = [
            (0., 0., 0.), (10., 0., 0.), (10., 10., 0.), (0., 10., 0.),
            (0., 0., 10.), (10., 0., 10.), (10., 10., 10.), (0., 10., 10.),
        ]
        .map(|(x, y, z)| Vec3::new(x, y, z));
        let t = [
            [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4],
            [3, 7, 6], [3, 6, 2], [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5],
        ];
        Mesh { v: v.to_vec(), t: t.to_vec() }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sparkx_mesh_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    fn check(m: &Mesh) {
        assert!(m.is_watertight());
        assert!((m.volume_mm3() - 1000.0).abs() < 1e-3, "volume {}", m.volume_mm3());
    }

    #[test]
    fn cube_roundtrips_stl_obj_3mf() {
        let c = cube();
        check(&c);

        let p = tmp("c_bin.stl");
        write_stl_binary(&p, &c).unwrap();
        check(&Mesh::load(&p).unwrap());

        let mut ascii = String::from("solid cube\n");
        for t in &c.t {
            ascii.push_str("facet normal 0 0 0\nouter loop\n");
            for &i in t {
                let v = c.v[i as usize];
                ascii.push_str(&format!("vertex {} {} {}\n", v.x, v.y, v.z));
            }
            ascii.push_str("endloop\nendfacet\n");
        }
        ascii.push_str("endsolid cube\n");
        let p = tmp("c_ascii.stl");
        std::fs::write(&p, ascii).unwrap();
        check(&Mesh::load(&p).unwrap());

        let mut obj = String::from("o cube\n");
        for v in &c.v {
            obj.push_str(&format!("v {} {} {}\n", v.x, v.y, v.z));
        }
        for t in &c.t {
            obj.push_str(&format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1));
        }
        let p = tmp("c.obj");
        std::fs::write(&p, obj).unwrap();
        check(&Mesh::load(&p).unwrap());

        let p = tmp("c.3mf");
        write_3mf(&p, &[("a&b <one>", &c), ("two", &c)]).unwrap();
        let parts = load_parts(&p).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, "a&b <one>");
        assert_eq!(parts[1].name, "two");
        for part in &parts {
            assert_eq!(part.mesh.t.len(), 12);
            check(&part.mesh);
        }
    }

    #[test]
    fn open_box_is_not_watertight() {
        let mut m = cube();
        m.t.truncate(2); // drop everything but the bottom face
        m.t.remove(0);
        assert!(!m.is_watertight());
        assert!(m.edge_stats().0 > 0);
    }

    #[test]
    fn weld_decimate_bbox() {
        let mut m = Mesh {
            v: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ZERO],
            t: vec![[0, 1, 2], [3, 1, 3]],
        };
        m.weld(DEFAULT_WELD_TOL_MM);
        assert_eq!((m.v.len(), m.t.len()), (3, 1));
        // dense 100x100 grid sheet (20k tris) must shrink yet stay non-degenerate and in range
        let n = 100u32;
        let v = (0..=n * n + 2 * n).map(|i| Vec3::new((i % (n + 1)) as f32, (i / (n + 1)) as f32, 0.0)).collect();
        let t = (0..n * n)
            .flat_map(|k| {
                let a = k / n * (n + 1) + k % n;
                [[a, a + 1, a + n + 1], [a + 1, a + n + 2, a + n + 1]]
            })
            .collect();
        let sheet = Mesh { v, t };
        let d = sheet.decimate_for_preview(2000);
        assert!(!d.t.is_empty() && d.t.len() < sheet.t.len());
        assert!(d.t.iter().all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2] && t.iter().all(|&i| (i as usize) < d.v.len())));
        assert_eq!(cube().decimate_for_preview(100).t.len(), 12); // under budget: untouched
        assert_eq!(cube().bbox(), Some((Vec3::ZERO, Vec3::splat(10.0))));
    }
}
