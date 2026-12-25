//! Orbit-camera 3D viewport: glow (GPU) path with a CPU flat-shaded fallback for headless/screenshots.
use crate::mesh::Mesh;
use crate::splitter::JointSite;
use egui::{epaint::WHITE_UV, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke};
use glam::{Mat4, Vec3};
use glow::HasContext;
use std::sync::{Arc, Mutex};

const FOV_Y: f32 = std::f32::consts::FRAC_PI_4;
const CPU_PREVIEW_TRIS: usize = 20_000;
const BG: Color32 = Color32::from_rgb(0x16, 0x18, 0x1B);
const FRAME: Color32 = Color32::from_rgb(0x2A, 0x2E, 0x33);
const AMBER: Color32 = Color32::from_rgb(0xE0, 0xA2, 0x3B);
const HINT: &str = "Drag: orbit · Right-drag: pan · Scroll: zoom · 2x Click: fit";
const AMBER_F: [f32; 3] = [0xE0 as f32 / 255.0, 0xA2 as f32 / 255.0, 0x3B as f32 / 255.0];
const COLOR_A: [f32; 3] = [0x6E as f32 / 255.0, 0x80 as f32 / 255.0, 0x96 as f32 / 255.0];
const COLOR_B: [f32; 3] = [0xD8 as f32 / 255.0, 0xD4 as f32 / 255.0, 0xCC as f32 / 255.0];

#[derive(Clone, Debug)]
pub struct PreviewPart {
    pub name: String,
    pub mesh: Mesh,
    pub is_part_b: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self { yaw: -0.8, pitch: 0.5, distance: 300.0, target: Vec3::ZERO }
    }
}

impl OrbitCamera {
    pub fn frame_bbox(&mut self, min: Vec3, max: Vec3) {
        self.target = (min + max) * 0.5;
        self.distance = ((max - min).length() * 0.5).max(1.0) / (FOV_Y * 0.5).sin() * 1.05;
    }

    /// Returns (view, proj, eye). Z is up.
    pub fn view_proj(&self, aspect: f32) -> (Mat4, Mat4, Vec3) {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let eye = self.target + self.distance * Vec3::new(cp * cy, cp * sy, sp);
        let view = Mat4::look_at_rh(eye, self.target, Vec3::Z);
        let proj = Mat4::perspective_rh_gl(FOV_Y, aspect.max(1e-3), (self.distance * 0.02).max(0.1), self.distance * 10.0 + 1000.0);
        (view, proj, eye)
    }
}

struct Scene {
    revision: u64,
    parts: Vec<PreviewPart>,
    preview: Vec<Mesh>,
    joints: Vec<JointSite>,
    cut_normal: Vec3,
    bbox: Option<(Vec3, Vec3)>,
}

#[derive(Default)]
struct GlState {
    revision: u64,
    uploaded: bool,
    failed: bool,
    prog: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    bufs: Vec<glow::Buffer>,
    /// (first index, index count, is_part_b)
    ranges: Vec<(i32, i32, bool)>,
    /// Selected-joint highlight indices; `hl_key` is the selection they were built for (None = stale).
    hl_key: Option<Option<usize>>,
    hl_ebo: Option<glow::Buffer>,
    hl_ranges: Vec<(i32, i32, bool)>,
}

/// True if a triangle centroid lies in the peg/socket volume of joint `j` (cut axis `n`).
fn joint_hit(j: &JointSite, n: Vec3, cen: Vec3) -> bool {
    let d = cen - j.center_3d;
    let ax = d.dot(n);
    (d - n * ax).length() <= j.radius_mm + 1.0 && (-(j.depth_mm + 0.6)..=0.1).contains(&ax)
}

pub struct Viewport3D {
    pub cam: OrbitCamera,
    pub explode_mm: f32,
    pub selected_joint: Option<usize>,
    pub use_cpu_fallback: bool,
    pub wireframe_overlay: bool,
    /// Localized hint text; `None` shows the English default.
    pub hint_override: Option<String>,
    scene: Arc<Scene>,
    gl: Arc<Mutex<GlState>>,
    revision: u64,
}

