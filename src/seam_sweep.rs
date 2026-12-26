//! Continuous straight-line insertion checks for already closed seam pieces.
use crate::mesh::Mesh;
use glam::{DMat3, DVec3, Vec3};

// Allow flush mating surfaces and f32 round-off, not a manufacturing clearance.
const CONTACT_MM: f64 = 0.0002;
type Triangle = [DVec3; 3];

/// Return zero-based limb indices in insertion order. Each normal points OUT of
/// the torso. If moving i past seated j fails, i must be installed before j.
pub(crate) fn check_assembly(torso: &Mesh, limbs: &[(&Mesh, Vec3)]) -> Result<Vec<usize>, String> {
    let mut before = vec![Vec::new(); limbs.len()];
    for (i, &(moving, normal)) in limbs.iter().enumerate() {
        let n = normal
            .as_dvec3()
            .try_normalize()
            .ok_or("Invalid insertion axis")?;
        let (u, v) = n.any_orthonormal_pair();
        let frame = DMat3::from_cols(u, v, n).transpose();
        let mut faces: Vec<_> = projected(moving, frame).collect();
        if faces.is_empty() || torso.t.is_empty() {
            return Err("Missing insertion geometry".into());
        }
        let tree = Bounds::build(&mut faces);
        let blocked =
            |fixed| projected(fixed, frame).any(|face| tree.blocks(&faces, face, bounds(face)));
        if blocked(torso) {
            return Err(format!(
                "Part {}: insertion blocked by torso; adjust the seam or axis",
                i + 1
            ));
        }
        for (j, &(other, _)) in limbs.iter().enumerate() {
            if i != j && blocked(other) {
                before[j].push(i);
            }
        }
    }
    let mut order = Vec::with_capacity(limbs.len());
    let mut seated = vec![false; limbs.len()];
    while order.len() < limbs.len() {
        let next = (0..limbs.len()).find(|&j| !seated[j] && before[j].iter().all(|&i| seated[i]));
        let i = next.ok_or("No collision-free insertion order; adjust the seam axes")?;
        order.push(i);
        seated[i] = true;
    }
    Ok(order)
}

fn projected(mesh: &Mesh, frame: DMat3) -> impl Iterator<Item = Triangle> + '_ {
    let points: Vec<_> = mesh.v.iter().map(|p| frame * p.as_dvec3()).collect();
    mesh.t.iter().map(move |t| t.map(|i| points[i as usize]))
}

fn bounds([a, b, c]: Triangle) -> (DVec3, DVec3) {
    (a.min(b).min(c), a.max(b).max(c))
}

// Split the moving mesh in the plane transverse to insertion. The swept
// volume of each node extends from its lowest vertex to +infinity in Z.
struct Bounds {
    lo: DVec3,
    hi: DVec3,
    children: Option<Box<[Bounds; 2]>>,
}

impl Bounds {
    fn build(faces: &mut [Triangle]) -> Self {
        let (mut lo, mut hi) = bounds(faces[0]);
        for &face in &faces[1..] {
            let (a, b) = bounds(face);
            lo = lo.min(a);
            hi = hi.max(b);
        }
        let children = (faces.len() > 8).then(|| {
            let mid = faces.len() / 2;
            let axis = usize::from(hi.y - lo.y > hi.x - lo.x);
            let sum = |t: &Triangle| t[0][axis] + t[1][axis] + t[2][axis];
            faces.select_nth_unstable_by(mid, |a, b| sum(a).total_cmp(&sum(b)));
            let (a, b) = faces.split_at_mut(mid);
            Box::new([Self::build(a), Self::build(b)])
        });
        Self { lo, hi, children }
    }

