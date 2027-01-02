//! Native placement for the courtyard baked by examples/thalassa-attacks/stage.mjs.

use super::{import, unlit, Course, Vec3, DUEL_SCALE as SCALE, HIDDEN};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f32::consts::{PI, TAU};
use webgpu_wasm::{render_appearance, scene::SceneManager};

#[cfg(feature = "thalassa-mukade")]
pub(super) const BOSS_FILE: &str = "mukade.glb";
#[cfg(not(feature = "thalassa-mukade"))]
pub(super) const BOSS_FILE: &str = "porcelain.glb";
const SUN: [f32; 3] = [-20., 26., 15.];
const FLOOR_RADIUS: f32 = 16.08;
const ARCADES: [[f32; 7]; 8] = [
    // Angle, radius, half-width, pier heights, surviving arch on each side.
    [0.09, 22.8, 2.22, 4.65, 6.05, 0.40, 0.11],
    [0.85, 23.2, 2.05, 7.30, 4.72, 0.89, 0.52],
    [1.73, 21.8, 2.48, 4.21, 7.08, 0.27, 0.99],
    [2.18, 22.7, 2.16, 5.55, 6.68, 1.00, 1.00],
    [3.32, 24.7, 2.23, 3.00, 5.49, 0.00, 0.56],
    [4.00, 22.8, 2.67, 7.34, 4.39, 1.00, 0.82],
    [4.83, 24.8, 2.26, 5.26, 6.55, 0.31, 0.75],
    [5.51, 22.2, 2.56, 6.67, 4.20, 1.00, 1.00],
];

pub(super) fn course() -> Course {
    let (shapes, swing_targets) = if super::PORCELAIN_CITY {
        (Value::Null, Vec::new()) // install_city replaces the geometry in the encounter recipe.
    } else {
        courtyard_geometry()
    };
    Course {
        city_blocks: Vec::new(),
        #[cfg(not(feature = "thalassa-mukade"))]
        street_grid: None,
        approach_warden: None,
        training_spawn: Some([-1.6, 0., 28.]),
        approach_spawn: [-1.6, 0., 15.],
        swing_targets,
        arcades: Vec::new(), // Their meshes are already baked into stage.glb.
        court: Some([-55., -55., 55., 55.]),
        shapes,
        landing: [-1.6, 0., -11.6],
    }
}

fn courtyard_geometry() -> (Value, Vec<[f32; 3]>) {
    let edge = FLOOR_RADIUS * SCALE;
    let mut floor = vec![plane(Vec3::Y, 0.), plane(Vec3::NEG_Y, 1.3 * SCALE)];
    floor.extend((0..64).map(|i| {
        let (sin, cos) = (TAU * i as f32 / 64.).sin_cos();
        plane(Vec3::new(sin, 0., cos), edge)
    }));
    let mut shapes = vec![shape(
        Vec3::new(-edge, -1.3 * SCALE, -edge),
        Vec3::new(edge, 0., edge),
        floor,
    )];
    let mut swing_targets = Vec::new();
    for [angle, radius, width, left, right, arch_left, arch_right] in ARCADES {
        let (sin, cos) = angle.sin_cos();
        let frame = |x, y, z| {
            Vec3::new(
                sin * (radius + z) + cos * x,
                y,
                cos * (radius + z) - sin * x,
            ) * SCALE
        };

        let base_width = width + 1.64;
        shapes.push(prism(
            [
                [-base_width, -4.1],
                [base_width, -4.1],
                [base_width, -0.46],
                [-base_width, -0.46],
            ],
            2.27,
            |x, y, z| frame(x, y, z + 0.82),
        ));
        for (x, height, pier_width) in [(-width - 0.33, left, 1.13), (width + 0.33, right, 1.28)] {
            let half = pier_width * 0.40;
            let depth = half * 0.94;
            shapes.push(prism(
                [
                    [x - half, -0.10],
                    [x + half, -0.10],
                    [x + half, height],
                    [x - half, height],
                ],
                depth,
                frame,
            ));
            swing_targets.push(frame(x, height * 0.76, -depth).to_array());
        }

        // Match the surviving masonry arc in the asset. A convex prism per
        // short span preserves the open passage and the gaps in broken arches.
        let span = width - 0.16;
        let spring = left.min(right) - 0.22;
        for (side, coverage) in [(-1., arch_left), (1., arch_right)] {
            let count = (coverage * 12.).ceil() as usize;
            let profile = |fraction: f32, lip| {
                let (sin, cos) = (fraction * PI / 3.).sin_cos();
                [
                    side * (-span + (2. * span + lip) * cos),
                    spring + (2. * span + lip) * sin,
                ]
            };
            for i in 0..count {
                let a = coverage * i as f32 / count as f32;
                let b = coverage * (i as f32 + 0.972) / count as f32;
                shapes.push(prism(
                    [
                        profile(a, 0.),
                        profile(b, 0.),
                        profile(b, 0.36),
                        profile(a, 0.36),
                    ],
                    0.39,
                    frame,
                ));
            }
        }
    }

    (json!(shapes), swing_targets)
}

fn plane(normal: Vec3, d: f32) -> Value {
    json!({ "x": normal.x, "y": normal.y, "z": normal.z, "d": d })
}

fn shape(min: Vec3, max: Vec3, planes: Vec<Value>) -> Value {
    json!({
        "bounds": { "minX": min.x, "maxX": max.x, "minY": min.y,
                    "maxY": max.y, "minZ": min.z, "maxZ": max.z },
        "planes": planes,
    })
}

