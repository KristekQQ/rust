//! Native Amber brood encounter inside the authored cathedral.
use super::{
    district::{scale_collisions, serialize_collisions, MapFile},
    geometry, import, Course, RenderOptions, SceneManager, Vec3, DUEL_SCALE, HIDDEN,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use webgpu_wasm::{render_appearance, rim_movement::World};

pub(super) const SPAWN: [f32; 3] = [0., 0., 30.];
pub(super) const SUN: [f32; 3] = [19., 24., 16.];
pub(super) const SUN_COLOR: Vec3 = Vec3::new(3.18, 2.88, 2.46);
pub(super) const BOSS_FILE: &str = "amber-queen.glb";

pub(super) fn cathedral(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Course, String> {
    let MapFile {
        radius,
        mut shapes,
        models,
        mut anchors,
    } = serde_json::from_slice(&read("cathedral.json")?)
        .map_err(|error| format!("Amber cathedral: {error}"))?;
    let edge = radius * DUEL_SCALE;
    if !edge.is_finite() || edge <= 0. || anchors.is_empty() || models.is_empty() {
        return Err("Invalid Amber cathedral".into());
    }
    scale_collisions(&mut shapes, DUEL_SCALE);
    let world = World::new(shapes.clone()).map_err(|error| format!("Amber cathedral: {error}"))?;
    let spawn = Vec3::from_array(SPAWN);
    let ground = world.move_body(spawn, Vec3::NEG_Y * 0.25, 1.7);
    if !world.clear(spawn, 1.7) || !ground.grounded || !world.clear(ground.position, 1.7) {
        return Err("Amber cathedral requires a clear player spawn".into());
    }

    for module in models {
        let name = &module.name;
        if !name.starts_with("cathedral-") || module.places.is_empty() {
            return Err(format!("Invalid cathedral placements for {name}"));
        }
        let mut asset = import(&format!("{name}.glb"), read)?;
        geometry::compact(Arc::make_mut(&mut asset));
        let options = RenderOptions {
            is_static: true,
            casts_shadow: !matches!(name.as_str(), "cathedral-water" | "cathedral-ceiling"),
            ..Default::default()
        };
        for [x, y, z, sx, sy, sz] in module.places {
            let position = Vec3::new(x, y, z) * DUEL_SCALE;
            let scale = Vec3::new(sx, sy, sz) * DUEL_SCALE;
            if !position.is_finite() || !scale.is_finite() {
                return Err(format!("Invalid cathedral placement for {name}"));
            }
            let id = scene.add_model(asset.clone())?;
            if !scene.set_object_transform(id, position, Vec3::ZERO, scale) {
                return Err(format!("Cannot place {name} in the cathedral"));
            }
            scene.set_render_options(id, options);
        }
    }

    // Match Mukade's per-hand aim-assist limit while retaining all world hulls.
    anchors.truncate(16);
    for anchor in &mut anchors {
        *anchor = anchor.map(|v| v * DUEL_SCALE);
    }
    Ok(Course {
        city_blocks: Vec::new(),
        street_grid: None,
        approach_warden: None,
        training_spawn: Some(SPAWN),
        approach_spawn: SPAWN,
        swing_targets: anchors,
        arcades: Vec::new(),
        court: Some([-edge, -edge, edge, edge]),
        shapes: serialize_collisions(&shapes),
        landing: [0.; 3],
    })
}

#[derive(Deserialize)]
struct Rules {
    brood: Brood,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Brood {
    hp: u32,
    by_hunters: SoloParty,
    nurse_heal: Value,
}

#[derive(Deserialize)]
struct SoloParty {
    #[serde(rename = "1")]
    solo: Roster,
}

#[derive(Deserialize)]
struct Roster {
    guards: usize,
    nurses: usize,
}

pub(super) fn encounter(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Value, String> {
    let rules: Rules = serde_json::from_slice(&read("duel.json")?)
        .map_err(|error| format!("Amber brood: {error}"))?;
    let Brood {
        hp,
        by_hunters: SoloParty { solo },
        nurse_heal,
    } = rules.brood;
    let mut instances = |file, count| -> Result<Vec<u32>, String> {
        let asset = import(file, read)?;
        (0..count)
            .map(|_| {
                let id = scene.add_model(asset.clone())?;
                scene.set_object_position(id, HIDDEN);
                scene.set_render_options(
                    id,
                    RenderOptions {
                        casts_shadow: false,
                        receives_shadow: false,
                        ..Default::default()
                    },
                );
                Ok(id)
            })
            .collect()
    };
    let guards = instances("amber-guard.glb", solo.guards)?;
    let nurses = instances("amber-nurse.glb", solo.nurses)?;
    let links = instances("amber-silk.glb", solo.nurses)?;
    let pool = instances("amber-pool.glb", 1)?[0];
    Ok(json!({
        "hp": hp,
        "guards": guards,
        "nurses": nurses,
        "links": links,
        "pool": pool,
        "nurseHeal": nurse_heal,
    }))
}

pub(super) fn appearance() -> render_appearance::Config {
    render_appearance::Config {
        sky: [1.21, 1.42, 1.68],
        ground: [0.96, 0.79, 0.62],
        sun_direction: SUN,
        exposure: 1.32,
        fog_color: [0.196, 0.268, 0.355],
        fog_near: 9. * DUEL_SCALE,
        fog_far: 130. * DUEL_SCALE,
        shadow_target: [0., 2.1 * DUEL_SCALE, 0.],
        shadow_extent: 22. * DUEL_SCALE,
        shadow_near: 1.,
        shadow_far: 85. * DUEL_SCALE,
        shadow_normal_bias: 0.037 * DUEL_SCALE,
        specular_aa: true,
    }
}
