//! Cached rigid armor and pose-aware skinned surface intersections.
use crate::gltf_model::PrimitiveMode;
use crate::scene::SceneManager;
use crate::spatial::{Bounds, Bvh};
use glam::{Mat4, Vec3, Vec4};
use std::cell::Cell;

// glTF node IDs. The first six retain the authored grapple aiming slots.
pub(super) const ARMOR_NODES: [usize; 15] = [7, 13, 5, 11, 4, 10, 1, 2, 3, 8, 14, 9, 15, 6, 12];
const COUNT: usize = ARMOR_NODES.len();
const LEFT_FIST: usize = 11;
const RIGHT_FIST: usize = 12;
type Triangle = [Vec3; 3];

pub(super) struct Armor {
    regions: std::sync::Arc<[Region; COUNT]>,
    last_cast: Cell<Option<Cast>>,
}

#[derive(Clone, Copy)]
pub(super) struct Cast {
    #[cfg(any(test, target_arch = "wasm32"))]
    frames: [Mat4; COUNT],
    pub(super) slot: usize,
    pub(super) local: Vec3,
    mixed: Option<[Vec4; COUNT]>,
}

impl Cast {
    pub(super) fn contact(&self, frames: &[Mat4; COUNT]) -> Vec3 {
        if let Some(anchor) = self.mixed {
            return frames
                .iter()
                .zip(anchor)
                .map(|(frame, point)| (*frame * point).truncate())
                .sum();
        }
        frames[self.slot].transform_point3(self.local)
    }
}

struct Region {
    triangles: Vec<Triangle>,
    tree: Bvh,
    interior: Vec3,
    diagonal: f32,
    bounds: (Vec3, Vec3),
    mixed: Option<MixedTree>,
}

#[derive(Clone, Copy)]
struct Influence {
    slot: usize,
    weight: f32,
    point: Vec3,
}

struct MixedFace {
    vertices: [Box<[Influence]>; 3],
    center: Vec3,
}

struct MixedTree {
    bounds: Vec<(usize, Bounds)>,
    children: MixedChildren,
}

enum MixedChildren {
    Branch(Box<[MixedTree; 2]>),
    Leaf(Vec<MixedFace>),
}