impl Default for Viewport3D {
    fn default() -> Self {
        Self {
            cam: OrbitCamera::default(),
            explode_mm: 0.0,
            selected_joint: None,
            use_cpu_fallback: false,
            wireframe_overlay: false,
            hint_override: None,
            scene: Arc::new(Scene { revision: 0, parts: vec![], preview: vec![], joints: vec![], cut_normal: Vec3::Z, bbox: None }),
            gl: Arc::default(),
            revision: 0,
        }
    }
}

fn project(vp: &Mat4, p: Vec3, rect: Rect) -> Option<Pos2> {
    let c = *vp * p.extend(1.0);
    if c.w <= 1e-4 {
        return None;
    }
    Some(pos2(rect.center().x + c.x / c.w * 0.5 * rect.width(), rect.center().y - c.y / c.w * 0.5 * rect.height()))
}

impl Viewport3D {
    pub fn set_scene(&mut self, parts: Vec<PreviewPart>, joints: Vec<JointSite>, _cut_origin: Vec3, cut_normal: Vec3) {
        self.revision += 1;
        let preview = parts.iter().map(|p| p.mesh.decimate_for_preview(CPU_PREVIEW_TRIS)).collect();
        let bbox = parts.iter().filter_map(|p| p.mesh.bbox()).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        if let Some((lo, hi)) = bbox {
            self.cam.frame_bbox(lo, hi);
        }
        self.scene = Arc::new(Scene { revision: self.revision, parts, preview, joints, cut_normal: cut_normal.normalize_or_zero(), bbox });
    }

