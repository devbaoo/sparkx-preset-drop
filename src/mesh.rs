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
        self.decimate_kept(max_tris).0
    }

    /// Same as [`Self::decimate_for_preview`], carrying one colour id per source triangle.
    pub fn decimate_for_preview_colored(&self, tri_colors: &[u16], max_tris: usize) -> (Mesh, Vec<u16>) {
        if tri_colors.is_empty() {
            return (self.decimate_for_preview(max_tris), Vec::new());
        }
        let (mesh, kept) = self.decimate_kept(max_tris);
        let colors = kept.into_iter().map(|i| tri_colors.get(i).copied().unwrap_or(0)).collect();
        (mesh, colors)
    }

    /// Taubin (λ|μ) surface smoothing that never touches boundaries, creases, planar patches (cut caps, peg walls)
    /// or bed-contact vertices, and rejects any move that flips or collapses an incident triangle.
    pub fn smooth_surface(&mut self, iterations: usize) {
        let (nv, nt) = (self.v.len(), self.t.len());
        if iterations == 0 || nt == 0 {
            return;
        }
        let tn = |v: &[Vec3], t: &[u32; 3]| (v[t[1] as usize] - v[t[0] as usize]).cross(v[t[2] as usize] - v[t[0] as usize]);
        let fnorm: Vec<Vec3> = self.t.iter().map(|t| tn(&self.v, t).normalize_or_zero()).collect();
        // (min, max, tri << 1 | direction) sorted -> edge groups
        let mut edges: Vec<(u32, u32, u32)> = Vec::with_capacity(nt * 3);
        for (i, t) in self.t.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                edges.push((a.min(b), a.max(b), (i as u32) << 1 | (a > b) as u32));
            }
        }
        edges.sort_unstable();
        let mut pinned = vec![false; nv];
        let mut planar = vec![false; nt];
        let mut tadj = vec![[u32::MAX; 3]; nt];
        let mut uniq: Vec<(u32, u32)> = Vec::with_capacity(edges.len() / 2 + 1);
        let mut s = 0;
        while s < edges.len() {
            let (a, b) = (edges[s].0, edges[s].1);
            let mut e = s;
            while e < edges.len() && edges[e].0 == a && edges[e].1 == b {
                e += 1;
            }
            uniq.push((a, b));
            if e - s == 2 && (edges[s].2 ^ edges[s + 1].2) & 1 == 1 {
                let (t1, t2) = ((edges[s].2 >> 1) as usize, (edges[s + 1].2 >> 1) as usize);
                let d = fnorm[t1].dot(fnorm[t2]);
                for (x, y) in [(t1, t2), (t2, t1)] {
                    let slot = tadj[x].iter_mut().find(|n| **n == u32::MAX).unwrap();
                    *slot = y as u32;
                }
                if d < 0.848 {
                    pinned[a as usize] = true;
                    pinned[b as usize] = true;
                }
            } else {
                pinned[a as usize] = true;
                pinned[b as usize] = true;
            }
            s = e;
        }
        drop(edges);
        // Coplanar components (>= 3 tris, every member within ~2° of the seed normal) are frozen: flat cut caps and
        // thin cap annuli, while 2-tri facets of coarse curved walls stay free.
        let mut seen = vec![false; nt];
        let mut comp: Vec<usize> = Vec::new();
        let mut cands: Vec<(f32, Vec3, f32)> = Vec::new();
        for t0 in 0..nt {
            if seen[t0] || fnorm[t0] == Vec3::ZERO {
                continue;
            }
            let seed_n = fnorm[t0];
            seen[t0] = true;
            comp.clear();
            comp.push(t0);
            let mut head = 0;
            while head < comp.len() {
                let cur = comp[head];
                head += 1;
                for &nb in tadj[cur].iter().filter(|&&n| n != u32::MAX) {
                    let nb = nb as usize;
                    if !seen[nb] && fnorm[cur].dot(fnorm[nb]) > 0.9995 && seed_n.dot(fnorm[nb]) > 0.9992 {
                        seen[nb] = true;
                        comp.push(nb);
                    }
                }
            }
            if comp.len() >= 3 {
                comp.iter().for_each(|&t| planar[t] = true);
                if comp.len() >= 8 {
                    let area: f32 = comp.iter().map(|&t| 0.5 * tn(&self.v, &self.t[t]).length()).sum();
                    if area >= 2.0 {
                        cands.push((area, seed_n, self.v[self.t[t0][0] as usize].dot(seed_n)));
                    }
                }
            }
        }
        // Only the largest distinct cut/bed planes matter; keep the scan below O(nt) regardless of sculpt facets.
        cands.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut planes: Vec<(Vec3, f32)> = Vec::new();
        for (_, n, d) in cands {
            if planes.len() >= 24 {
                break;
            }
            if !planes.iter().any(|&(pn, pd)| pn.dot(n) > 0.9995 && (pd - d).abs() < 1e-3) {
                planes.push((n, d));
            }
        }
        // Tiny (1-2 tri) islands lying exactly on a recorded cut/bed plane are frozen too.
        for t in 0..nt {
            if planar[t] {
                continue;
            }
            if planes.iter().any(|&(pn, pd)| {
                (fnorm[t] == Vec3::ZERO || fnorm[t].dot(pn) > 0.99)
                    && self.t[t].iter().all(|&i| (self.v[i as usize].dot(pn) - pd).abs() < 2e-3)
            }) {
                planar[t] = true;
            }
        }
        for (t, _) in self.t.iter().zip(&planar).filter(|(_, &p)| p) {
            t.iter().for_each(|&i| pinned[i as usize] = true);
        }
        if let Some((lo, _)) = self.bbox() {
            for (i, p) in self.v.iter().enumerate() {
                if p.z <= lo.z + 0.02 {
                    pinned[i] = true;
                }
            }
        }
        // vertex -> vertex CSR (edges are unique so neighbours are already deduped)
        let mut off = vec![0u32; nv + 1];
        for &(a, b) in &uniq {
            off[a as usize + 1] += 1;
            off[b as usize + 1] += 1;
        }
        for i in 0..nv {
            off[i + 1] += off[i];
        }
        let mut nbrs = vec![0u32; off[nv] as usize];
        let mut cur = off.clone();
        for &(a, b) in &uniq {
            nbrs[cur[a as usize] as usize] = b;
            cur[a as usize] += 1;
            nbrs[cur[b as usize] as usize] = a;
            cur[b as usize] += 1;
        }
        // vertex -> face CSR
        let mut foff = vec![0u32; nv + 1];
        for t in &self.t {
            t.iter().for_each(|&i| foff[i as usize + 1] += 1);
        }
        for i in 0..nv {
            foff[i + 1] += foff[i];
        }
        let mut faces = vec![0u32; foff[nv] as usize];
        let mut fcur = foff.clone();
        for (ti, t) in self.t.iter().enumerate() {
            for &i in t {
                faces[fcur[i as usize] as usize] = ti as u32;
                fcur[i as usize] += 1;
            }
        }
        let mut pos = std::mem::take(&mut self.v);
        for _ in 0..iterations {
            for f in [0.45f32, -0.48] {
                let mut next = pos.clone();
                for vi in 0..nv {
                    let (n0, n1) = (off[vi] as usize, off[vi + 1] as usize);
                    if pinned[vi] || n0 == n1 {
                        continue;
                    }
                    let avg = nbrs[n0..n1].iter().fold(Vec3::ZERO, |a, &j| a + pos[j as usize]) / (n1 - n0) as f32;
                    let cand = pos[vi] + f * (avg - pos[vi]);
                    let ok = faces[foff[vi] as usize..foff[vi + 1] as usize].iter().all(|&ti| {
                        let t = self.t[ti as usize];
                        let old = tn(&pos, &t);
                        let mut moved = t.map(|i| pos[i as usize]);
                        let k = t.iter().position(|&i| i as usize == vi).unwrap();
                        moved[k] = cand;
                        let new = (moved[1] - moved[0]).cross(moved[2] - moved[0]);
                        old.dot(new) >= 0.0 && new.length() * 0.5 >= 1e-10
                    });
                    if ok {
                        next[vi] = cand;
                    }
                }
                pos = next;
            }
        }
        self.v = pos;
    }

    /// Decimated mesh plus the source index of every kept triangle.
    fn decimate_kept(&self, max_tris: usize) -> (Mesh, Vec<usize>) {
        if max_tris == 0 {
            return (Mesh::default(), Vec::new());
        }
        let Some((lo, hi)) = self.bbox().filter(|_| self.t.len() > max_tris) else {
            return (self.clone(), (0..self.t.len()).collect());
        };
        let n = (max_tris as f32 / 2.0).sqrt().clamp(24.0, 220.0);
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
        let (t, kept): (Vec<[u32; 3]>, Vec<usize>) = self
            .t
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.map(|i| vmap[i as usize])))
            .filter(|(_, t)| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .filter(|(_, t)| {
                let mut k = *t;
                k.sort_unstable();
                seen.insert(k)
            })
            .map(|(i, t)| (t, i))
            .unzip();
        (Mesh { v: acc.into_iter().map(|(s, c)| s / c as f32).collect(), t }, kept)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ColorPaletteItem {
    pub id: u16,
    pub hex: String,
    pub label: String,
}

#[derive(Clone, Debug)]
pub struct ColoredPart {
    pub part: PartMesh,
    pub default_color_id: u16,
    pub tri_colors: Vec<u16>,
}

#[derive(Clone, Debug)]
pub struct LoadedModelColors {
    pub palette: Vec<ColorPaletteItem>,
    pub parts: Vec<ColoredPart>,
}

/// Like [`load_parts`] but keeps filament colours (`.3mf`); `.stl`/`.obj` get one default colour.
pub fn load_colored_parts(path: &Path) -> Result<LoadedModelColors, String> {
    let is_3mf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    if !is_3mf {
        return Ok(LoadedModelColors {
            palette: vec![ColorPaletteItem { id: 1, hex: "#D8D3C6".into(), label: "Color 1".into() }],
            parts: load_parts(path)?
                .into_iter()
                .map(|part| ColoredPart { part, default_color_id: 1, tri_colors: vec![] })
                .collect(),
        });
    }
    let model = crate::analyzer::read_3mf_colored_meshes(path)?;
    Ok(LoadedModelColors {
        palette: model
            .palette
            .into_iter()
            .map(|(id, hex)| ColorPaletteItem { id, hex, label: format!("Color {id}") })
            .collect(),
        parts: model
            .bodies
            .into_iter()
            .map(|b| ColoredPart {
                part: PartMesh {
                    name: quick_xml::escape::unescape(&b.name).map(|s| s.into_owned()).unwrap_or(b.name),
                    mesh: Mesh { v: b.vertices.into_iter().map(Vec3::from).collect(), t: b.triangles },
                },
                default_color_id: b.default_color_id,
                tri_colors: b.tri_colors,
            })
            .collect(),
    })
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

/// Write a 3MF with per-object filament colours (`basematerials` + `extruder` metadata).
/// Each part is `(name, mesh, color_id, hex)`.
pub fn write_3mf_colored(path: &Path, parts: &[(&str, &Mesh, u16, &str)]) -> Result<(), String> {
    let mut slots: Vec<(u16, String)> = parts.iter().map(|p| (p.2, p.3.to_ascii_uppercase())).collect();
    slots.sort();
    slots.dedup_by_key(|s| s.0);
    let slot_of = |id: u16| slots.iter().position(|s| s.0 == id).unwrap_or(0);
    let mut objects = String::from("<basematerials id=\"1\">");
    for (id, hex) in &slots {
        objects.push_str(&format!("<base name=\"Color_{id}\" displaycolor=\"{}\"/>", xml_esc(hex)));
    }
    objects.push_str("</basematerials>");
    let mut build = String::new();
    let mut cfg = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n");
    for (i, (name, m, cid, _)) in parts.iter().enumerate() {
        let id = i + 2; // id 1 is the material group
        let n = xml_esc(name);
        let idx = slot_of(*cid);
        objects.push_str(&format!(
            "<object id=\"{id}\" name=\"{n}\" type=\"model\" pid=\"1\" pindex=\"{idx}\"><mesh><vertices>"
        ));
        for p in &m.v {
            objects.push_str(&format!("<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", p.x, p.y, p.z));
        }
        objects.push_str("</vertices><triangles>");
        for t in &m.t {
            objects.push_str(&format!("<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2]));
        }
        objects.push_str("</triangles></mesh></object>");
        build.push_str(&format!("<item objectid=\"{id}\"/>"));
        cfg.push_str(&format!(
            "<object id=\"{id}\"><metadata key=\"name\" value=\"{n}\"/><metadata key=\"extruder\" value=\"{}\"/></object>\n",
            idx + 1
        ));
    }
    cfg.push_str("</config>\n");
    let model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources>{objects}</resources><build>{build}</build></model>"
    );
    let project =
        serde_json::json!({ "filament_colour": slots.iter().map(|s| s.1.clone()).collect::<Vec<_>>() }).to_string();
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
        ("Metadata/project_settings.config", project.as_str()),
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

    #[test]
    fn colored_load_parity_decimate_and_write_roundtrip() {
        let tri = |o: f32| Mesh {
            v: vec![Vec3::new(o, 0.0, 0.0), Vec3::new(o + 1.0, 0.0, 0.0), Vec3::new(o, 1.0, 0.0)],
            t: vec![[0, 1, 2]],
        };
        let (a, b) = (tri(0.0), tri(5.0));
        let path = std::env::temp_dir().join("sparkx_colored_roundtrip.3mf");
        write_3mf_colored(&path, &[("A", &a, 3, "#112233"), ("B", &b, 1, "#AABBCC")]).unwrap();
        let plain = load_parts(&path).unwrap();
        let col = load_colored_parts(&path).unwrap();
        assert_eq!(plain.len(), col.parts.len());
        for (p, c) in plain.iter().zip(&col.parts) {
            assert_eq!(p.mesh.t, c.part.mesh.t);
            assert_eq!(p.name, c.part.name);
        }
        // slots sorted by id: 1 -> #AABBCC (extruder 1), 3 -> #112233 (extruder 2)
        assert_eq!(col.parts[0].default_color_id, 2);
        assert_eq!(col.parts[1].default_color_id, 1);
        assert_eq!(col.palette[0].hex, "#AABBCC");
        assert_eq!(col.palette[1].hex, "#112233");
        let (dm, dc) = a.decimate_for_preview_colored(&[4], 10);
        assert_eq!((dm.t.len(), dc), (1, vec![4]));
        let _ = std::fs::remove_file(&path);
    }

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
    fn smooth_surface_keeps_cube_and_cut_cap() {
        let mut c = cube();
        let before = c.v.clone();
        c.smooth_surface(4);
        assert_eq!(c.v, before);

        // lower hemisphere (R=10) closed by a planar cap fan at z = 0
        let (r, k, m) = (10.0f32, 8usize, 24usize);
        let mut v = vec![Vec3::new(0.0, 0.0, -r)];
        for ri in 1..=k {
            let th = ri as f32 * std::f32::consts::FRAC_PI_2 / k as f32;
            for j in 0..m {
                let ph = j as f32 * std::f32::consts::TAU / m as f32;
                v.push(Vec3::new(r * th.sin() * ph.cos(), r * th.sin() * ph.sin(), -r * th.cos()));
            }
        }
        let ring = |ri: usize, j: usize| (1 + (ri - 1) * m + j % m) as u32;
        let mut t = Vec::new();
        for j in 0..m {
            t.push([0, ring(1, j + 1), ring(1, j)]);
        }
        for ri in 1..k {
            for j in 0..m {
                t.push([ring(ri, j), ring(ri, j + 1), ring(ri + 1, j + 1)]);
                t.push([ring(ri, j), ring(ri + 1, j + 1), ring(ri + 1, j)]);
            }
        }
        v.push(Vec3::ZERO);
        let ctr = v.len() as u32 - 1;
        for j in 0..m {
            t.push([ctr, ring(k, j), ring(k, j + 1)]);
        }
        let mut s = Mesh { v, t };
        assert!(s.is_watertight() && s.volume_mm3() > 0.0);
        let orig = s.v.clone();
        s.smooth_surface(4);
        assert!(s.is_watertight());
        assert!(s.v.iter().zip(&orig).any(|(a, b)| a != b), "interior should move");
        assert!(s.v.iter().skip(1 + (k - 1) * m).all(|p| p.z.abs() < 1e-5), "cap stays coplanar");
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