    fn blocks(&self, faces: &[Triangle], fixed: Triangle, (lo, hi): (DVec3, DVec3)) -> bool {
        if self.lo.x >= hi.x
            || self.lo.y >= hi.y
            || self.hi.x <= lo.x
            || self.hi.y <= lo.y
            || self.lo.z + CONTACT_MM >= hi.z
        {
            return false;
        }
        if let Some(kids) = &self.children {
            let (left, right) = faces.split_at(faces.len() / 2);
            return kids[0].blocks(left, fixed, (lo, hi)) || kids[1].blocks(right, fixed, (lo, hi));
        }
        faces.iter().any(|&moving| intersects(fixed, moving))
    }
}

/// Separating-axis test against a triangle extruded along +Z. The extrusion
/// contributes three side normals and one extra edge direction (+Z). A face
/// normal or edge cross product with positive Z can only separate if the
/// entire fixed triangle lies below the start of the moving half-prism.
fn intersects(fixed: Triangle, moving: Triangle) -> bool {
    let edges = |[a, b, c]: Triangle| [b - a, c - b, a - c];
    let a = edges(fixed);
    let b = edges(moving);
    let span = |t: Triangle, axis: DVec3| {
        let [x, y, z] = t.map(|p| axis.dot(p));
        (x.min(y).min(z), x.max(y).max(z))
    };
    for edge in a.into_iter().chain(b) {
        let axis = edge.cross(DVec3::Z);
        let (l, h) = span(fixed, axis);
        let (s, t) = span(moving, axis);
        if h <= s || t <= l {
            return false;
        }
    }
    let separated = |axis: DVec3| {
        let up = if axis.z < 0. { -axis } else { axis };
        up.z > 0. && span(fixed, up).1 <= span(moving, up).0 + CONTACT_MM * up.z
    };
    !separated(a[0].cross(a[1]))
        && !separated(b[0].cross(b[1]))
        && !a.iter().any(|u| b.iter().any(|v| separated(u.cross(*v))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brick(center: Vec3, size: [f32; 3]) -> Mesh {
        let v = (0..8)
            .map(|i| {
                let corner =
                    Vec3::from_array([1, 2, 4].map(|bit| if i & bit == 0 { -0.5 } else { 0.5 }));
                center + corner * Vec3::from_array(size)
            })
            .collect();
        let t = vec![
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
        ];
        Mesh { v, t }
    }

    #[test]
    fn flush_seat_allowed_but_overlap_and_bad_axis_rejected() {
        let base = brick(Vec3::ZERO, [2.; 3]);
        let seat = brick(2. * Vec3::Z, [2.; 3]);
        assert_eq!(check_assembly(&base, &[(&seat, Vec3::Z)]).unwrap(), [0]);
        let pushed = brick(1.99 * Vec3::Z, [2.; 3]);
        assert!(check_assembly(&base, &[(&pushed, Vec3::Z)]).is_err());
        assert!(check_assembly(&base, &[(&seat, Vec3::ZERO)]).is_err());
    }

    #[test]
    fn crossed_bars_block_mid_travel_even_without_vertex_hits() {
        let fixed = brick(Vec3::ZERO, [0.05, 8., 0.05]);
        let bar = brick(-30. * Vec3::Z, [8., 0.05, 0.05]);
        assert!(check_assembly(&fixed, &[(&bar, Vec3::Z)])
            .unwrap_err()
            .contains("torso"));
        assert!(check_assembly(&fixed, &[(&bar, Vec3::new(1., 0., 1.))]).is_ok());
    }

    #[test]
    fn insert_inner_piece_first_or_reject_a_cycle() {
        let base = brick(4. * Vec3::X, [1.; 3]);
        let inner = brick(Vec3::ZERO, [1.; 3]);
        let outer = brick(4. * Vec3::Z, [1.; 3]);
        assert_eq!(
            check_assembly(&base, &[(&outer, Vec3::Z), (&inner, Vec3::Z)]).unwrap(),
            [1, 0]
        );
        assert!(check_assembly(&base, &[(&outer, -Vec3::Z), (&inner, Vec3::Z)]).is_err());
    }
}