impl Armor {
    pub(super) fn bind(scene: &SceneManager, actor: u32) -> Result<Self, String> {
        let model = scene.model(actor).ok_or("Armor actor has no model")?;
        let asset = &model.asset;
        let mut triangles: [Vec<Triangle>; COUNT] = Default::default();
        let mut mixed: [Vec<MixedFace>; COUNT] = Default::default();
        let mut aim_extents = [None::<(Vec3, Vec3)>; 6];
        let mut cap_center_sum = [Vec3::ZERO; COUNT];
        let mut cap_area = [0.; COUNT];
        for &node_index in &model.pose.active_nodes {
            let node = &asset.nodes[node_index];
            let (Some(mesh_index), Some(skin_index)) = (node.mesh, node.skin) else {
                continue;
            };
            let skin = &asset.skins[skin_index];
            let slots: Vec<_> = skin
                .joints
                .iter()
                .map(|joint| ARMOR_NODES.iter().position(|node| node == joint))
                .collect();
            let right_hand_weapon = node
                .name
                .as_deref()
                .is_some_and(|name| name.starts_with("warden") || name.starts_with("hunter"));
            for &primitive_index in &asset.meshes[mesh_index].primitives {
                let primitive = &asset.primitives[primitive_index];
                if primitive.mode != PrimitiveMode::Triangles {
                    continue;
                }
                let is_cap = primitive
                    .material
                    .is_some_and(|id| asset.materials[id].name.as_deref() == Some("Dyed fabric"));
                let vertices = &asset.vertices[primitive.vertices.clone()];
                let left_fist = triangles[LEFT_FIST].len();
                let right_fist = triangles[RIGHT_FIST].len();
                for face in primitive.indices.as_chunks::<3>().0 {
                    let corners = [face[0], face[1], face[2]].map(|i| &vertices[i as usize]);
                    let single = corners.map(|v| {
                        let mut weights = v.influences.iter().filter(|(_, w)| *w > 0.);
                        let &(joint, weight) = weights.next()?;
                        (weight == 1. && weights.next().is_none()).then_some(joint as usize)
                    });
                    if let [Some(a), Some(b), Some(c)] = single {
                        if a == b && b == c {
                            let Some(slot) = slots[a] else { continue };
                            let points = corners.map(|v| {
                                skin.inverse_bind_matrices[a]
                                    .transform_point3(Vec3::from_array(v.position))
                            });
                            if slot < aim_extents.len() {
                                let rigid_plate =
                                    corners.iter().all(|v| v.joints == [a as u16, 0, 0, 0]);
                                let leg_loft = slot >= 2
                                    && corners.iter().all(|v| {
                                        v.joints[0] == a as u16
                                            && skin.joints[v.joints[1] as usize]
                                                == ARMOR_NODES[slot] + 1
                                    });
                                if rigid_plate || leg_loft {
                                    let (min, max) = extents(points);
                                    let bounds = &mut aim_extents[slot];
                                    *bounds =
                                        Some(bounds.map_or((min, max), |(lo, hi)| {
                                            (min.min(lo), max.max(hi))
                                        }));
                                }
                                if is_cap && rigid_plate {
                                    let [a, b, c] = points;
                                    let area = (b - a).cross(c - a).length();
                                    cap_center_sum[slot] += (a + b + c) * (area / 3.);
                                    cap_area[slot] += area;
                                }
                            }
                            triangles[slot].push(points);
                            continue;
                        }
                    }
                    let mut weight_by_slot = [0.; COUNT];
                    let points = corners.map(|v| Vec3::from_array(v.position));
                    let vertices = std::array::from_fn(|i| {
                        corners[i]
                            .influences
                            .iter()
                            .filter(|(_, w)| *w > 0.)
                            .filter_map(|&(joint, weight)| {
                                let slot = slots[joint as usize]?;
                                weight_by_slot[slot] += weight;
                                let point = skin.inverse_bind_matrices[joint as usize]
                                    .transform_point3(points[i]);
                                Some(Influence {
                                    slot,
                                    weight,
                                    point,
                                })
                            })
                            .collect::<Box<[_]>>()
                    });
                    // A convex hull of each node's influences is conservative
                    // for the normalized skin weights used by the renderer.
                    if vertices
                        .iter()
                        .any(|v| (v.iter().map(|inf| inf.weight).sum::<f32>() - 1.).abs() > 1e-5)
                    {
                        continue;
                    }
                    let slot = (0..COUNT)
                        .max_by(|&a, &b| weight_by_slot[a].total_cmp(&weight_by_slot[b]))
                        .unwrap();
                    mixed[slot].push(MixedFace {
                        vertices,
                        center: (points[0] + points[1] + points[2]) / 3.,
                    });
                }
                if right_hand_weapon {
                    // gear.mjs emits the rigid weapon on the right hand before
                    // that hand's fist. Both fists have matching topology in
                    // each primitive, including variants and distant LODs.
                    let fist_faces = triangles[LEFT_FIST].len() - left_fist;
                    let right_faces = &mut triangles[RIGHT_FIST];
                    let weapon_end = right_faces.len().saturating_sub(fist_faces);
                    if weapon_end >= right_fist {
                        right_faces.drain(right_fist..weapon_end);
                    }
                }
            }
        }
        let regions = std::array::from_fn(|slot| {
            let aim = (cap_area[slot] > 0.)
                .then(|| cap_center_sum[slot] / cap_area[slot])
                .or_else(|| {
                    aim_extents
                        .get(slot)
                        .and_then(|b| b.map(|(min, max)| (min + max) * 0.5))
                });
            Region::new(
                std::mem::take(&mut triangles[slot]),
                aim,
                std::mem::take(&mut mixed[slot]),
            )
        });
        if let Some(slot) = regions[..6].iter().position(|r| r.triangles.is_empty()) {
            return Err(format!(
                "Armor is missing rigid geometry for joint {}",
                ARMOR_NODES[slot]
            ));
        }
        Ok(Self {
            regions: std::sync::Arc::new(regions),
            last_cast: Cell::new(None),
        })
    }

