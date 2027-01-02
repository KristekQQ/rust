use crate::{
    attack::{contact, tests::load, Attack, Clip, SceneManager, Weapon},
    gltf_animation::{recompute_world, rest_pose},
    gltf_model::PrimitiveMode,
};
use glam::Vec3;
use serde::Deserialize;

#[derive(Deserialize)]
struct CatalogEntry {
    id: String,
    weapon: String,
    duration: f32,
    clip: Clip,
}

struct Triangle {
    vertices: [Vec3; 3],
    min: Vec3,
    max: Vec3,
    normal: Vec3,
}

impl Triangle {
    fn new(vertices: [Vec3; 3]) -> Self {
        let [a, b, c] = vertices;
        Self {
            vertices,
            min: a.min(b).min(c),
            max: a.max(b).max(c),
            normal: (b - a).cross(c - a).normalize_or_zero(),
        }
    }

    fn crossing_length(&self, other: &Self) -> f32 {
        if !self.min.cmple(other.max).all() || !other.min.cmple(self.max).all() {
            return 0.;
        }
        let line = self.normal.cross(other.normal);
        if line.length_squared() < 1e-8 {
            return 0.;
        }
        let axis = line.normalize();
        let origin = self.vertices[0];

        // The intersection of each triangle with the other plane is an
        // interval on the same line. Only the overlap is a real crossing.
        let interval = |triangle: &Self, plane: &Self| {
            let distances = triangle
                .vertices
                .map(|p| plane.normal.dot(p - plane.vertices[0]));
            if distances.iter().all(|d| *d >= 0.) || distances.iter().all(|d| *d <= 0.) {
                return None;
            }
            let projections = triangle.vertices.map(|p| axis.dot(p - origin));
            let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (distances[i], distances[j]);
                if (a > 0. && b > 0.) || (a < 0. && b < 0.) {
                    continue;
                }
                let t = if a == 0. { 0. } else { a / (a - b) };
                let p = projections[i] + t * (projections[j] - projections[i]);
                min = min.min(p);
                max = max.max(p);
            }
            Some((min, max))
        };
        match (interval(self, other), interval(other, self)) {
            (Some((a, b)), Some((c, d))) => (b.min(d) - a.max(c)).max(0.),
            _ => 0.,
        }
    }
}

// Consecutive triangles on this loft form a short arc. Reject groups
// first so this diagnostic is affordable even in an unoptimized build.
fn arc_bounds(tris: &[Triangle]) -> (Vec3, Vec3) {
    tris.iter().fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(lo, hi), t| (lo.min(t.min), hi.max(t.max)),
    )
}