    pub fn show(&mut self, ui: &mut egui::Ui, size: egui::Vec2) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if self.gl.lock().map(|g| g.failed).unwrap_or(true) {
            self.use_cpu_fallback = true;
        }
        self.handle_input(ui, &resp);

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BG);
        let (view, proj, eye) = self.cam.view_proj(rect.aspect_ratio());
        let vp = proj * view;
        let floor_z = self.scene.bbox.map_or(0.0, |b| b.0.z);
        let c = self.cam.target;
        for i in -4..=4 {
            let o = i as f32 * 32.0;
            for (a, b) in [
                (Vec3::new(c.x + o, c.y - 128.0, floor_z), Vec3::new(c.x + o, c.y + 128.0, floor_z)),
                (Vec3::new(c.x - 128.0, c.y + o, floor_z), Vec3::new(c.x + 128.0, c.y + o, floor_z)),
            ] {
                if let (Some(a), Some(b)) = (project(&vp, a, rect), project(&vp, b, rect)) {
                    painter.line_segment([a, b], Stroke::new(1.0_f32, FRAME));
                }
            }
        }

        let offset_b = self.scene.cut_normal * self.explode_mm;
        if self.use_cpu_fallback {
            self.paint_cpu(&painter, rect, &vp, &view, offset_b);
        } else {
            let (scene, gl, aspect_vp) = (self.scene.clone(), self.gl.clone(), vp);
            let (sel, wire) = (self.selected_joint, self.wireframe_overlay);
            painter.add(egui::PaintCallback {
                rect,
                callback: Arc::new(egui_glow::CallbackFn::new(move |_, p| draw_gl(p.gl(), &gl, &scene, &aspect_vp, eye, offset_b, sel, wire))),
            });
            ui.ctx().request_repaint();
        }

        for j in &self.scene.joints {
            if let Some(p) = project(&vp, j.center_3d, rect) {
                painter.circle_filled(p, 4.0, AMBER);
                if self.selected_joint == Some(j.id) {
                    painter.circle_stroke(p, 9.0, Stroke::new(2.0_f32, Color32::WHITE));
                }
            }
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, FRAME));
        painter.text(
            rect.left_bottom() + vec2(8.0, -8.0),
            Align2::LEFT_BOTTOM,
            self.hint_override.as_deref().unwrap_or(HINT),
            FontId::proportional(11.0),
            Color32::from_gray(130),
        );
        resp
    }

    fn handle_input(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        let d = resp.drag_delta();
        if resp.dragged_by(egui::PointerButton::Primary) {
            self.cam.yaw -= d.x * 0.01;
            self.cam.pitch = (self.cam.pitch + d.y * 0.01).clamp(-1.5, 1.5);
        } else if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            let (sy, cy) = self.cam.yaw.sin_cos();
            let right = Vec3::new(-sy, cy, 0.0);
            let up = Vec3::Z;
            self.cam.target += (-right * d.x + up * d.y) * self.cam.distance * 0.0015;
        }
        if resp.hovered() {
            let s = ui.input(|i| i.smooth_scroll_delta.y);
            self.cam.distance = (self.cam.distance * (-s * 0.002).exp()).clamp(1.0, 100_000.0);
        }
        if resp.double_clicked() {
            if let Some((lo, hi)) = self.scene.bbox {
                self.cam.frame_bbox(lo, hi);
            }
        }
    }

    fn paint_cpu(&self, painter: &egui::Painter, rect: Rect, vp: &Mat4, view: &Mat4, offset_b: Vec3) {
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> = Vec::new();
        // Key light offset from the view axis (camera space) so facets differ in shade.
        let light = view.inverse().transform_vector3(Vec3::new(0.35, 0.55, 0.75).normalize()).normalize_or_zero();
        let joint = self.selected_joint.and_then(|id| self.scene.joints.iter().find(|j| j.id == id));
        let n = self.scene.cut_normal;
        for (part, m) in self.scene.parts.iter().zip(&self.scene.preview) {
            let (off, base) = if part.is_part_b { (offset_b, COLOR_B) } else { (Vec3::ZERO, COLOR_A) };
            for t in &m.t {
                let w = t.map(|i| m.v[i as usize] + off);
                let fnrm = (w[1] - w[0]).cross(w[2] - w[0]).normalize_or_zero();
                let cen = (w[0] + w[1] + w[2]) / 3.0;
                let shade = 0.32 + 0.68 * fnrm.dot(light).abs();
                let [a, b, c] = w.map(|p| project(vp, p, rect));
                if let (Some(a), Some(b), Some(c)) = (a, b, c) {
                    let base = if joint.is_some_and(|j| joint_hit(j, n, cen - off)) { AMBER_F } else { base };
                    let col = Color32::from_rgb(
                        (base[0] * shade * 255.0) as u8,
                        (base[1] * shade * 255.0) as u8,
                        (base[2] * shade * 255.0) as u8,
                    );
                    tris.push(((*view * cen.extend(1.0)).z, [a, b, c], col));
                }
            }
        }
        tris.sort_by(|a, b| a.0.total_cmp(&b.0)); // view z is negative ahead: far first
        let mut mesh = egui::Mesh::default();
        for (_, p, col) in &tris {
            let i = mesh.vertices.len() as u32;
            for q in p {
                mesh.vertices.push(egui::epaint::Vertex { pos: *q, uv: WHITE_UV, color: *col });
            }
            mesh.indices.extend([i, i + 1, i + 2]);
        }
        painter.add(Shape::mesh(mesh));
        if self.wireframe_overlay {
            for (_, p, _) in &tris {
                painter.add(Shape::closed_line(p.to_vec(), Stroke::new(0.5_f32, Color32::from_black_alpha(90))));
            }
        }
    }
}

const VS: &str = "#version 330 core
layout(location=0) in vec3 a_pos; layout(location=1) in vec3 a_nrm;
uniform mat4 u_vp; uniform vec3 u_off;
out vec3 v_pos; out vec3 v_nrm;
void main(){ v_pos=a_pos+u_off; v_nrm=a_nrm; gl_Position=u_vp*vec4(v_pos,1.0); }";
const FS: &str = "#version 330 core
in vec3 v_pos; in vec3 v_nrm; uniform vec3 u_eye; uniform vec3 u_color; out vec4 o;
void main(){ vec3 n=normalize(v_nrm); vec3 v=normalize(u_eye-v_pos); float d=abs(dot(n,v));
  float rim=pow(1.0-d,3.0)*0.35; o=vec4(u_color*(0.25+0.75*d)+vec3(rim),1.0); }";

unsafe fn build_program(gl: &glow::Context) -> Result<glow::Program, String> {
    let prog = gl.create_program()?;
    let mut shaders = vec![];
    for (kind, src) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(gl.get_shader_info_log(s));
        }
        gl.attach_shader(prog, s);
        shaders.push(s);
    }
    gl.link_program(prog);
    let ok = gl.get_program_link_status(prog);
    for s in shaders {
        gl.detach_shader(prog, s);
        gl.delete_shader(s);
    }
    if ok { Ok(prog) } else { Err(gl.get_program_info_log(prog)) }
}

