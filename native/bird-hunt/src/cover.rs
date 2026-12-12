// Packed by make_meadow.py from the same faces as meadow.gltf.
use glam::Vec3;

type Triangle = [Vec3; 3];

struct Node {
    bounds: (Vec3, Vec3),
    end: usize,
    leaf: std::ops::Range<usize>,
}
pub(super) struct Cover {
    nodes: Vec<Node>,
    triangles: Vec<Triangle>,
}

fn subdivide(nodes: &mut Vec<Node>, faces: &mut [Triangle], offset: usize) {
    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = -min;
    for &[a, ab, ac] in faces.iter() {
        min = min.min(a).min(a + ab).min(a + ac);
        max = max.max(a).max(a + ab).max(a + ac);
    }
    let size = max - min;
    let index = nodes.len();
    nodes.push(Node {
        // Outward padding covers rounding at coplanar faces and shared edges.
        bounds: ((min + max) * 0.5, size + Vec3::splat(0.0001)),
        end: index + 1,
        leaf: offset..offset + faces.len(),
    });
    if faces.len() > 12 {
        let axis = size.max_position();
        let middle = faces.len() / 2;
        let centroid = |t: &Triangle| t[0][axis] + (t[1][axis] + t[2][axis]) / 3.;
        faces.select_nth_unstable_by(middle, |a, b| centroid(a).total_cmp(&centroid(b)));
        let (left, right) = faces.split_at_mut(middle);
        subdivide(nodes, left, offset);
        subdivide(nodes, right, offset + middle);
        nodes[index].end = nodes.len();
        nodes[index].leaf = 0..0;
    }
}

fn vector(words: &mut std::slice::ChunksExact<'_, u8>) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| {
        f32::from_le_bytes(words.next().unwrap().try_into().unwrap())
    }))
}

impl Cover {
    pub(super) fn load(data: &[u8]) -> Self {
        let mut bytes = data.chunks_exact(4);
        let mut nodes = Vec::new();
        let mut triangles = Vec::new();
        while bytes.len() > 0 {
            let _group_min = vector(&mut bytes);
            let _group_max = vector(&mut bytes);
            let count = u32::from_le_bytes(bytes.next().unwrap().try_into().unwrap());
            let start = triangles.len();
            triangles.extend((0..count).map(|_| std::array::from_fn(|_| vector(&mut bytes))));
            if count > 0 {
                subdivide(&mut nodes, &mut triangles[start..], start);
            }
        }
        Self { nodes, triangles }
    }

    pub(super) fn nearest(&self, origin: Vec3, ray: Vec3, limit: f32) -> f32 {
        let mut nearest = limit;
        let mut index = 0;
        while index < self.nodes.len() {
            let node = &self.nodes[index];
            if !super::solid_distance(origin, ray, node.bounds).is_some_and(|d| d < nearest) {
                index = node.end;
                continue;
            }
            index += 1;
            for &[a, e1, e2] in &self.triangles[node.leaf.clone()] {
                let h = ray.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-7 {
                    continue;
                }
                let from = origin - a;
                let u = from.dot(h) / det;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let q = from.cross(e1);
                let v = ray.dot(q) / det;
                if v < 0. || u + v > 1. {
                    continue;
                }
                let t = e2.dot(q) / det;
                if t > 0. {
                    nearest = nearest.min(t);
                }
            }
        }
        nearest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdivision_preserves_nearest_hits() {
        for data in [
            include_bytes!("cover.bin").as_slice(),
            include_bytes!("rotor-cover.bin").as_slice(),
        ] {
            let cover = Cover::load(data);
            let all_faces = Cover {
                nodes: vec![Node {
                    bounds: (Vec3::ZERO, Vec3::splat(1000.)),
                    end: 1,
                    leaf: 0..cover.triangles.len(),
                }],
                triangles: cover.triangles.clone(),
            };
            for index in (0..cover.triangles.len()).step_by(5) {
                let [a, ab, ac] = cover.triangles[index];
                let target = a + (ab + ac) / 3.;
                let origin = Vec3::new((index % 9) as f32 * 0.2 - 0.8, 1.58, 4.);
                let ray = (target - origin).normalize();
                for limit in [origin.distance(target) * 0.93, f32::INFINITY] {
                    let expected = all_faces.nearest(origin, ray, limit);
                    let found = cover.nearest(origin, ray, limit);
                    assert!(expected == found || (expected - found).abs() < 1e-5);
                }
            }
        }
    }
}