    // Both hunters see the same triangles and BVHs. Each keeps its own last cast.
    pub(super) fn for_partner(&self) -> Self {
        Self {
            regions: self.regions.clone(),
            last_cast: Cell::new(None),
        }
    }

    pub(super) fn bounds(&self, region: usize) -> (Vec3, Vec3) {
        self.regions[region].bounds
    }

    // Trace the bare neck or the raised clasp once, in chest bind space.
    // The effect, grapple and blade test all use this same mounted point.
    pub(super) fn nape_depth(&self, height: f32, unit: f32) -> f32 {
        let chest = &self.regions[7];
        let origin = Vec3::new(0., height, -0.5) * unit;
        let ray = Vec3::Z * unit;
        chest
            .nearest(origin, ray, &|_| {})
            .map(|(t, _, _)| (0.5 - t + 0.029).clamp(0.078, 0.261))
            .unwrap_or(0.261)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn mixed_bounds(&self, frames: &[Mat4; COUNT], region: usize) -> Option<Bounds> {
        Some(
            self.regions
                .get(region)?
                .mixed
                .as_ref()?
                .posed_bounds(frames),
        )
    }

    pub(super) fn surface(&self, region: usize, from_local: Vec3) -> Option<Vec3> {
        let r = self.regions.get(region)?;
        let delta = r.ray(from_local);
        let hit = r.nearest(from_local, delta, &|_| {})?;
        Some(from_local + delta * hit.0)
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn cast(
        &self,
        frames: &[Mat4; COUNT],
        from: Vec3,
        to: Vec3,
    ) -> Option<(usize, Vec3)> {
        let hit = self.intersect(frames, from, to)?;
        self.remember(hit);
        Some((hit.slot, hit.local))
    }

    // A passing blade must never replace a cable's barycentric attachment.
    pub(super) fn edge(
        &self,
        frames: &[Mat4; COUNT],
        from: Vec3,
        to: Vec3,
    ) -> Option<(usize, Vec3)> {
        let hit = self.intersect(frames, from, to)?;
        Some((hit.slot, frames[hit.slot].transform_point3(hit.local)))
    }
    pub(super) fn remember(&self, hit: Cast) {
        self.last_cast.set(Some(hit));
    }

    // A speculative second shot must not overwrite the live cable's
    // skin weights or its BVH trace until the hunter switches hands.
    pub(super) fn intersect(&self, frames: &[Mat4; COUNT], from: Vec3, to: Vec3) -> Option<Cast> {
        let mut nearest = None;
        let mut limit = 1.;
        for (slot, (region, frame)) in self.regions.iter().zip(frames).enumerate() {
            let inverse = frame.inverse();
            let origin = inverse.transform_point3(from);
            let delta = inverse.transform_vector3(to - from);
            if let Some((t, _, _)) = region.nearest(origin, delta * limit, &|_| {}) {
                limit *= t;
                nearest = Some((slot, origin + delta * limit, None));
            }
            if let Some(tree) = &region.mixed {
                let delta_world = (to - from) * limit;
                let mut hit = None;
                tree.query(frames, from, delta_world, &|_, _| {}, &mut |face| {
                    let world = face.points(frames);
                    if let Some((t, weights)) = intersection(from, delta_world, world) {
                        if hit.is_none_or(|(best, _)| t < best) {
                            hit = Some((t, face.anchor(weights)));
                        }
                    }
                });
                if let Some((t, anchor)) = hit {
                    limit *= t;
                    nearest = Some((slot, origin + delta * limit, Some(anchor)));
                }
            }
        }
        let (slot, local, mixed) = nearest?;
        Some(Cast {
            #[cfg(any(test, target_arch = "wasm32"))]
            frames: *frames,
            slot,
            local,
            mixed,
        })
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn probe(
        &self,
        frames: &[Mat4; COUNT],
        from: Vec3,
        to: Vec3,
    ) -> Option<(usize, Vec3, Trace)> {
        let saved = self.last_cast.get();
        let result = self.cast(frames, from, to).map(|(slot, local)| {
            let frame = frames[slot];
            let inverse = frame.inverse();
            let trace = self.trace(
                slot,
                inverse.transform_point3(from),
                inverse.transform_point3(to),
            );
            (slot, self.contact(frames, slot, local), trace)
        });
        self.last_cast.set(saved);
        result
    }

    pub(super) fn contact(&self, frames: &[Mat4; COUNT], slot: usize, local: Vec3) -> Vec3 {
        if let Some(cast) = self.last_cast.get() {
            if cast.slot == slot && cast.local == local {
                return cast.contact(frames);
            }
        }
        frames[slot].transform_point3(local)
    }

    // Replay the segment through the selected body part in its cast pose.
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(super) fn trace(&self, region: usize, origin: Vec3, end: Vec3) -> Trace {
        let r = &self.regions[region];
        let delta = end - origin;
        let nodes = std::cell::RefCell::new(Vec::new());
        let rigid = r.nearest(origin, delta, &|entry| nodes.borrow_mut().push(entry));
        let (mut first, mut hit, mut candidates) =
            rigid.map_or((f32::INFINITY, None, 0), |(t, tri, n)| (t, Some(tri), n));
        let mut total = r.triangles.len();
        if let (Some(cast), Some(tree)) = (self.last_cast.get(), &r.mixed) {
            if cast.slot == region {
                let frame = cast.frames[region];
                let inverse = frame.inverse();
                total += tree.len();
                tree.query(
                    &cast.frames,
                    frame.transform_point3(origin),
                    frame.transform_vector3(delta),
                    &|b, pass| {
                        nodes
                            .borrow_mut()
                            .push((transform_bounds(b, inverse), pass))
                    },
                    &mut |face| {
                        candidates += 1;
                        let tri = face
                            .points(&cast.frames)
                            .map(|p| inverse.transform_point3(p));
                        if let Some(t) = hit_fraction(origin, delta, tri) {
                            if t < first {
                                first = t;
                                hit = Some(tri);
                            }
                        }
                    },
                );
            }
        }
        Trace {
            nodes: nodes.into_inner(),
            candidates,
            total,
            hit,
        }
    }
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(super) struct Trace {
    pub nodes: Vec<(Bounds, bool)>,
    pub candidates: usize,
    pub total: usize,
    pub hit: Option<Triangle>,
}
impl Region {
    fn new(triangles: Vec<Triangle>, cap: Option<Vec3>, mixed: Vec<MixedFace>) -> Self {
        let entries: Vec<_> = triangles
            .iter()
            .enumerate()
            .map(|(i, tri)| {
                let (min, max) = extents(*tri);
                (i as u32, make_bounds(min, max))
            })
            .collect();
        let bounds = if triangles.is_empty() {
            (Vec3::ZERO, Vec3::ZERO)
        } else {
            extents(triangles.iter().flatten().copied())
        };
        let (min, max) = bounds;
        let mut tree = Bvh::default();
        tree.update(&entries, true);
        let mixed = (!mixed.is_empty()).then(|| MixedTree::new(mixed));
        Self {
            triangles,
            tree,
            interior: cap.unwrap_or((min + max) * 0.5),
            diagonal: (max - min).length(),
            bounds,
            mixed,
        }
    }

    fn ray(&self, origin: Vec3) -> Vec3 {
        let delta = self.interior - origin;
        delta + delta.normalize_or_zero() * self.diagonal
    }

    fn nearest(
        &self,
        origin: Vec3,
        delta: Vec3,
        node: &impl Fn((Bounds, bool)),
    ) -> Option<(f32, Triangle, usize)> {
        if self.triangles.is_empty()
            || !segment_intersects(origin, delta, make_bounds(self.bounds.0, self.bounds.1))
        {
            return None;
        }
        let mut candidates = Vec::new();
        self.tree.query::<false>(
            &|bounds| {
                let passed = segment_intersects(origin, delta, bounds);
                node((bounds, passed));
                passed
            },
            &|_| true,
            &mut candidates,
            &mut 0,
            &mut 0,
        );
        let count = candidates.len();
        candidates
            .into_iter()
            .filter_map(|i| {
                let tri = self.triangles[i as usize];
                hit_fraction(origin, delta, tri).map(|t| (t, tri, count))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

impl MixedFace {
    fn points(&self, frames: &[Mat4; COUNT]) -> Triangle {
        std::array::from_fn(|i| {
            self.vertices[i]
                .iter()
                .map(|inf| frames[inf.slot].transform_point3(inf.point) * inf.weight)
                .sum()
        })
    }
    fn anchor(&self, barycentric: Vec3) -> [Vec4; COUNT] {
        let mut anchor = [Vec4::ZERO; COUNT];
        for (corner, influences) in self.vertices.iter().enumerate() {
            for inf in influences {
                anchor[inf.slot] += inf.point.extend(1.) * (inf.weight * barycentric[corner]);
            }
        }
        anchor
    }
}

impl MixedTree {
    fn new(mut faces: Vec<MixedFace>) -> Self {
        let mut ext = [(Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)); COUNT];
        for inf in faces
            .iter()
            .flat_map(|f| f.vertices.iter().flat_map(|v| v.iter()))
        {
            let (min, max) = &mut ext[inf.slot];
            *min = min.min(inf.point);
            *max = max.max(inf.point);
        }
        let bounds = ext
            .into_iter()
            .enumerate()
            .filter(|(_, (min, _))| min.is_finite())
            .map(|(slot, (min, max))| (slot, make_bounds(min, max)))
            .collect();
        let children = if faces.len() <= 8 {
            MixedChildren::Leaf(faces)
        } else {
            let (min, max) = extents(faces.iter().map(|face| face.center));
            let size = (max - min).to_array();
            let axis = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b])).unwrap();
            let mid = faces.len() / 2;
            faces.select_nth_unstable_by(mid, |a, b| a.center[axis].total_cmp(&b.center[axis]));
            let right = faces.split_off(mid);
            MixedChildren::Branch(Box::new([Self::new(faces), Self::new(right)]))
        };
        Self { bounds, children }
    }

    fn posed_bounds(&self, frames: &[Mat4; COUNT]) -> Bounds {
        let (min, max) = extents(self.bounds.iter().flat_map(|&(slot, b)| {
            let posed = transform_bounds(b, frames[slot]);
            [
                posed.center - posed.half_extent,
                posed.center + posed.half_extent,
            ]
        }));
        make_bounds(min, max)
    }

    fn query(
        &self,
        frames: &[Mat4; COUNT],
        origin: Vec3,
        delta: Vec3,
        node: &impl Fn(Bounds, bool),
        visit: &mut impl FnMut(&MixedFace),
    ) {
        let bounds = self.posed_bounds(frames);
        let passed = segment_intersects(origin, delta, bounds);
        node(bounds, passed);
        if passed {
            match &self.children {
                MixedChildren::Branch(children) => {
                    for child in children.iter() {
                        child.query(frames, origin, delta, node, visit);
                    }
                }
                MixedChildren::Leaf(faces) => faces.iter().for_each(visit),
            }
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    fn len(&self) -> usize {
        match &self.children {
            MixedChildren::Branch(children) => children.iter().map(Self::len).sum(),
            MixedChildren::Leaf(faces) => faces.len(),
        }
    }
}

fn extents(points: impl IntoIterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.into_iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(min, max), p| (min.min(p), max.max(p)),
    )
}

fn make_bounds(min: Vec3, max: Vec3) -> Bounds {
    Bounds {
        center: (min + max) * 0.5,
        half_extent: (max - min) * 0.5 + Vec3::splat(1e-6),
    }
}

fn transform_bounds(b: Bounds, frame: Mat4) -> Bounds {
    Bounds {
        center: frame.transform_point3(b.center),
        half_extent: frame.x_axis.truncate().abs() * b.half_extent.x
            + frame.y_axis.truncate().abs() * b.half_extent.y
            + frame.z_axis.truncate().abs() * b.half_extent.z,
    }
}
fn segment_intersects(origin: Vec3, delta: Vec3, bounds: Bounds) -> bool {
    let min = bounds.center - bounds.half_extent - origin;
    let max = bounds.center + bounds.half_extent - origin;
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    for i in 0..3 {
        if delta[i] == 0. {
            if min[i] > 0. || max[i] < 0. {
                return false;
            }
            continue;
        }
        let a = min[i] / delta[i];
        let b = max[i] / delta[i];
        enter = enter.max(a.min(b));
        exit = exit.min(a.max(b));
        if enter > exit {
            return false;
        }
    }
    true
}

fn hit_fraction(origin: Vec3, delta: Vec3, tri: Triangle) -> Option<f32> {
    intersection(origin, delta, tri).map(|(t, _)| t)
}
fn intersection(origin: Vec3, delta: Vec3, [a, b, c]: Triangle) -> Option<(f32, Vec3)> {
    let ab = b - a;
    let ac = c - a;
    let p = delta.cross(ac);
    let determinant = ab.dot(p);
    if determinant.abs() <= 1e-10 {
        return None;
    }
    let offset = origin - a;
    let u = offset.dot(p) / determinant;
    let q = offset.cross(ab);
    let v = delta.dot(q) / determinant;
    let t = ac.dot(q) / determinant;
    (u >= -1e-6 && v >= -1e-6 && u + v <= 1. + 1e-6 && (0. ..=1.).contains(&t))
        .then_some((t, Vec3::new(1. - u - v, u, v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Mat4, Quat};

    #[test]
    fn attack_armor_cast_uses_the_first_body_surface_and_tracks_mixed_hits() {
        let plane = [Vec3::new(-1., -1., 0.), Vec3::new(1., -1., 0.), Vec3::Y];
        let face = MixedFace {
            center: Vec3::ZERO,
            vertices: plane.map(|point| {
                let influences: Box<[Influence]> = Box::new([
                    Influence {
                        slot: 1,
                        weight: 0.6,
                        point,
                    },
                    Influence {
                        slot: 2,
                        weight: 0.4,
                        point,
                    },
                ]);
                influences
            }),
        };
        let mut armor = Armor {
            regions: std::array::from_fn(|_| Region::new(Vec::new(), None, Vec::new())).into(),
            last_cast: Cell::new(None),
        };
        std::sync::Arc::get_mut(&mut armor.regions).unwrap()[0] =
            Region::new(vec![plane], None, Vec::new());
        std::sync::Arc::get_mut(&mut armor.regions).unwrap()[1] =
            Region::new(Vec::new(), None, vec![face]);
        let mut frames = [Mat4::IDENTITY; COUNT];
        frames[1] = Mat4::from_translation(Vec3::Z);
        frames[2] = Mat4::from_translation(Vec3::Z * 2.);
        let from = Vec3::Z * 3.;
        let to = Vec3::NEG_Z;
        let (slot, local) = armor.cast(&frames, from, to).unwrap();
        assert_eq!(slot, 1);
        assert!(local.abs_diff_eq(Vec3::Z * 0.4, 1e-5));
        let (_, point, trace) = armor.probe(&frames, to, from).unwrap();
        assert!(point.abs_diff_eq(Vec3::ZERO, 1e-5));
        assert!(trace.hit.is_some());
        frames[2] = Mat4::from_translation(Vec3::new(1., 0., 2.));
        assert!(armor
            .contact(&frames, slot, local)
            .abs_diff_eq(Vec3::new(0.4, 0., 1.4), 1e-5));
    }

    #[test]
    fn attack_armor_cast_covers_all_fifteen_boss_joints_and_excludes_weapons() {
        let mut scene = SceneManager::default();
        for asset in [
            "thalassa/warden",
            "thalassa/hunter",
            "thalassa-attacks/warden-staff",
            "thalassa-attacks/hunter-staff",
            "thalassa-attacks/warden-sword",
            "thalassa-attacks/hunter-sword",
        ] {
            let actor = super::super::tests::load(&mut scene, asset);
            let armor = Armor::bind(&scene, actor).unwrap();
            let model = scene.model(actor).unwrap();
            let frames = std::array::from_fn(|slot| {
                Mat4::from_translation(Vec3::X * (slot as f32 * 25.))
                    * model.pose.world_matrices[ARMOR_NODES[slot]]
            });
            assert_eq!(
                armor.regions[LEFT_FIST].triangles.len(),
                armor.regions[RIGHT_FIST].triangles.len(),
                "{asset}"
            );
            for (slot, region) in armor.regions.iter().enumerate() {
                let found = region.triangles.iter().any(|&[a, b, c]| {
                    let center = frames[slot].transform_point3((a + b + c) / 3.);
                    let normal = frames[slot]
                        .transform_vector3((b - a).cross(c - a))
                        .normalize_or_zero();
                    let from = center + normal * 0.02;
                    let to = center - normal * 0.02;
                    armor
                        .cast(&frames, from, to)
                        .is_some_and(|(winner, _)| winner == slot)
                });
                assert!(found, "{asset}: node {}", ARMOR_NODES[slot]);
            }
        }
    }

    #[test]
    fn attack_armor_hits_shoulders_knees_and_thighs_in_joint_space() {
        let mut scene = SceneManager::default();
        for asset in [
            "thalassa/warden",
            "thalassa/hunter",
            "thalassa-attacks/duelist",
        ] {
            let actor = super::super::tests::load(&mut scene, asset);
            let armor = Armor::bind(&scene, actor).unwrap();
            let model = scene.model(actor).unwrap();
            let root = Mat4::from_scale_rotation_translation(
                Vec3::splat(0.2),
                Quat::from_rotation_y(0.8),
                Vec3::new(1.0, -0.5, 2.0),
            );
            for (index, &joint) in ARMOR_NODES[..6].iter().enumerate() {
                let region = &armor.regions[index];
                let local_to_world = root * model.pose.world_matrices[joint];
                let world_to_local = local_to_world.inverse();
                for ray in [
                    Vec3::Z,
                    Vec3::NEG_Z,
                    Vec3::Y,
                    Vec3::NEG_Y,
                    Vec3::X,
                    Vec3::NEG_X,
                ] {
                    let outside = region.interior + ray * (2. * region.diagonal);
                    let world_origin = local_to_world.transform_point3(outside);
                    let origin = world_to_local.transform_point3(world_origin);
                    let hit = armor
                        .surface(index, origin)
                        .unwrap_or_else(|| panic!("{asset}: joint {joint}, ray {ray}"));
                    let trace = armor.trace(index, origin, origin + region.ray(origin));
                    assert!(trace.nodes.iter().any(|(_, passed)| !passed));
                    assert!(trace.candidates > 0 && trace.candidates < trace.total);
                    let t = hit_fraction(origin, region.ray(origin), trace.hit.unwrap()).unwrap();
                    assert!(hit.abs_diff_eq(origin + region.ray(origin) * t, 1e-4));
                    let delta = region.interior - outside - ray * region.diagonal;
                    let closest = region
                        .triangles
                        .iter()
                        .filter_map(|&t| hit_fraction(outside, delta, t))
                        .min_by(f32::total_cmp)
                        .unwrap();
                    assert!(closest < 1.);
                    assert!(hit.abs_diff_eq(outside + delta * closest, 1e-4));
                }
            }
        }
    }
}