fn prism(corners: [[f32; 2]; 4], depth: f32, frame: impl Fn(f32, f32, f32) -> Vec3) -> Value {
    let front = corners.map(|[x, y]| frame(x, y, -depth));
    let back = corners.map(|[x, y]| frame(x, y, depth));
    let center = (front.iter().sum::<Vec3>() + back.iter().sum::<Vec3>()) / 8.;
    let normal = (back[0] - front[0]).normalize();
    let mut planes = vec![
        plane(-normal, -normal.dot(front[0])),
        plane(normal, normal.dot(back[0])),
    ];
    for i in 0..4 {
        let a = front[i];
        let b = front[(i + 1) % 4];
        let mut outward = (b - a).cross(normal).normalize();
        if outward.dot(center - a) > 0. {
            outward = -outward;
        }
        planes.push(plane(outward, outward.dot(a)));
    }
    let (min, max) = front.into_iter().chain(back).fold(
        (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
        |(min, max), p| (min.min(p), max.max(p)),
    );
    shape(min, max, planes)
}

#[derive(Deserialize)]
struct Move {
    id: String,
    weapon: String,
    clip: Value,
    palette: String,
    basic: Option<u32>,
}

pub(super) fn encounter(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Value, String> {
    let (weapon, blade, files): (&str, &str, &[&str]) = if cfg!(feature = "thalassa-mukade") {
        ("tachi", "mukade-tachi.glb", &["tachi.json"])
    } else if cfg!(feature = "thalassa-porcelain-city") {
        (
            "staff",
            "moon-staff.glb",
            &["attacks.json", "spells.json", "basic.json"],
        )
    } else {
        ("sword", "court-sword.glb", &["swords.json", "basic.json"])
    };
    let weapon_model = scene.add_model(import(blade, read)?)?;
    scene.set_object_position(weapon_model, HIDDEN);
    let mut add_effect = |name| -> Result<u32, String> {
        let id = scene.add_model(import(name, read)?)?;
        scene.set_object_position(id, HIDDEN);
        scene.set_render_options(id, unlit());
        Ok(id)
    };
    let frost = add_effect("frost.glb")?;
    let ember = add_effect("ember.glb")?;
    let void = add_effect("void.glb")?;
    // Blade effects and the persistent nape mark need independent poses.
    let seal = add_effect("gold.glb")?;
    let mut gold = None;
    let mut jade = None;
    let rules: Value = serde_json::from_slice(&read("duel.json")?)
        .map_err(|error| format!("Courtyard duel rules: {error}"))?;
    let mut moves = Vec::new();
    for &file in files {
        let authored: Vec<Move> = serde_json::from_slice(&read(file)?)
            .map_err(|error| format!("Courtyard moves in {file}: {error}"))?;
        for entry in authored.into_iter().filter(|entry| entry.weapon == weapon) {
            let id = &entry.id;
            let (damage, cooldown, range): (u32, f32, f32) =
                serde_json::from_value(rules["kit"][id.as_str()].clone())
                    .map_err(|error| format!("Courtyard move {id}: {error}"))?;
            let palette = match (weapon, entry.basic) {
                ("sword", Some(_)) => "frost",
                ("staff", Some(_)) => "gold",
                _ => entry.palette.as_str(),
            };
            let effect = match palette {
                "frost" => frost,
                "ember" => ember,
                "void" => void,
                "gold" => match gold {
                    Some(effect) => effect,
                    None => *gold.insert(add_effect("gold.glb")?),
                },
                "jade" => match jade {
                    Some(effect) => effect,
                    None => *jade.insert(add_effect("jade.glb")?),
                },
                _ => return Err(format!("Unsupported {weapon} palette for {id}")),
            };
            moves.push(json!({
                "id": entry.id, "clip": entry.clip, "cooldown": cooldown,
                "damage": damage, "range": range, "effect": effect,
            }));
        }
    }
    let hp = &rules["health"][weapon];
    log::info!(
        "Courtyard boss={BOSS_FILE} weapon={blade} moves={} hp={hp} player=OpenXR",
        moves.len()
    );
    Ok(
        json!({ "hp": hp, "weapon": weapon, "weaponModel": weapon_model, "moves": moves, "seal": seal }),
    )
}

pub(super) fn sun_position() -> Vec3 {
    Vec3::from_array(SUN) * SCALE
}

pub(super) fn sun_color() -> Vec3 {
    #[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
    return super::maps::CITY_LIGHT;
    #[cfg(any(not(feature = "thalassa-porcelain-city"), feature = "thalassa-mukade"))]
    Vec3::new(2.4, 2.62, 2.85)
}

pub(super) fn appearance() -> render_appearance::Config {
    render_appearance::Config {
        sky: [0.82, 1.08, 1.35],
        ground: [0.46, 0.40, 0.42],
        sun_direction: SUN,
        exposure: 1.16,
        fog_color: [0.044, 0.086, 0.109],
        fog_near: 22. * SCALE,
        fog_far: 265. * SCALE,
        shadow_target: [0., 2.1 * SCALE, 0.],
        shadow_extent: 22. * SCALE,
        shadow_near: 1.,
        shadow_far: 85. * SCALE,
        shadow_normal_bias: 0.037 * SCALE,
        specular_aa: true,
    }
}