#[test]
#[ignore = "Intersects the skinned meshes at 90 Hz for leaps and 15 Hz for other attacks"]
fn mukade_skirt_leg_clearance() {
    let mut scene = SceneManager::default();
    let actor = load(&mut scene, "thalassa-attacks/mukade");
    let blade = load(&mut scene, "thalassa-attacks/court-sword");
    let tachi = load(&mut scene, "thalassa-attacks/mukade-tachi");
    let asset = scene.model(actor).unwrap().asset.clone();
    let root = scene.objects()[&actor].transform;
    let mesh = &asset.nodes[0];
    let skin = &asset.skins[mesh.skin.unwrap()];
    let primitive = asset.meshes[mesh.mesh.unwrap()]
        .primitives
        .iter()
        .map(|&i| &asset.primitives[i])
        .find(|p| {
            p.material
                .is_some_and(|i| asset.materials[i].base_color_texture.is_some())
        })
        .unwrap();
    assert_eq!(primitive.mode, PrimitiveMode::Triangles);
    let vertices = &asset.vertices[primitive.vertices.clone()];
    let is_cloth_joint = |node: usize| {
        asset.nodes[node]
            .name
            .as_deref()
            .is_some_and(|name| name.starts_with("Mukade.Hem"))
    };
    let mut skirt = Vec::new();
    let mut legs = Vec::new();
    let mut used = vec![false; vertices.len()];
    for indices in primitive.indices.as_chunks::<3>().0 {
        let triangle = [indices[0], indices[1], indices[2]].map(|i| i as usize);
        let owns = |i: usize, joint: fn(usize) -> bool| {
            vertices[i]
                .influences
                .iter()
                .any(|&(j, w)| w > 0. && joint(skin.joints[j as usize]))
        };
        if triangle.iter().any(|&i| {
            vertices[i]
                .influences
                .iter()
                .any(|&(j, w)| w > 0. && is_cloth_joint(skin.joints[j as usize]))
        }) {
            skirt.push(triangle);
        } else if triangle.iter().all(|&i| {
            // The mapped skin surface from hip to shin. Toes and soles
            // below the ragged hem are independent of this tube.
            let row = vertices[i].uv0[1] * 1408.;
            (587.9..=814.1).contains(&row) && owns(i, |j| matches!(j, 4 | 5 | 10 | 11))
        }) {
            legs.push(triangle);
        } else {
            continue;
        }
        for i in triangle {
            used[i] = true;
        }
    }
    assert!(
        skirt.len() > 500 && legs.len() > 700,
        "Missing Mukade surfaces"
    );
    let used: Vec<_> = used
        .iter()
        .enumerate()
        .filter_map(|(i, &used)| used.then_some(i))
        .collect();
    let mut positions = vec![Vec3::ZERO; vertices.len()];
    let mut pose = rest_pose(&asset).unwrap();
    let mut fabric_faces = Vec::with_capacity(skirt.len());
    let mut leg_faces = Vec::with_capacity(legs.len());
    let mut groups = Vec::new();
    let mut total = 0;
    let mut failures = Vec::new();
    let catalogs = [
        include_str!("../examples/thalassa-attacks/attacks.json"),
        include_str!("../examples/thalassa-attacks/spells.json"),
        include_str!("../examples/thalassa-attacks/swords.json"),
        include_str!("../examples/thalassa-attacks/tachi.json"),
        include_str!("../examples/thalassa-attacks/basic.json"),
    ];
    for entry in catalogs
        .into_iter()
        .flat_map(|data| serde_json::from_str::<Vec<CatalogEntry>>(data).unwrap())
    {
        let (weapon, attachment) = match entry.weapon.as_str() {
            "axe" => (Weapon::DoubleAxe, None),
            "staff" => (Weapon::Staff, None),
            "sword" => (Weapon::Sword, Some(blade)),
            "tachi" => (Weapon::Tachi, Some(tachi)),
            _ => panic!("Unknown weapon {}", entry.weapon),
        };
        let mut attack =
            Attack::bind_with_weapon_model(&scene, actor, weapon, entry.clip, None, attachment)
                .unwrap();
        let motion = attack.secondary.as_mut().unwrap();
        // A trailing ankle can cross a pleat between two 15 Hz samples.
        let hz = if attack.clip.flight.is_some() {
            90.
        } else {
            15.
        };
        let steps = (entry.duration * hz).ceil() as usize;
        for frame in 0..=steps {
            let t = (frame as f32 / hz).min(entry.duration);
            let (base, _) = attack
                .rig
                .pose(attack.clip.at(t), contact(&attack.clip, t), true);
            pose.local_trs
                .copy_from_slice(motion.pose(&base, root, t, false));
            recompute_world(&asset, &mut pose).unwrap();

            for &i in &used {
                let v = &vertices[i];
                let p = Vec3::from(v.position);
                positions[i] = v
                    .influences
                    .iter()
                    .filter(|&&(_, w)| w > 0.)
                    .map(|&(j, w)| pose.skin_matrices[0][j as usize].transform_point3(p) * w)
                    .sum();
            }
            let posed = |indices: &[usize; 3]| Triangle::new(indices.map(|i| positions[i]));
            leg_faces.clear();
            leg_faces.extend(legs.iter().map(posed));
            fabric_faces.clear();
            fabric_faces.extend(skirt.iter().map(posed));
            groups.clear();
            groups.extend(leg_faces.chunks(10).map(arc_bounds));
            let mut pairs = 0;
            let mut longest = 0_f32;
            for batch in fabric_faces.chunks(14) {
                let (lo, hi) = arc_bounds(batch);
                for (j, &(min, max)) in groups.iter().enumerate() {
                    if !lo.cmple(max).all() || !min.cmple(hi).all() {
                        continue;
                    }
                    for fabric in batch {
                        if !fabric.min.cmple(max).all() || !min.cmple(fabric.max).all() {
                            continue;
                        }
                        for leg in &leg_faces[j * 10..((j + 1) * 10).min(leg_faces.len())] {
                            let span = fabric.crossing_length(leg);
                            if span > 0.0005 {
                                pairs += 1;
                                longest = longest.max(span);
                            }
                        }
                    }
                }
            }
            total += 1;
            if pairs > 0 {
                failures.push((longest, pairs, entry.id.clone(), t));
            }
        }
    }
    failures.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    eprintln!(
        "Mukade skirt: {}/{total} crossing poses ({} cloth, {} leg triangles)",
        failures.len(),
        skirt.len(),
        legs.len()
    );
    for (length, pairs, clip, t) in failures.iter().take(12) {
        eprintln!(
            "{clip} at {t:.3}s: {:.1} mm crossing, {pairs} pairs",
            length * 1000.
        );
    }
    assert!(
        failures.is_empty(),
        "Legs crossed the kimono in {} poses",
        failures.len()
    );
}
