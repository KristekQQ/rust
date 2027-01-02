//! Greyhaven. Static BVH leaves are shared by locomotion, hooks and damage.
//! Each untouched block is a single draw primitive. Only impacted houses
//! switch to a damage mask and release six pre-cut, textured sections.
use super::*;
use crate::{
    gltf_model::NodeTrs,
    projectile::{self, Body},
    rim_game::duel::demolition,
    scene::INVALID_ID,
};

const WAVES: usize = 4;
const PARTS: usize = 6;
const STUMPS: usize = 9 + 4 * PARTS;
const ROOT: usize = STUMPS + 12;
const BAYS: usize = 8;
const NODES: usize = ROOT + 1 + PARTS * BAYS;
const FALL_SCENES: usize = 5usize.pow(4); // One base-five digit per plot.
const SLOT: [usize; 4] = [1, 5, 25, 125];

const CHIPS: usize = 8;
const SECTIONS: usize = WAVES * PARTS;
const HIDDEN: Vec3 = Vec3::new(0., -10000., 0.);

#[derive(Deserialize)]
pub(super) struct Binding {
    pub(super) id: u32,
    pub(super) pool: [u32; WAVES],
    pub(super) first: usize,
    pub(super) count: usize,
    pub(super) at: [f32; 3],
}

#[cfg(test)]
#[test]
fn masonry_approach_load_paths() {
    let mut g = Supports::new();
    assert_eq!(g.supported(), 0b111111);
    assert_eq!(g.break_bearing(2), 0b000100);
    assert_eq!(g.supported(), 0b111011);
    assert_eq!(g.break_bearing(3), 0b111000);
    assert_eq!(g.supported(), 0b000011);
    assert_eq!(g.break_bearing(2), 0);
    let a = Supports::cascade([0, 2, 4], 0, 5.);
    let b = Supports::cascade([1, 3, 5], 0, 5.);
    assert!(a[0] < a[1] && a[1] < a[2] && a[2] < a[3] && a[2] < a[4] && a[4] < a[5]);
    for i in 0..PARTS {
        assert_eq!(a[i], b[i ^ 1]);
    }
}

struct Parcel {
    id: u32,
    pool: [u32; WAVES],
    origin: Vec3,
    scale: Vec3,
    mask: usize,
}
// Two bays on each tier. A cut severs the local bearing and the lateral
// tie first. The remaining bearing can carry its neighbour until it fails.
// Plan just the six release times on impact, never walk a graph per frame.
#[derive(Clone, Copy)]
struct Supports {
    below: [u8; PARTS],
    anchored: u8,
    ties: u8,
}
impl Supports {
    fn new() -> Self {
        Self {
            below: [0, 0, 0b11, 0b11, 0b1100, 0b1100],
            anchored: 0b11,
            ties: 0b111,
        }
    }
    fn supported(self) -> u8 {
        let mut held = self.anchored;
        for tier in 0..3 {
            let pair = 3 << (tier * 2);
            for j in [tier * 2, tier * 2 + 1] {
                if self.below[j] & held != 0 {
                    held |= 1 << j;
                }
            }
            if self.ties & (1 << tier) != 0 && held & pair != 0 {
                held |= pair;
            }
        }
        held
    }
    fn break_bearing(&mut self, node: usize) -> u8 {
        let before = self.supported();
        self.anchored &= !(1 << node);
        self.ties &= !(1 << (node / 2));
        self.below[node] = 0;
        before & !self.supported()
    }
    fn cascade(near: [usize; 3], tier: usize, speed: f32) -> [f32; PARTS] {
        let mut graph = Self::new();
        let mut release = [0.; PARTS];
        let step = (0.267 - speed * 0.012).clamp(0.13, 0.224);
        for side in 0..2 {
            let j = near[tier] ^ side;
            let lost = graph.break_bearing(j);
            for (i, t) in release.iter_mut().enumerate() {
                if lost & (1 << i) != 0 {
                    // The roof and ceiling take a moment to peel off a
                    // failing beam. The ridge opposite the strike stays last.
                    let layer = i / 2;
                    let lag = if layer > tier {
                        (layer - tier) as f32 * 0.071
                            + if i == near[layer] { 0. } else { step * 0.83 }
                    } else {
                        0.
                    };
                    *t = side as f32 * step + lag;
                }
            }
        }
        release
    }
}

type Slope = (Vec3, f32);
fn elevation((normal, d): Slope, p: Vec3) -> f32 {
    (d - normal.dot(flat(p))) / normal.y
}
fn crest_y(planes: [Slope; 2], p: Vec3) -> f32 {
    elevation(planes[0], p).min(elevation(planes[1], p))
}