/// Interleaved pos+smooth-normal f32x6 vertices, all parts concatenated.
unsafe fn upload(gl: &glow::Context, s: &mut GlState, scene: &Scene) -> Result<(), String> {
    for b in s.bufs.drain(..) {
        gl.delete_buffer(b);
    }
    if let Some(v) = s.vao.take() {
        gl.delete_vertex_array(v);
    }
    let (mut verts, mut idx) = (Vec::<f32>::new(), Vec::<u32>::new());
    s.ranges.clear();
    s.hl_key = None;
    if let Some(b) = s.hl_ebo.take() {
        gl.delete_buffer(b);
    }
    for p in &scene.parts {
        let base = (verts.len() / 6) as u32;
        let mut nrm = vec![Vec3::ZERO; p.mesh.v.len()];
        for t in &p.mesh.t {
            let [a, b, c] = t.map(|i| p.mesh.v[i as usize]);
            let n = (b - a).cross(c - a);
            for i in t {
                nrm[*i as usize] += n;
            }
        }
        for (v, n) in p.mesh.v.iter().zip(&nrm) {
            let n = n.normalize_or_zero();
            verts.extend([v.x, v.y, v.z, n.x, n.y, n.z]);
        }
        s.ranges.push((idx.len() as i32, p.mesh.t.len() as i32 * 3, p.is_part_b));
        idx.extend(p.mesh.t.iter().flatten().map(|i| i + base));
    }
    let vao = gl.create_vertex_array()?;
    let (vbo, ebo) = (gl.create_buffer()?, gl.create_buffer()?);
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&verts), glow::STATIC_DRAW);
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&idx), glow::STATIC_DRAW);
    for (loc, off) in [(0, 0), (1, 12)] {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_f32(loc, 3, glow::FLOAT, false, 24, off);
    }
    s.vao = Some(vao);
    s.bufs = vec![vbo, ebo];
    s.revision = scene.revision;
    s.uploaded = true;
    Ok(())
}

fn bytes<T>(v: &[T]) -> &[u8] {
    // SAFETY: only called with f32/u32 slices (plain data, no padding).
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

#[allow(clippy::too_many_arguments)]
fn draw_gl(gl: &glow::Context, state: &Mutex<GlState>, scene: &Scene, vp: &Mat4, eye: Vec3, offset_b: Vec3, sel: Option<usize>, wire: bool) {
    let Ok(mut s) = state.lock() else { return };
    if s.failed {
        return;
    }
    unsafe {
        if s.prog.is_none() {
            match build_program(gl) {
                Ok(p) => s.prog = Some(p),
                Err(_) => {
                    s.failed = true;
                    return;
                }
            }
        }
        if (!s.uploaded || s.revision != scene.revision) && upload(gl, &mut s, scene).is_err() {
            s.failed = true;
            return;
        }
        let prog = s.prog.unwrap();
        gl.use_program(Some(prog));
        gl.enable(glow::DEPTH_TEST);
        gl.disable(glow::CULL_FACE);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(prog, "u_vp").as_ref(), false, &vp.to_cols_array());
        gl.uniform_3_f32(gl.get_uniform_location(prog, "u_eye").as_ref(), eye.x, eye.y, eye.z);
        if s.hl_key != Some(sel) {
            if let Some(b) = s.hl_ebo.take() {
                gl.delete_buffer(b);
            }
            s.hl_ranges.clear();
            let mut idx = Vec::<u32>::new();
            if let Some(j) = sel.and_then(|id| scene.joints.iter().find(|j| j.id == id)) {
                let mut base = 0u32;
                for p in &scene.parts {
                    let first = idx.len();
                    for t in &p.mesh.t {
                        let cen = t.map(|i| p.mesh.v[i as usize]).into_iter().sum::<Vec3>() / 3.0;
                        if joint_hit(j, scene.cut_normal, cen) {
                            idx.extend(t.iter().map(|i| i + base));
                        }
                    }
                    base += p.mesh.v.len() as u32;
                    if idx.len() > first {
                        s.hl_ranges.push((first as i32, (idx.len() - first) as i32, p.is_part_b));
                    }
                }
            }
            if !idx.is_empty() {
                if let Ok(b) = gl.create_buffer() {
                    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(b));
                    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&idx), glow::STATIC_DRAW);
                    s.hl_ebo = Some(b);
                }
            }
            s.hl_key = Some(sel);
        }
        let (u_off, u_color) = (gl.get_uniform_location(prog, "u_off"), gl.get_uniform_location(prog, "u_color"));
        let draw = |ebo: Option<glow::Buffer>, ranges: &[(i32, i32, bool)], color: Option<[f32; 3]>| {
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, ebo); // VAO-bound: swaps the index source
            for &(first, count, is_b) in ranges {
                let (o, c) = if is_b { (offset_b, COLOR_B) } else { (Vec3::ZERO, COLOR_A) };
                let c = color.unwrap_or(c);
                gl.uniform_3_f32(u_off.as_ref(), o.x, o.y, o.z);
                gl.uniform_3_f32(u_color.as_ref(), c[0], c[1], c[2]);
                gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, first * 4);
            }
        };
        let main_ebo = s.bufs.get(1).copied();
        gl.bind_vertex_array(s.vao);
        draw(main_ebo, &s.ranges, None);
        if s.hl_ebo.is_some() {
            gl.enable(glow::POLYGON_OFFSET_FILL);
            gl.polygon_offset(-1.0, -1.0);
            draw(s.hl_ebo, &s.hl_ranges, Some(AMBER_F));
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
        if wire {
            gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE);
            gl.enable(glow::POLYGON_OFFSET_LINE);
            gl.polygon_offset(-1.0, -1.0);
            draw(main_ebo, &s.ranges, Some([0.05, 0.06, 0.07]));
            gl.disable(glow::POLYGON_OFFSET_LINE);
            gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
        }
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, main_ebo);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.disable(glow::DEPTH_TEST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splitter::JointKind;

    fn cube(min: Vec3, s: f32) -> Mesh {
        let v: Vec<Vec3> = (0..8)
            .map(|i| min + s * Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2 & 1) as f32))
            .collect();
        let t = [
            [0, 2, 1], [1, 2, 3], [4, 5, 6], [5, 7, 6], [0, 1, 4], [1, 5, 4],
            [2, 6, 3], [3, 6, 7], [0, 4, 2], [2, 4, 6], [1, 3, 5], [3, 7, 5],
        ];
        Mesh { v, t: t.to_vec() }
    }

    #[test]
    fn cpu_fallback_renders_in_headless_egui() {
        let mut vp = Viewport3D::default();
        let part = |n: &str, x, b| PreviewPart { name: n.into(), mesh: cube(Vec3::new(x, 0.0, 0.0), 20.0), is_part_b: b };
        let joint = JointSite {
            id: 0,
            center_3d: Vec3::new(20.0, 10.0, 10.0),
            radius_mm: 3.0,
            depth_mm: 6.0,
            wall_mm: 1.2,
            kind: JointKind::TaperedPeg,
        };
        vp.set_scene(vec![part("a", 0.0, false), part("b", 20.0, true)], vec![joint], Vec3::new(20.0, 0.0, 0.0), Vec3::X);
        vp.use_cpu_fallback = true;
        vp.explode_mm = 10.0;
        vp.selected_joint = Some(0);
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                vp.show(ui, vec2(400.0, 300.0));
            });
        });
        assert!(!out.shapes.is_empty());
        let painted = out.shapes.iter().any(|s| matches!(&s.shape, Shape::Mesh(m) if m.indices.len() >= 3 * 24));
        assert!(painted, "no triangle mesh painted");
    }

    #[test]
    fn orbit_camera_frame_and_drag() {
        let mut c = OrbitCamera::default();
        c.frame_bbox(Vec3::new(10.0, 20.0, 0.0), Vec3::new(30.0, 40.0, 20.0));
        assert_eq!(c.target, Vec3::new(20.0, 30.0, 10.0));
        let d1 = c.distance;
        c.frame_bbox(Vec3::ZERO, Vec3::splat(100.0));
        assert!(c.distance > d1 && c.distance.is_finite());
        let (view, proj, eye) = c.view_proj(1.5);
        assert!(((eye - c.target).length() - c.distance).abs() < 1e-3);
        assert!(view.is_finite() && proj.is_finite());
    }
}