struct House {
    parcel: usize,
    corner: usize,
    leaves: Vec<usize>,
    grazed: bool,
    struck: u64,
    half: [Vec3; PARTS],
    course: std::sync::Arc<Course>,
    heap: Box3,
    cap: Slope,
    wreck: [[Slope; 2]; 2],
}
#[derive(Clone, Copy)]
struct Contact {
    path: Segment,
    bounds: Box3,
    radius: f32,
    damage: u32,
}
struct Fall {
    dangerous: [Option<Contact>; PARTS],
    id: u32,
    age: f32,
    victims: u8,
    struck: u64,
    // If a supporting wall goes during settlement, retain its current
    // upstairs pose. Unlanded sections keep their original trajectories.
    carried: Option<Box<[NodeTrs]>>,
    pose: [NodeTrs; NODES],
    house: usize,
    shards: [Shard; PARTS],
    terrace: bool,
    upper: bool,
}
struct Shard {
    body: Body,
    half: Vec3,
    spin: Vec3,
    rotation: Quat,
    release: f32,
    landed: Option<Landing>,
    moving: bool,
    slide_until: f32,
}
/// The clip is a pose library, shared by every placement of a house plan.
/// 0 = built, 1 = rubble, 2 = rubble on a surviving storefront. Each island
/// has one influence and three rigid poses. No vertex data changes at runtime.
struct Course {
    centres: [Vec3; PARTS],
    half: [Vec3; PARTS],
    bays: Vec<Bay>,
}
struct Bay {
    node: usize,
    source: Vec3,
    target: [(Vec3, Quat); 2],
}
impl Course {
    fn read(asset: &crate::gltf_model::ModelAsset, corner: usize) -> Result<Self, String> {
        use crate::gltf_model::AnimationProperty;
        let clip = asset
            .animations
            .get(corner)
            .ok_or("Missing masonry poses")?;
        let mut bays = Vec::with_capacity(PARTS * BAYS);
        let mut pivots = [None; BAYS * PARTS];
        for pair in clip.channels.as_chunks::<2>().0 {
            let (p, r) = (&pair[0], &pair[1]);
            if p.node != r.node
                || !(ROOT + 1..NODES).contains(&p.node)
                || !matches!(p.property, AnimationProperty::Translation)
                || !matches!(r.property, AnimationProperty::Rotation)
                || p.values.len() != 9
                || r.values.len() != 12
            {
                return Err("Invalid masonry pose pair".into());
            }
            let at = |i: usize| Vec3::from_slice(&p.values[3 * i..3 * i + 3]);
            let pose = |i: usize| {
                (
                    at(i),
                    Quat::from_slice(&r.values[4 * i..4 * i + 4]).normalize(),
                )
            };
            let source = at(0);
            let target = [pose(1), pose(2)];
            if !source.is_finite()
                || target.iter().any(|(t, r)| !t.is_finite() || !r.is_finite())
                || pivots[p.node - ROOT - 1].replace(source).is_some()
            {
                return Err("Invalid rigid masonry key".into());
            }
            bays.push(Bay {
                node: p.node,
                source,
                target,
            });
        }
        let mut centres = [Vec3::ZERO; PARTS];
        let mut half = centres;
        for (j, &node) in asset.scenes[FALL_SCENES + corner].nodes[..PARTS]
            .iter()
            .enumerate()
        {
            let mesh = asset.nodes[node].mesh.ok_or("Missing wall panels")?;
            if asset.nodes[node].skin != Some(j)
                || asset.skins[j].joints.len() != BAYS
                || asset.skins[j]
                    .joints
                    .iter()
                    .enumerate()
                    .any(|(i, &n)| n != ROOT + 1 + j * BAYS + i)
            {
                return Err("Invalid wall palette".into());
            }
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for &part in &asset.meshes[mesh].primitives {
                for v in &asset.vertices[asset.primitives[part].vertices.clone()] {
                    let pivot =
                        pivots[j * BAYS + v.joints[0] as usize].ok_or("Missing bay pivot")?;
                    let p = pivot + Vec3::from_array(v.position);
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            if !lo.cmplt(hi).all() {
                return Err("Empty masonry course".into());
            }
            centres[j] = (lo + hi) * 0.5;
            half[j] = (hi - lo) * 0.5;
        }
        Ok(Self {
            centres,
            half,
            bays,
        })
    }
}
struct Landing {
    at: f32,
    // Momentary velocity after bearing loss, in authored space.
    drift: Vec3,
    duration: f32,
}
impl Fall {
    /// Poses are evaluated once, in block space. Both eyes see exactly
    /// the same geometry. Each pose has a constant unit scale, including
    /// on the final tick when the static draw replaces the active rig.
    fn articulate(&mut self, house: &House, parcel: &Parcel) -> (bool, Option<Vec3>) {
        let mut complete = true;
        let mut street_hit = None;
        let course = &house.course;
        let (origin, scale) = (parcel.origin, parcel.scale);
        let deck = self.upper;
        for bay in &course.bays {
            let slot = bay.node - ROOT - 1;
            let part = slot / BAYS;
            let j = if self.terrace && part >= 4 {
                part - 2
            } else {
                part
            };
            let shard = &self.shards[j];
            let key = &mut self.pose[bay.node];
            let (end, finish) = bay.target[usize::from(deck)];
            let (start, spin, t, time, drift) = if !shard.moving {
                if part < 2 {
                    continue;
                }
                let Some(old) = &self.carried else { continue };
                let start = old[slot];
                (
                    start.translation,
                    start.rotation,
                    self.age - 0.09 - 0.035 * (part - 2) as f32,
                    0.88,
                    Vec3::ZERO,
                )
            } else {
                let center = (shard.body.position - origin) / scale;
                let p = center + shard.rotation * (bay.source - course.centres[j]);
                let Some(hit) = &shard.landed else {
                    complete = false;
                    key.translation = p;
                    key.rotation = shard.rotation;
                    continue;
                };
                (
                    p,
                    shard.rotation,
                    self.age - hit.at,
                    hit.duration,
                    hit.drift,
                )
            };
            // Release the low broken sill before the lintel. Retain the
            // tangential kick, pivot around a low edge and plant it under
            // gravity. There is no animated scale, even at retirement.
            let delay = ((slot * 7 + part * 3) % 11) as f32 * 0.006
                + if !slot.is_multiple_of(2) { 0.036 } else { 0. };
            // The authored bays that land outside the footprint have
            // identical ground and deck targets. They drop all the way to
            // the pavement, not to the severed floor underneath the ridge.
            let outside = (2..4).contains(&part) && bay.target[0].0 == bay.target[1].0;
            let drop = start.y - end.y;
            let street = outside && drop > 1.;
            let duration = if street {
                let gravity = 10.8 * scale.x * 4.;
                time.max((2. * drop * scale.y / gravity).sqrt().min(1.11))
            } else {
                time
            };
            let u = ((t - delay) / duration).clamp(0., 1.);
            if u >= 1. || (start == end && spin == finish) {
                key.translation = end;
                key.rotation = finish;
                continue;
            }
            complete = false;
            if street && u >= 0.84 && t - delay - H < duration * 0.84 {
                street_hit = Some(origin + end * scale);
            }
            let turn = smooth((u * (1.08 + 0.14 * ((slot * 17) % 7) as f32 / 6.)).min(1.));
            let roll = spin.slerp(finish, turn);
            let bias = (((slot * 17 + 3) % 13) as f32 - 6.) / 6.;
            let arc = 4. * u * (1. - u);
            let rot = Quat::from_rotation_y(arc * bias * 0.17) * roll;
            let hinge = Vec3::NEG_Y * course.half[j].y.min(2.4) * 0.52;
            let sway = spin * hinge * (1. - turn) + finish * hinge * turn - rot * hinge;
            let rim = flat(bay.source - course.centres[j]).normalize_or_zero();
            let spill = rim * arc * (0.6 + bias * 0.54);
            let travel = if street {
                1. - (1. - u).powi(3)
            } else {
                smooth(u)
            };
            let mut p = start.lerp(end, travel) + sway + spill + drift * u * (1. - u) * (1. - u);
            // The final few centimetres are a short inelastic rebound.
            if drop > 0. {
                let v = (u / 0.84).min(1.);
                let bounce = ((u - 0.84) / 0.16).clamp(0., 1.);
                let descent = if street { v * v } else { v * (0.66 + 0.34 * v) };
                p.y = start.y - drop * descent + drop.min(4.) * 0.092 * 4. * bounce * (1. - bounce);
            }
            key.translation = p;
            key.rotation = rot;
        }
        (complete, street_hit)
    }
}
// One shared low-poly cloud per impact slot. Space the lobes in depth
// and keep the volume small: no camera-facing planes or full-view fog.
fn mortar_mesh(scene: &mut SceneManager) -> Option<u32> {
    let mut positions = Vec::new();
    let mut triangles = Vec::new();
    let mut colors = Vec::new();
    for i in 0..25 {
        let t = i as f32;
        let (s, c) = (2.4 * t).sin_cos();
        let r = (t / 25.).powf(0.78);
        let size = (0.52 - 0.32 * r) * (1. + 0.27 * (t * 3.7).sin());
        let mid = Vec3::new(s * r, 0.21 * (t * 4.2).cos(), c * r);
        let base = positions.len() as u32 / 3;
        let rotation = Quat::from_rotation_x(2.37 * t) * Quat::from_rotation_z(t * 1.41);
        // Rounded lobes with soft overlapping silhouettes, a single draw.
        for v in [Vec3::Y, -Vec3::Y] {
            positions.extend((mid + rotation * v * size).to_array());
        }
        for j in 0..10 {
            let (s, c) = (j as f32 * std::f32::consts::TAU / 10.).sin_cos();
            let v = Vec3::new(c * 0.9, if j % 2 == 0 { 0.44 } else { -0.44 }, s * 0.9);
            positions.extend((mid + rotation * v * size).to_array());
            let a = base + 2 + j;
            let b = base + 2 + (j + 1) % 10;
            let c = base + 2 + (j + 2) % 10;
            if j % 2 == 0 {
                triangles.extend([base, c, a, a, c, b]);
            } else {
                triangles.extend([base + 1, a, c, a, b, c]);
            }
            colors.extend([0.40, 0.32, 0.26, 0.36, 0.29, 0.23]);
        }
    }
    scene
        .register_mesh_variants(&positions, &triangles, &colors, true)
        .ok()
}
struct Spray {
    cloud: u32,
    plume: f32,
    start: Vec3,
    velocity: [Vec3; CHIPS],
    age: f32,
    ids: [u32; CHIPS],
    live: u8,
}
// A second hit may catch a tumbling section or scatter loose masonry.
// Both queries are bounded by the current attack, not the number of ruins.
#[derive(Clone, Copy)]
enum Rehit {
    Edge(Segment, f32, Vec3),
    Wave(Volume, f32),
}
impl Rehit {
    fn bounds(self) -> Box3 {
        match self {
            Self::Edge(path, r, _) => Box3::segment(path, r),
            Self::Wave(area, k) => {
                let Box3(lo, hi) = area.bounds();
                Box3(lo * k, hi * k)
            }
        }
    }
    fn contact(self, center: Vec3, half: Vec3, rotation: Quat) -> Option<(Vec3, Vec3)> {
        let local = |p: Vec3| rotation.conjugate() * (p - center);
        match self {
            Self::Wave(area, k) => {
                let Box3(a, b) = area.bounds();
                let origin = (a + b) * 0.5 * k;
                let p = center + rotation * local(origin).clamp(-half, half);
                area.contains(p / k)
                    .then(|| (p, flat(p - origin).normalize_or(Vec3::Z)))
            }
            Self::Edge((a, b), radius, dir) => {
                let start = local(a);
                let delta = local(b) - start;
                let (mut enter, mut exit) = (0f32, 1f32);
                for i in 0..3 {
                    let r = half[i] + radius;
                    if delta[i].abs() < 1e-6 {
                        if start[i].abs() > r {
                            return None;
                        }
                    } else {
                        let t = (-r - start[i]) / delta[i];
                        let u = (r - start[i]) / delta[i];
                        enter = enter.max(t.min(u));
                        exit = exit.min(t.max(u));
                        if enter > exit {
                            return None;
                        }
                    }
                }
                Some((a.lerp(b, enter), dir))
            }
        }
    }
}

// A blade shears the severed side along its sweep, preserving the load
// below it for a few ticks. Keep the plane orientation independent of swing sign.
fn shear(edge: Vec3, impulse: Vec3, offset: Vec3, floor: usize) -> (Vec3, Vec3, f32) {
    let motion = impulse.normalize_or(Vec3::Z);
    let mut normal = edge.cross(motion).normalize_or(Vec3::Y);
    let major = if normal.y.abs() > 0.55 {
        1
    } else if normal.x.abs() > normal.z.abs() {
        0
    } else {
        2
    };
    if normal[major] < 0. {
        normal = -normal;
    }
    let signed = normal.dot(offset);
    let cut_side = signed >= 0.;
    let reach = (offset.length() * 0.008).min(0.052);
    let lag = reach + if cut_side { 0. } else { 0.094 };
    let slide = if cut_side { 0.77 } else { 0.21 };
    let weight = if floor == 2 { 0.83 } else { 1. };
    let velocity = impulse * slide * weight + Vec3::Y * 0.28 + normal * signed.signum() * 0.25;
    let spin = Vec3::Y.cross(motion) * 0.54 + motion.cross(offset).clamp_length_max(1.) * 0.52;
    (velocity, spin, lag)
}

pub(super) struct District {
    parcels: Vec<Parcel>,
    houses: Vec<House>,
    owners: Vec<Option<usize>>,

    scale: f32,
    last_tip: Option<Vec3>,
    blade_active: bool,
    pub(super) blade_cut: Option<Vec3>,
    swing: u64,
    falls: Vec<Fall>,
    bodies: Vec<Body>,
    order: Vec<usize>,
    pairs: Vec<(usize, usize)>,
    chip_mesh: u32,
    dust_mesh: Option<u32>,
    sprays: [Spray; WAVES],
    next_spray: usize,
    pub(super) destroyed: u32,
}
impl District {
    pub(super) fn bind(
        scene: &mut SceneManager,
        world: &World,
        data: Vec<Binding>,
        scale: f32,
    ) -> Result<Option<Box<Self>>, String> {
        if data.is_empty() {
            return Ok(None);
        }
        let bounds: Vec<_> = world.static_bounds().collect();
        let mut owners = vec![None; bounds.len()];

        // Only five GLBs back the whole district. Measure each local mesh once.
        let mut local_bounds = std::collections::HashMap::new();
        let mut courses = std::collections::HashMap::new();
        let mut parcels: Vec<Parcel> = Vec::with_capacity(data.len());
        let mut houses = Vec::with_capacity(data.len() * 4);
        for Binding {
            id,
            pool,
            first,
            count,
            at: [x, sy, z],
        } in data
        {
            let end = first.saturating_add(count);
            let model = scene.model(id).ok_or("Missing house model")?;
            if count == 0
                || end > bounds.len()
                || parcels.iter().any(|p| p.id == id)
                || !Vec3::new(x, sy, z).is_finite()
                || sy <= 0.
                || owners[first..end].iter().any(Option::is_some)
                || pool.iter().enumerate().any(|(i, &rig)| {
                    rig == id
                        || pool[..i].contains(&rig)
                        || scene
                            .model(rig)
                            .is_none_or(|m| !std::sync::Arc::ptr_eq(&model.asset, &m.asset))
                })
                || model.asset.scenes.len() != FALL_SCENES + 12
                || model.asset.nodes.len() != NODES
                || model.asset.skins.len() != PARTS
            {
                return Err("Invalid city fracture layout or overlapping hull ranges".into());
            }
            // Every ground-level wall starts a house, followed by its sloping
            // roof and optional chimney. Verify spatial correspondence at load.
            let mut corners = 0;
            for leaf in first..end {
                let b = bounds[leaf];
                if b.min_y == 0. {
                    let corner = usize::from(b.min_x + b.max_x > 2. * x)
                        + 2 * usize::from(b.min_z + b.max_z > 2. * z);
                    if corners & (1 << corner) != 0
                        || model.asset.scenes[FALL_SCENES + corner].nodes.len() != PARTS + 1
                    {
                        return Err("Invalid house corner".into());
                    }
                    corners |= 1 << corner;
                    // Mesh pivots are at their local AABB centres. Cache the
                    // scaled half extents at map load, never scan a mesh mid-hit.
                    let asset = &model.asset;
                    let scale3 = Vec3::new(scale * 0.25, sy, scale * 0.25);
                    let mut measure = |node: usize| -> Result<Box3, String> {
                        let mesh = asset.nodes[node].mesh.ok_or("Missing destruction mesh")?;
                        let key = (std::sync::Arc::as_ptr(asset), mesh);
                        let Box3(min, max) = *local_bounds.entry(key).or_insert_with(|| {
                            let mut lo = Vec3::splat(f32::INFINITY);
                            let mut hi = -lo;
                            for &part in &asset.meshes[mesh].primitives {
                                for v in &asset.vertices[asset.primitives[part].vertices.clone()] {
                                    let p = Vec3::from_array(v.position);
                                    lo = lo.min(p);
                                    hi = hi.max(p);
                                }
                            }
                            Box3(lo, hi)
                        });
                        if !min.is_finite() || !max.is_finite() || !min.cmplt(max).all() {
                            return Err("Empty house section".into());
                        }
                        Ok(Box3(min * scale3, max * scale3))
                    };
                    let key = (std::sync::Arc::as_ptr(asset), corner);
                    let course = match courses.entry(key) {
                        std::collections::hash_map::Entry::Vacant(e) => {
                            e.insert(std::sync::Arc::new(Course::read(asset, corner)?))
                        }
                        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    }
                    .clone();
                    let half = course.half.map(|h| h * scale3);
                    let Box3(lo, hi) = measure(2 + 2 * corner)?;
                    let origin = Vec3::new(x, 0., z);
                    let heap = Box3(flat(lo + origin), hi + origin);
                    // Read the oblique exterior deck directly from the baked
                    // shell. Transform its normal with the inverse scale.
                    let shell = asset.nodes[STUMPS + 4 + corner]
                        .mesh
                        .ok_or("Missing lower storey")?;
                    let deck = asset.meshes[shell]
                        .primitives
                        .iter()
                        .flat_map(|&part| &asset.vertices[asset.primitives[part].vertices.clone()])
                        .filter(|v| v.normal[1].abs() > 0.72)
                        .max_by(|a, b| a.position[1].total_cmp(&b.position[1]))
                        .ok_or("Missing severed wall cap")?;
                    let n = (Vec3::from_array(deck.normal) / scale3).normalize()
                        * deck.normal[1].signum();
                    let cap = (n, n.dot(origin + Vec3::from_array(deck.position) * scale3));
                    // The two broad top faces come first in the bake. Use their
                    // geometry directly, so the hook plane follows parcel stretch.
                    let slopes = |node: usize| -> Result<[Slope; 2], String> {
                        let mesh = asset.nodes[node].mesh.ok_or("Missing wreck")?;
                        let first = asset.meshes[mesh]
                            .primitives
                            .first()
                            .ok_or("Missing wreck surface")?;
                        let vertices = &asset.vertices[asset.primitives[*first].vertices.clone()];
                        let mut out = [(Vec3::Y, 0.); 2];
                        for (dst, base) in out.iter_mut().zip([0, 4]) {
                            let quad = vertices.get(base..base + 4).ok_or("Missing wreck slope")?;
                            let [a, b, c] = std::array::from_fn(|i| {
                                origin + scale3 * Vec3::from_array(quad[i].position)
                            });
                            let n = (b - a).cross(c - a).normalize_or_zero();
                            if n.y.abs() < 0.3 {
                                return Err("Invalid wreck slope".into());
                            }
                            let up = n * n.y.signum();
                            *dst = (up, up.dot(a));
                        }
                        Ok(out)
                    };
                    let wreck = [slopes(2 + 2 * corner)?, slopes(STUMPS + corner)?];
                    houses.push(House {
                        parcel: parcels.len(),
                        corner,
                        leaves: Vec::with_capacity(3),
                        grazed: false,
                        struck: 0,
                        heap,
                        course,
                        wreck,
                        cap,
                        half,
                    });
                }
                if corners == 0 {
                    return Err("City roof without foundation".into());
                }
                owners[leaf] = Some(houses.len() - 1);
                houses.last_mut().unwrap().leaves.push(leaf);
            }
            if corners != 15 {
                return Err("Incomplete city parcel".into());
            }
            parcels.push(Parcel {
                id,
                pool,
                origin: Vec3::new(x, 0., z),
                scale: Vec3::new(scale * 0.25, sy, scale * 0.25),
                mask: 0,
            });
        }
        let chip_mesh = demolition::brick_mesh(scene).ok_or("Brick mesh registration failed")?;
        let dust_mesh = mortar_mesh(scene);
        let sprays = std::array::from_fn(|_| Spray {
            cloud: dust_mesh.map_or(INVALID_ID, |m| demolition::instance(scene, m)),
            plume: 0.,
            start: Vec3::ZERO,
            velocity: [Vec3::ZERO; CHIPS],
            age: 2.,
            live: 0,
            ids: std::array::from_fn(|_| demolition::instance(scene, chip_mesh)),
        });
        Ok(Some(Box::new(Self {
            parcels,
            houses,
            owners,

            scale,
            last_tip: None,
            blade_active: false,
            blade_cut: None,
            swing: 1,
            falls: Vec::with_capacity(WAVES),
            bodies: Vec::with_capacity(SECTIONS),
            order: Vec::with_capacity(SECTIONS),
            pairs: Vec::with_capacity(SECTIONS * (SECTIONS - 1) / 2),
            chip_mesh,
            dust_mesh,
            sprays,
            next_spray: 0,
            destroyed: 0,
        })))
    }
    fn restore(&mut self, scene: &mut SceneManager) {
        for fall in self.falls.drain(..) {
            scene.set_object_position(fall.id, HIDDEN);
        }
        self.bodies.clear();
        for parcel in self.parcels.iter_mut().filter(|p| p.mask != 0) {
            let _ = scene.select_model_scene(parcel.id, 0);
            parcel.mask = 0;
        }
        for spray in &mut self.sprays {
            if spray.live != 0 {
                for id in spray.ids {
                    scene.set_object_position(id, HIDDEN);
                }
            }
            if spray.cloud != INVALID_ID {
                scene.set_object_position(spray.cloud, HIDDEN);
            }
            spray.plume = 0.;
            spray.age = 2.;
            spray.live = 0;
        }
        self.destroyed = 0;
        self.last_tip = None;
        self.blade_active = false;
        self.blade_cut = None;
    }
    pub(super) fn reset(&mut self, scene: &mut SceneManager, world: &mut World) {
        for h in &mut self.houses {
            let state = self.parcels[h.parcel].mask / SLOT[h.corner] % 5;
            for _ in 0..match state {
                1 | 2 => 2,
                3 => 1,
                _ => 0,
            } {
                world.uncap_wall(h.leaves[0]);
            }
            if state != 0 {
                world.enable_hulls(&h.leaves);
            }
            h.grazed = false;
            h.struck = 0;
        }
        self.restore(scene);
    }
    pub(super) fn clear(&mut self, scene: &mut SceneManager) {
        self.restore(scene);
        for s in &self.sprays {
            if s.cloud != INVALID_ID {
                scene.remove_object(s.cloud);
            }
            for id in s.ids {
                scene.remove_object(id);
            }
        }
        scene.remove_mesh_variants(self.chip_mesh);
        if let Some(mesh) = self.dust_mesh {
            scene.remove_mesh_variants(mesh);
        }
    }
    fn spray(&mut self, point: Vec3, dir: Vec3) {
        self.scatter(point, dir, 0.57);
    }
    fn scatter(&mut self, point: Vec3, dir: Vec3, plume: f32) {
        let s = &mut self.sprays[self.next_spray];
        self.next_spray = (self.next_spray + 1) % WAVES;
        s.age = 0.;
        s.start = point;
        s.plume = plume;
        s.live = u8::MAX;
        for (i, v) in s.velocity.iter_mut().enumerate() {
            let (sin, cos) = (2.4 * i as f32 + point.x).sin_cos();
            *v = (dir * 3.4 + Vec3::new(sin * 3., 1.4 + (i % 4) as f32, cos * 3.)) * self.scale;
        }
    }
    fn deposit(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        house: usize,
        upper: bool,
        tracked: Option<&mut Player>,
    ) {
        let h = &self.houses[house];
        let parcel = &mut self.parcels[h.parcel];
        let slot = SLOT[h.corner];
        // Never rebuild a lost deck when a second swing takes the base
        // while the first half of the building is still in flight.
        let old = parcel.mask / slot % 5;
        if old != if upper { 3 } else { 4 } {
            return;
        }
        let mask = parcel.mask - if upper { slot } else { 3 * slot };
        if scene.select_model_scene(parcel.id, mask).is_err() {
            return;
        }
        parcel.mask = mask;
        let base = h.leaves[0];
        if upper {
            world.uncap_wall(base);
        }
        for (n, d) in h.wreck[usize::from(upper)] {
            world.cap_wall(base, n, d);
        }
        world.enable_hulls(&[base]);
        if !upper {
            world.set_step_over(base);
        }
        // Exposed deck anchors, including travelling XR tips, may now lie
        // inside masonry. Retain the two unchanged exterior wall faces.
        if let Some(player) = tracked {
            player.clear_new_hull(world, base, self.scale);
            for hand in 0..2 {
                if player
                    .scenery_tip(hand)
                    .is_some_and(|p| world.buried_in_hull(base, p))
                {
                    player.release_hook(hand, None);
                }
            }
        }
    }
    fn retire(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        i: usize,
        tracked: Option<&mut Player>,
    ) {
        let fall = self.falls.swap_remove(i);
        self.deposit(scene, world, fall.house, fall.upper, tracked);
        scene.set_object_position(fall.id, HIDDEN);
    }
    #[allow(clippy::too_many_arguments)]
    fn fracture(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        leaf: usize,
        point: Vec3,
        impulse: Vec3,
        blade: Option<(Vec3, Vec3)>,
        mut tracked: Option<&mut Player>,
    ) -> bool {
        let Some(index) = self.owners[leaf] else {
            return false;
        };
        let h = &mut self.houses[index];
        let parcel = &mut self.parcels[h.parcel];
        let slot = SLOT[h.corner];
        let old = parcel.mask / slot % 5;
        if old == 4 || old != 0 && blade.is_some() && self.swing == h.struck {
            return false;
        }
        let (n, d) = h.cap;
        let high = old == 0 && blade.is_some() && n.dot(point) > d - 0.09 * self.scale;
        if old == 1 {
            // Grounded masonry can shed more pieces. Its stable core and
            // any live hooks on it survive a follow-up impact.
            if h.struck != self.swing {
                h.struck = self.swing;
                self.spray(point, impulse.normalize_or(Vec3::Y));
            }
            return false;
        }
        let state = if high { 3 } else { 4 };
        let mask = parcel.mask - old * slot + state * slot;
        if scene.select_model_scene(parcel.id, mask).is_err() {
            return false;
        }
        parcel.mask = mask;
        if let Some(player) = tracked.as_deref_mut() {
            for hand in 0..2 {
                if player.scenery_tip(hand).is_some_and(|p| {
                    world.point_on_hulls(p, &h.leaves) && (!high || n.dot(p) > d + 0.01)
                }) {
                    player.release_hook(hand, None);
                }
            }
        }
        if high {
            world.disable_hulls(&h.leaves[1..]);
            world.cap_wall(h.leaves[0], n, d);
        } else {
            for _ in 0..match old {
                1 | 2 => 2,
                3 => 1,
                _ => 0,
            } {
                world.uncap_wall(h.leaves[0]);
            }
            world.disable_hulls(&h.leaves);
        }
        if old == 0 {
            self.destroyed += 1;
        }
        let layer = if high {
            4
        } else if old >= 2 {
            8
        } else {
            0
        };
        let (origin, scale, corner) = (parcel.origin, parcel.scale, h.corner);
        let pool = parcel.pool;
        h.struck = self.swing;
        let half = h.half;
        let h_center = (h.heap.0 + h.heap.1) * 0.5;
        let ledge = if high {
            // Break the facing pier in the sweep direction. The load bears
            // against the deck, so only a short slip precedes buckling.
            let (_, wall) = blade.unwrap();
            let outward = flat(wall).normalize_or(Vec3::X);
            let axis = (flat(impulse).normalize_or(outward) + outward * 0.52).normalize_or(outward);
            let slope = axis - Vec3::Y * (n.dot(axis) / n.y);
            Some(slope * (impulse.length() * 0.43 + 0.65).clamp(2.6, 3.8))
        } else {
            None
        };
        let dir = impulse.normalize_or(Vec3::Z);
        self.spray(point, dir);
        // Merge a second strike into the occupied slot BEFORE applying
        // pool pressure. Never retire one half of a still-visible house.
        let interrupted = if old == 3 {
            self.falls
                .iter()
                .position(|f| f.house == index)
                .map(|i| self.falls.swap_remove(i))
        } else {
            None
        };
        if self.falls.len() == WAVES {
            let oldest = self
                .falls
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.age.total_cmp(&b.1.age))
                .unwrap()
                .0;
            self.retire(scene, world, oldest, tracked.as_deref_mut());
        }
        let Some(id) = interrupted.as_ref().map(|f| f.id).or_else(|| {
            pool.into_iter()
                .find(|&id| !self.falls.iter().any(|f| f.id == id))
        }) else {
            self.deposit(scene, world, index, high, tracked);
            return true;
        };
        if scene
            .select_model_scene(id, FALL_SCENES + corner + if high { 4 } else { 0 })
            .is_err()
        {
            scene.set_object_position(id, HIDDEN);
            self.deposit(scene, world, index, high, tracked);
            return true;
        }
        scene.set_object_position(id, Vec3::ZERO);
        let model = scene.model(id).unwrap();
        let mut pose: [NodeTrs; NODES] = model.pose.local_trs.as_slice().try_into().unwrap();
        let parts = &model.asset.scenes[FALL_SCENES + corner].nodes;
        pose[ROOT] = NodeTrs {
            translation: origin,
            rotation: Quat::IDENTITY,
            scale,
        };
        let course = &self.houses[index].course;
        let terrace = model.asset.nodes[parts[4]]
            .name
            .as_deref()
            .is_some_and(|s| s.starts_with("terrace-"));
        let k = self.scale;
        let near_bay = std::array::from_fn(|i| {
            let dist = |j: usize| (origin + course.centres[j] * scale).distance_squared(point);
            2 * i + usize::from(dist(2 * i + 1) < dist(2 * i))
        });
        let cascade = Supports::cascade(near_bay, usize::from(high), impulse.length());
        let mut shards = std::array::from_fn(|j| {
            let node = parts[j];
            let position = origin + course.centres[j] * scale;
            let offset = (position - point) / k;
            let gap = (offset.abs() - half[j] / k).max(Vec3::ZERO).length();
            let near = 1. / (1. + gap * 0.8);
            let away = flat(offset).normalize_or_zero();
            let side = if j % 2 == 0 { -1. } else { 1. };
            let floor = j / 2;
            // The struck section yields first. The remote side hesitates and
            // the ridge rolls in after losing support. No launch of the block.
            let far = j != near_bay[floor];
            let mut release = cascade[j] + (gap * 0.014).min(0.065);
            let lift = [0.58, 0.24, -0.22][floor] * near;
            let carry = [0.77, 0.71, 0.38][floor];
            let mut velocity = (impulse * (0.14 + 0.60 * near) + away * (0.38 + 0.76 * near))
                * carry
                + Vec3::Y * lift;
            let lever = flat(dir).cross(Vec3::Y);
            let mut spin = (dir.cross(offset) * 0.4
                + lever * (0.6 + 0.46 * near)
                + Vec3::new(side * 0.65, side * 0.29, -side * 0.74))
            .clamp_length_max([2.35, 1.52, 1.08][floor]);
            let mut slide_until = 0.;
            if let Some(slide) = ledge {
                let into = flat((h_center - position) / k).normalize_or_zero();
                let drift = if far { 0.19 } else { 0.66 };
                velocity = slide * drift + into * 0.26;
                let tip = if far { into } else { slide.normalize_or_zero() };
                spin = Vec3::Y.cross(tip) * (if floor == 2 { 1.05 } else { 1.49 })
                    + Vec3::Y * side * 0.22;
                slide_until = release
                    + if floor == 2 {
                        0.045
                    } else if far {
                        0.124
                    } else {
                        0.175
                    };
            } else if let Some((edge, _)) = blade {
                let (push, roll, lag) = shear(edge, impulse, offset, floor);
                velocity = push;
                spin = roll;
                release += lag * 0.46;
            }
            Shard {
                slide_until,
                moving: !(terrace && j >= 4)
                    && match layer {
                        4 => j >= 2,
                        8 => j < 2,
                        _ => true,
                    },
                half: half[j],
                spin,
                rotation: Quat::IDENTITY,
                release,
                landed: None,
                body: Body {
                    id: node as u32,
                    family: id as u64 + 1,
                    position,
                    velocity: velocity * k,
                    gravity: if j >= 4 { 13.1 * k } else { 10.8 * k },
                    bounce: 0.11,
                    radius: half[j].min_element().clamp(0.19 * k, 0.65 * k),
                },
            }
        });
        let carried = if let Some(previous) = interrupted {
            for (j, mut s) in previous.shards.into_iter().enumerate().skip(2) {
                if s.moving && s.landed.is_none() {
                    s.release = (s.release - previous.age).max(0.);
                    s.slide_until = (s.slide_until - previous.age).max(0.);
                    if s.slide_until == 0. {
                        s.body.gravity = 10.8 * k;
                    }
                    shards[j] = s;
                }
            }
            Some(previous.pose[ROOT + 1..].into())
        } else if old == 2 {
            for bay in &course.bays {
                let (p, r) = bay.target[1];
                pose[bay.node].translation = p;
                pose[bay.node].rotation = r;
            }
            Some(pose[ROOT + 1..].into())
        } else {
            None
        };
        let mut fall = Fall {
            dangerous: [None; PARTS],
            id,
            age: 0.,
            victims: 0,
            struck: self.swing,
            carried,
            pose,
            house: index,
            terrace,
            upper: high,
            shards,
        };
        fall.articulate(
            &self.houses[index],
            &self.parcels[self.houses[index].parcel],
        );
        scene.pose_model(id, &fall.pose);
        self.falls.push(fall);
        true
    }
    pub(super) fn tick(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        mut tracked: Option<&mut Player>,
    ) {
        let k = self.scale;
        for s in &mut self.sprays {
            if s.live == 0 && s.plume == 0. {
                continue;
            }
            s.age += H;
            if s.plume > 0. {
                let t = s.age / 0.85;
                if t >= 1. || s.cloud == INVALID_ID {
                    if s.cloud != INVALID_ID {
                        scene.set_object_position(s.cloud, HIDDEN);
                    }
                    s.plume = 0.;
                } else {
                    let spread = k * s.plume * (0.26 + 1.59 * (1. - (1. - t).powi(3)));
                    let drift = flat(s.velocity[0] + s.velocity[4]) * 0.14 * t;
                    let rise = Vec3::Y * (0.86 * t * k * s.plume) + drift;
                    scene.set_object_transform(
                        s.cloud,
                        s.start + rise,
                        Vec3::Y * (s.start.x * 1.6 + t * 0.36),
                        Vec3::new(spread, spread * 0.72, spread),
                    );
                    let alpha = 0.105 * smooth(t * 7.) * (1. - smooth(t));
                    scene.set_opacity(s.cloud, alpha, 8., 0., -1.);
                }
            }
            for (i, &id) in s.ids.iter().enumerate() {
                if s.live & (1 << i) == 0 {
                    continue;
                }
                if id == INVALID_ID {
                    s.live &= !(1 << i);
                    continue;
                }
                let age = s.age;
                let p = s.start + s.velocity[i] * age - Vec3::Y * (7.8 * k * age * age);
                if p.y <= 0. || age >= 1.5 {
                    scene.set_object_position(id, HIDDEN);
                    s.live &= !(1 << i);
                    continue;
                }
                let size = (0.058 + 0.031 * (i % 4) as f32) * k;
                scene.set_object_transform(
                    id,
                    p,
                    Vec3::new(8., i as f32, 6.) * age,
                    Vec3::new(1.7, 0.7, 1.) * size,
                );
            }
        }
        if self.falls.is_empty() {
            return;
        }
        // A compact list keeps sleeping/grounded pieces out of the solver.
        // Simulate once per fixed update and share the poses between eyes.
        self.bodies.clear();
        for f in &mut self.falls {
            f.age += H;
            f.dangerous.fill(None);
            for s in &mut f.shards {
                if s.moving && f.age >= s.release && s.landed.is_none() {
                    if s.slide_until > 0. {
                        if f.age < s.slide_until {
                            s.body.gravity = 0.;
                        } else {
                            s.slide_until = 0.;
                            s.body.gravity = 5.7 * k;
                            s.body.velocity *= 0.34;
                        }
                    }
                    self.bodies.push(s.body);
                }
            }
        }
        projectile::simulate(&mut self.bodies, &mut self.order, &mut self.pairs, H);
        let mut active = self.bodies.drain(..);
        let mut dust = [None; WAVES];
        let mut sleeping = [false; WAVES];
        for (idx, (f, burst)) in self.falls.iter_mut().zip(&mut dust).enumerate() {
            let house = &self.houses[f.house];
            let on_deck = f.upper
                && matches!(
                    self.parcels[house.parcel].mask / SLOT[house.corner] % 5,
                    2 | 3
                );

            for (j, s) in f.shards.iter_mut().enumerate() {
                if !s.moving || f.age < s.release {
                    continue;
                }
                if s.landed.is_some() {
                    continue;
                }
                let mut b = active.next().unwrap();
                let prev = s.body.position;
                let travel = b.position - prev;
                if let Some((leaf, hit)) = world.static_sweep(prev, travel, b.radius, b.radius) {
                    let speed = b.velocity.dot(hit.normal);
                    if speed < 0. && self.owners[leaf] != Some(f.house) {
                        // Preserve the tangential displacement even at t=0.
                        // Otherwise a resting contact pins the whole section.
                        let contact = prev + travel * (hit.fraction - 0.002).max(0.);
                        let left = travel * (1. - hit.fraction);
                        b.position = contact + left - hit.normal * left.dot(hit.normal);
                        b.velocity -= hit.normal * (speed * 1.12);
                        s.spin *= 0.62;
                    }
                }
                let path = (prev, b.position);
                let r = b.radius;
                if f.age >= 0.085
                    && b.velocity.length_squared() > 9. * k * k
                    && travel.length_squared() > 1e-10
                {
                    f.dangerous[j] = Some(Contact {
                        path,
                        bounds: Box3::segment(path, r),
                        radius: r,
                        damage: (b.velocity.length() * 1.9 / k).round().clamp(6., 22.) as u32,
                    });
                }

                if s.slide_until > 0. {
                    s.body = b;
                    continue;
                }
                s.rotation = (Quat::from_scaled_axis(s.spin * H) * s.rotation).normalize();
                // Rotated support reaches the street before the sphere proxy
                // for a long wall does. Never shrink a roof while airborne.
                let down = s.rotation.conjugate() * -Vec3::Y;
                let roof = j >= 4;
                // The eave carries the load. A chimney above the pivot must
                // not make the entire roof behave like a spherical boulder.
                let mut foot = -Vec3::Y * s.half.y;
                let axis = if down.x.abs() * s.half.x > down.z.abs() * s.half.z {
                    0
                } else {
                    2
                };
                foot[axis] = s.half[axis] * down[axis].signum();
                let support = foot.dot(down);
                let over_plot = b.position.x >= house.heap.0.x
                    && b.position.x <= house.heap.1.x
                    && b.position.z >= house.heap.0.z
                    && b.position.z <= house.heap.1.z;
                let bed = if on_deck && over_plot {
                    elevation(house.cap, b.position).max(0.)
                } else {
                    0.
                };
                // Break up a course as soon as its leading edge reaches
                // the bed of masonry. Roof panels are supported by the
                // collapsing storeys; they never fall through those walls.
                let ridge = if over_plot {
                    crest_y(house.wreck[usize::from(on_deck)], b.position).max(bed)
                } else {
                    bed
                };
                let level = if roof {
                    ridge
                } else if j >= 2 && !on_deck {
                    bed + (ridge - bed) * 0.58
                } else {
                    bed
                };
                let contact = level
                    + if roof {
                        support.max(r)
                    } else {
                        s.half.y * 0.83
                    };
                if (b.position.y <= contact && b.velocity.y <= 0.)
                    || (b.position.y <= r + 0.001 * k && s.body.velocity.y < 0.)
                    || f.age - s.release > 2.25
                {
                    let start = s.rotation;
                    let point = b.position + start * foot;
                    let motion = flat(b.velocity) / self.parcels[house.parcel].scale;
                    s.landed = Some(Landing {
                        at: f.age,
                        drift: (motion * 0.33).clamp_length_max(5.5),
                        duration: if roof {
                            0.42
                        } else if j < 2 {
                            0.51
                        } else {
                            0.52
                        },
                    });
                    if burst.is_none() && (s.body.velocity.y < -1.15 * k || on_deck) {
                        *burst = Some((
                            flat(point)
                                + flat(point - b.position).normalize_or_zero() * (0.24 * k)
                                + Vec3::Y * (level + 0.31 * k),
                            (flat(point - b.position).normalize_or_zero() * 0.43
                                + flat(b.velocity).normalize_or_zero() * 0.36),
                        ));
                    }
                }
                s.body = b;
            }
            let (done, touch) = f.articulate(house, &self.parcels[house.parcel]);
            sleeping[idx] = done;
            if let Some(p) = touch {
                *burst = Some((
                    p,
                    flat(p - (house.heap.0 + house.heap.1) * 0.5).normalize_or_zero() * 0.72,
                ));
            }
            scene.pose_model(f.id, &f.pose);
        }
        debug_assert_eq!(active.len(), 0);
        drop(active);
        for (point, dir) in dust.into_iter().flatten() {
            self.scatter(point, dir, 1.1);
        }
        for i in (0..self.falls.len()).rev() {
            if sleeping[i] {
                #[cfg(test)]
                {
                    let f = &self.falls[i];
                    for bay in &self.houses[f.house].course.bays {
                        if f.upper && bay.node <= ROOT + 2 * BAYS {
                            continue;
                        }
                        let (t, r) = bay.target[usize::from(f.upper)];
                        let a = f.pose[bay.node];
                        assert_eq!((a.translation, a.rotation, a.scale), (t, r, Vec3::ONE));
                    }
                }
                self.retire(scene, world, i, tracked.as_deref_mut());
            }
        }
    }

    /// Test a swept core against the hunter's moving body. A single building
    /// can injure each hunter once. Standing behind intact cover blocks it.
    pub(super) fn hazard(
        &mut self,
        world: &World,
        bit: u8,
        torso: Segment,
        radius: f32,
        rig: Option<&Fighter>,
    ) -> u32 {
        if self.falls.is_empty() {
            return 0;
        }
        let bounds = Box3::segment(torso, if rig.is_some() { 0.6 } else { radius });
        let mut damage = 0;
        for f in &mut self.falls {
            if f.victims & bit != 0 {
                continue;
            }
            for c in f.dangerous.iter().flatten() {
                if !c.bounds.intersects(bounds) {
                    continue;
                }
                let contact = match rig {
                    Some(actor) => actor.hurt_body().contact(c.path, c.radius),
                    None => segment_gap(c.path, torso) <= radius + c.radius,
                };
                if !contact || world.cast(c.path.1, closest(c.path.1, torso)).is_some() {
                    continue;
                }
                f.victims |= bit;
                damage = damage.max(c.damage);
                break;
            }
        }
        damage
    }
    #[cfg(test)]
    pub(super) fn test_contacts(&mut self, scene: &mut SceneManager, world: &mut World) {
        // The first unsupported bay varies by approach. Sample the first
        // live sweep in the opening half second, including a delayed roof.
        for _ in 0..45 {
            self.tick(scene, world, None);
            if self
                .falls
                .iter()
                .any(|f| f.dangerous.iter().any(Option::is_some))
            {
                break;
            }
        }
        let core = self
            .falls
            .iter()
            .flat_map(|f| f.dangerous.iter().flatten())
            .next()
            .copied()
            .unwrap();
        let p = core.path.1;
        let torso = (p - Vec3::Y * 0.1, p + Vec3::Y * 0.1);
        assert_eq!(
            self.hazard(
                world,
                1,
                (p + Vec3::X * 30., p + Vec3::X * 30. + Vec3::Y),
                0.05,
                None
            ),
            0
        );
        for bit in [1, 2, 4, 8] {
            let hit = self.hazard(world, bit, torso, 0.05, None);
            assert!((6..=22).contains(&hit));
            assert_eq!(self.hazard(world, bit, torso, 0.05, None), 0);
        }
        // An edge touching one moving section gives it one extra impulse,
        // never one impulse on each 90 Hz pose in the same strike.
        let f = &self.falls[0];
        let h = &self.houses[f.house];
        let expected = self.parcels[h.parcel].scale;
        assert_eq!(f.pose[ROOT].scale, expected);
        assert!(f.pose[ROOT + 1..]
            .iter()
            .all(|node| node.scale == Vec3::ONE));
        let j = f
            .shards
            .iter()
            .position(|s| s.moving && s.landed.is_none())
            .unwrap();
        let body = f.shards[j].body;
        let edge = Rehit::Edge(
            (body.position - Vec3::X * 0.02, body.position),
            0.01,
            Vec3::X,
        );
        let cursor = self.next_spray;
        self.rehit(edge);
        assert_eq!(self.next_spray, cursor);
        self.swing += 1;
        self.rehit(edge);
        let velocity = self.falls[0].shards[j].body.velocity;
        assert_ne!(velocity, body.velocity);
        self.rehit(edge);
        assert_eq!(self.falls[0].shards[j].body.velocity, velocity);
        assert_eq!(self.next_spray, (cursor + 1) % WAVES);
    }
    #[cfg(test)]
    pub(super) fn test_settled(&mut self, scene: &mut SceneManager, world: &mut World) {
        assert!(self.falls.is_empty() && self.bodies.is_empty());
        for p in &self.parcels {
            let model = scene.model(p.id).unwrap();
            assert!(model.pose.active_nodes.iter().all(|&node| node < 9));
            if p.mask == 0 {
                assert_eq!(model.pose.active_nodes, vec![0]);
            }
            for &id in &p.pool {
                assert_eq!(scene.objects()[&id].transform.position, HIDDEN);
            }
        }
        let h = self
            .houses
            .iter()
            .find(|h| !(self.parcels[h.parcel].mask / SLOT[h.corner]).is_multiple_of(5))
            .unwrap();
        let Box3(lo, hi) = h.heap;
        let p = (lo + hi) * 0.5;
        let y = crest_y(h.wreck[0], p);
        let hit = world.cast(p.with_y(4.), p.with_y(-0.2)).unwrap();
        assert!(
            (hit.point.y - y).abs() < 0.002 && hit.point.y > 0.25,
            "missing grapple surface {hit:?} vs {y}"
        );
        let cursor = self.next_spray;
        let leaf = h.leaves[0];
        let from = p.with_y(0.);
        let to = from + Vec3::Z * 0.4;
        assert_eq!(
            world.slide_static(from, to, 1., |_, _, _| panic!(
                "giant must step over the settled pile"
            )),
            to
        );
        self.swing += 1;
        for _ in 0..2 {
            assert!(!self.fracture(
                scene,
                world,
                leaf,
                hit.point,
                Vec3::X * 4.,
                Some((Vec3::X, hit.normal)),
                None
            ));
        }
        assert_eq!(self.next_spray, (cursor + 1) % WAVES);
        assert_eq!(
            world.cast(p.with_y(4.), p.with_y(-0.2)).unwrap().point,
            hit.point
        );
        assert_eq!(self.destroyed, 1);
        assert!(self.falls.is_empty());
        for _ in 0..150 {
            self.tick(scene, world, None);
        }
        assert!(self.sprays.iter().all(|s| s.live == 0
            && s.plume == 0.
            && s.cloud != INVALID_ID
            && scene.objects()[&s.cloud].transform.position == HIDDEN));
    }
    #[cfg(test)]
    pub(super) fn test_high_cut(&mut self, scene: &mut SceneManager, world: &mut World) {
        let start = Vec3::new(0., 3.25, 7.);
        let across = Vec3::X * 7.;
        let (leaf, hit) = world.static_sweep(start, across, 0., 0.).unwrap();
        let lower = Vec3::new(0., 0.65, 7.);
        let low = world.cast(lower, lower + across).unwrap().point;
        let edge = Some((Vec3::X, hit.normal));
        for sign in [-1., 1.] {
            let mut player = Player::new(start);
            player.hooks = [Some(hit.point), Some(low)];
            player.set_winch(0, Some(7.));
            player.set_winch(1, Some(7.));
            let push = Vec3::Z * sign * 5.;
            assert!(self.fracture(scene, world, leaf, hit.point, push, edge, Some(&mut player)));
            assert_eq!(player.hooks, [None, Some(low)]);
            assert!(world.cast(start, start + across).is_none());
            assert_eq!(world.cast(lower, lower + across).unwrap().point, low);
            let f = &self.falls[0];
            assert_eq!(
                f.shards.iter().filter(|s| s.moving).count(),
                if f.terrace { 2 } else { 4 }
            );
            let picked = if f.shards[2].release < f.shards[3].release {
                2
            } else {
                3
            };
            let old = f.shards[picked].body.position;
            assert!(f.shards[picked ^ 1].release > f.shards[picked].release + 0.06);
            let h = &self.houses[f.house];
            let f_index = f.house;
            let (parcel, slot) = (h.parcel, SLOT[h.corner]);
            assert_eq!(self.parcels[parcel].mask / slot % 5, 3);
            let (n, d) = self.houses[f.house].cap;
            let deck = world.cast(start + across, lower + across).unwrap();
            assert!((n.dot(deck.point) - d).abs() < 0.001);
            for _ in 0..10 {
                self.tick(scene, world, None);
            }
            assert!((self.falls[0].shards[picked].body.position.z - old.z) * sign > 0.10);
            assert!(!self.fracture(scene, world, leaf, low, push, edge, None));
            player.swing_course = true;
            player.hooks[0] = Some(deck.point);
            player.set_winch(0, Some(3.));
            for _ in 0..310 {
                self.tick(scene, world, Some(&mut player));
            }
            assert_eq!(player.hooks, [None, Some(low)]);
            assert_eq!(player.returning[0], Some(deck.point));
            assert!(self.falls.is_empty());
            assert_eq!(self.parcels[parcel].mask / slot % 5, 2);
            let p = deck.point;
            let peak = world.cast(p.with_y(6.), p.with_y(0.)).unwrap();
            assert!(
                peak.point.y > p.y
                    && (peak.point.y - crest_y(self.houses[f_index].wreck[1], p)).abs() < 0.001
            );
            if sign > 0. {
                self.swing += 1;
                assert!(self.fracture(scene, world, leaf, low, push, edge, None));
                assert_eq!(self.falls[0].shards.iter().filter(|s| s.moving).count(), 2);
                assert!(world.cast(lower, lower + across).is_none());
                assert_eq!(self.destroyed, 1);
            }
            self.reset(scene, world);
            assert_eq!(world.cast(start, start + across).unwrap().point, hit.point);
        }
        // A follow-up can kick a loose bay AND carry on through the
        // storefront. An old landing must never recreate that storefront.
        self.swing += 1;
        let push = Vec3::Z * 5.;
        assert!(self.fracture(scene, world, leaf, hit.point, push, edge, None));
        for _ in 0..12 {
            self.tick(scene, world, None);
        }
        self.swing += 1;
        let pos = self.falls[0].shards[2].body.position;
        self.rehit(Rehit::Edge((pos - Vec3::X * 0.1, pos), 0.01, Vec3::Z));
        assert_eq!(self.falls[0].struck, self.swing);
        assert!(self.fracture(scene, world, leaf, low, push, edge, None));
        assert_eq!(self.falls.len(), 1);
        assert!(self.falls[0].carried.is_some());
        for _ in 0..310 {
            self.tick(scene, world, None);
        }
        let h = &self.houses[self.owners[leaf].unwrap()];
        assert_eq!(self.parcels[h.parcel].mask / SLOT[h.corner] % 5, 1);
        assert!(world.cast(start, start + across).is_none());
        assert_eq!(self.destroyed, 1);
        self.reset(scene, world);
    }
    #[cfg(test)]
    pub(super) fn test_saturated_followup(&mut self, scene: &mut SceneManager, world: &mut World) {
        // Hit the oldest slot at full occupancy, halfway through the
        // upstairs fold. Neither its roof nor any other lot may be evicted.
        let mut cuts = Vec::new();
        for (i, h) in self.houses.iter().take(WAVES).enumerate() {
            let v =
                self.parcels[h.parcel].origin + self.parcels[h.parcel].scale * h.course.centres[2];
            let y = elevation(h.cap, v);
            cuts.push((i, h.leaves[0], v.with_y(y + 0.12), v.with_y(y * 0.32)));
        }
        let edge = Some((Vec3::X, Vec3::Z));
        let kick = Vec3::Z * 5.;
        for &(_, leaf, high, _) in &cuts {
            self.swing += 1;
            assert!(self.fracture(scene, world, leaf, high, kick, edge, None));
            self.tick(scene, world, None);
        }
        for _ in 0..31 {
            self.tick(scene, world, None);
        }
        let (_, leaf, _, low) = cuts[0];
        let f = &self.falls[0];
        let previous = f.pose;
        let slot = f.id;
        assert!(f.shards.iter().any(|s| s.landed.is_some()));
        let mut used: Vec<_> = self.falls.iter().map(|f| f.id).collect();
        used.sort();
        self.swing += 1;
        assert!(self.fracture(scene, world, leaf, low, kick, edge, None));
        let mut now: Vec<_> = self.falls.iter().map(|f| f.id).collect();
        now.sort();
        assert_eq!(used, now);
        let fresh = self.falls.iter().find(|f| f.id == slot).unwrap();
        assert!(!fresh.upper);
        for bay in &self.houses[0].course.bays {
            if bay.node <= ROOT + 2 * BAYS {
                continue;
            }
            let a = previous[bay.node];
            let b = fresh.pose[bay.node];
            assert!(a.translation.distance(b.translation) < 0.0001);
            assert!(a.rotation.dot(b.rotation).abs() > 0.99999);
        }
        for _ in 0..295 {
            for f in &self.falls {
                for bay in &self.houses[f.house].course.bays {
                    let k = f.pose[bay.node];
                    assert_eq!(k.scale, Vec3::ONE);
                    assert!(k.translation.is_finite() && k.rotation.is_normalized());
                }
            }
            self.tick(scene, world, None);
        }
        assert!(self.falls.is_empty());
        for &(i, _, _, _) in &cuts {
            let h = &self.houses[i];
            assert_eq!(
                self.parcels[h.parcel].mask / SLOT[h.corner] % 5,
                if i == 0 { 1 } else { 2 }
            );
        }
        self.reset(scene, world);
    }
    fn rehit(&mut self, hit: Rehit) {
        if self.destroyed == 0 {
            return;
        }
        let k = self.scale;
        let area = hit.bounds();
        let mut bursts = [None; WAVES];
        let mut n = 0;
        for f in &mut self.falls {
            if f.struck == self.swing {
                continue;
            }
            for s in &mut f.shards {
                if !s.moving || s.landed.is_some() {
                    continue;
                }
                let p = s.body.position;
                let extent = Vec3::splat(s.half.length());
                if !area.intersects(Box3(p - extent, p + extent)) {
                    continue;
                }
                let rot = s.rotation;
                if let Some((point, dir)) = hit.contact(s.body.position, s.half, rot) {
                    let kick = (dir + Vec3::Y * 0.52).normalize_or(Vec3::Y);
                    s.release = f.age;
                    s.slide_until = 0.;
                    s.body.gravity = 10.8 * k;
                    s.body.velocity =
                        (s.body.velocity * 0.55 + kick * 4.6 * k).clamp_length_max(9. * k);
                    s.spin =
                        (s.spin + (point - s.body.position).cross(kick) / k).clamp_length_max(2.6);
                    f.struck = self.swing;
                    bursts[n] = Some((point, dir));
                    n += 1;
                    break;
                }
            }
        }
        for (p, d) in bursts.into_iter().flatten() {
            self.spray(p, d);
        }
    }

    pub(super) fn strike(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        b: &Boss,
        g: &Anatomy,
        mut tracked: Option<&mut Player>,
    ) {
        // Preserve the last wind-up pose as well. A cut can begin on the
        // first active tick, when the blade axis is not its travel direction.
        let previous = if b.phase == Phase::Strike {
            self.last_tip.replace(g.blade.1 * self.scale)
        } else {
            self.last_tip = None;
            None
        };
        let was_active = std::mem::take(&mut self.blade_active);
        if b.phase == Phase::Stomp && (0. ..H).contains(&(b.time - 0.77)) {
            self.swing += 1;
            self.impact(scene, world, b.stomp(), tracked);
        } else if b.phase == Phase::Strike {
            let action = &b.actions[b.index];
            let mut active = false;
            for (i, s) in action.pose.clip.strikes.iter().enumerate() {
                if i == 0 && action.id == "parry" {
                    continue;
                }
                let blade = contact_kind(s.kind) && (s.start..=s.end).contains(&b.time);
                if (blade && !active && !was_active)
                    || (!contact_kind(s.kind) && (0. ..H).contains(&(b.time - s.at)))
                {
                    self.swing += 1;
                }
                active |= blade;
                if let Some(area) = b.area(i, false) {
                    self.impact(scene, world, area, tracked.as_deref_mut());
                }
            }
            if !active {
                return;
            }
            let hilt = g.blade.0 * self.scale;
            let tip = g.blade.1 * self.scale;
            self.blade_active = true;
            let r = blade_radius(action.pose.rig.weapon) * self.scale;
            let dir = (tip - previous.unwrap_or(hilt)).normalize_or(Vec3::Z);
            // Clip each trace to its own first obstruction. A floor contact
            // on the shaft must not mask a wall crossed by the moving tip.
            let mut contact = None;
            for start in [Some(hilt), previous].into_iter().flatten() {
                let obstacle = world.static_sweep(start, tip - start, r, r);
                let end = obstacle.map_or(tip, |(_, h)| start.lerp(tip, h.fraction.clamp(0., 1.)));
                self.rehit(Rehit::Edge((start, end), r, dir));
                if let Some((leaf, hit)) = obstacle {
                    if let Some(index) = self.owners[leaf] {
                        contact.get_or_insert((leaf, index, hit));
                    }
                }
            }
            if let Some((leaf, index, hit)) = contact {
                let velocity = (tip - previous.unwrap_or(hilt)) / (H * self.scale);
                let point = hit.point - hit.normal * r;
                let dir = velocity.normalize_or(-hit.normal);
                let speed = (-velocity.dot(hit.normal)).max(0.);
                // A light tip brush chips the plaster without deleting its hook.
                // A fast edge normal or a deep drive through the wall breaks it.
                if (previous.is_some() && speed > 5.2)
                    || (point - tip).dot(hit.normal) > 0.42 * self.scale
                {
                    let blade = matches!(action.pose.rig.weapon, Weapon::Tachi | Weapon::Sword)
                        .then_some((tip - hilt, hit.normal));
                    if self.fracture(
                        scene,
                        world,
                        leaf,
                        point,
                        dir * (3.4 + 0.12 * speed.min(32.)),
                        blade,
                        tracked,
                    ) && blade.is_some()
                    {
                        self.blade_cut = Some(point);
                    }
                } else if !self.houses[index].grazed {
                    self.houses[index].grazed = true;
                    self.spray(point, hit.normal);
                }
            }
        }
    }

    fn impact(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        area: Volume,
        mut tracked: Option<&mut Player>,
    ) {
        let Box3(min, max) = area.bounds();
        let k = self.scale;
        self.rehit(Rehit::Wave(area, k));
        // Nearby wall faces only. The wave's true footprint rejects corners
        // inside its broad-phase box but outside its expanding disk.
        let mut contacts = [None; 4];
        let mut count = 0;
        world.static_candidates(min * k, max * k, |leaf, lo, hi| {
            if count == contacts.len() || self.owners[leaf].is_none() {
                return;
            }
            let center = (min + max) * 0.5;
            let p = (center * k).clamp(lo, hi) / k;
            if area.contains(p)
                && world.point_on_hulls(p * k, &[leaf])
                && !contacts
                    .iter()
                    .flatten()
                    .any(|&(other, _, _)| self.owners[other] == self.owners[leaf])
            {
                contacts[count] = Some((leaf, p * k, p - center));
                count += 1;
            }
        });
        for (leaf, point, dir) in contacts.into_iter().flatten() {
            self.fracture(
                scene,
                world,
                leaf,
                point,
                flat(dir).normalize_or(Vec3::Z) * 5.2 + Vec3::Y * 1.5,
                None,
                tracked.as_deref_mut(),
            );
        }
    }
}

pub(super) fn advance(
    scene: &mut SceneManager,
    world: &mut World,
    district: Option<&mut District>,
    from: Vec3,
    to: Vec3,
    scale: f32,
    mut tracked: Option<&mut Player>,
) -> Vec3 {
    let mut district = district;
    world.slide_static(from * scale, to * scale, scale, |w, leaf, point| {
        district.as_deref_mut().is_some_and(|city| {
            city.fracture(
                scene,
                w,
                leaf,
                point,
                (to - from).normalize_or(Vec3::Z) * (2.7 + ((to - from).length() / H).min(4.)),
                None,
                tracked.as_deref_mut(),
            )
        })
    }) / scale
}

// Regenerate only with THALASSA_BAKE=1. The city baker can reuse this closed,
// capped template across all wall dimensions, without runtime mesh uploads.
#[cfg(test)]
#[test]
fn masonry_approach_cut_template() {
    use crate::cutting::CutMesh;
    // Independent templates can be cut in parallel on the asset builder.
    // Join in plan order so the GLB bake is byte-identical across runs.
    let jobs = [
        (0.41f32, 0.27f32),
        (-0.49, 0.23),
        (0.37, -0.43),
        (-0.33, -0.31),
    ]
    .map(|(dy, dz)| {
        std::thread::spawn(move || {
            let positions = (0..8)
                .map(|i| {
                    let axis = |bit| if i & bit != 0 { 1. } else { -1. };
                    Vec3::new(axis(1), axis(2), axis(4))
                })
                .collect();
            let house = CutMesh::new(
                positions,
                &[
                    0, 3, 1, 0, 2, 3, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4,
                    6, 0, 6, 2, 1, 3, 7, 1, 7, 5,
                ],
                Vec3::ONE,
            )
            .unwrap();
            // x/y/z planes in normalized house space. Preserve the signed
            // equations as well as closed solids so trim uses the same seams.
            let planes = [
                [dy * 0.49, 1., -dz * 0.36, 0.13],
                [1., -dy * 0.55, -dz, 0.08],
                [dy * 0.83, dz * 0.51, 1., -0.07],
            ];
            let split = |solid: &CutMesh, [x, y, z, w]: [f32; 4]| {
                let n = Vec3::new(x, y, z);
                let center = -w * n / n.length_squared();
                let u = n.normalize().any_orthonormal_vector() * 4.;
                let v = n.normalize().cross(u);
                let mut pieces = solid
                    .slice(center - u - v, center + u - v, 2. * v, Vec3::X)
                    .unwrap()
                    .unwrap()
                    .pieces;
                assert_eq!(pieces.len(), 2);
                for part in &pieces {
                    part.validate().unwrap();
                }
                let volume: f64 = pieces.iter().map(|p| p.volume()).sum();
                assert!((volume - solid.volume()).abs() < 1e-4);
                pieces.sort_by_key(|piece| piece.positions.iter().any(|p| n.dot(*p) + w > 1e-4));
                pieces
            };
            let mut pieces = Vec::new();
            for (layer, floor) in split(&house, planes[0]).iter().enumerate() {
                for part in split(floor, planes[layer + 1]) {
                    let triangles: Vec<_> = part
                        .triangles
                        .into_iter()
                        .map(|face| face.indices.map(|i| part.positions[i as usize].to_array()))
                        .collect();
                    pieces.push(triangles);
                }
            }
            serde_json::json!({"planes":planes,"pieces":pieces})
        })
    });
    let plans = jobs.map(|job| job.join().unwrap());
    let file = "examples/thalassa-attacks/city-fracture.json";
    let recipe = serde_json::to_string(&plans).unwrap();
    if std::env::var("THALASSA_BAKE").as_deref() == Ok("1") {
        std::fs::write(file, &recipe).unwrap();
    }
    assert_eq!(std::fs::read_to_string(file).unwrap(), recipe);
}
