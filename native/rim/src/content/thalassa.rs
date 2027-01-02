//! Native counterpart to examples/thalassa/scene.js.
use super::{configure_bar, import, sphere, unlit, RimContent, BAR_INDICES, BAR_POSITIONS, HIDDEN};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{json, Value};
use webgpu_wasm::{
    render_appearance,
    rim_game::{Config, Game, Input},
    scene::{RenderOptions, SceneManager},
    xr_player::XrPlayer,
};

#[cfg(feature = "thalassa-belfry")]
mod blade_glow;
#[cfg(feature = "thalassa-belfry")]
pub(crate) use blade_glow::BladeGlow;
#[cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
mod amber;
#[cfg(any(
    feature = "thalassa-amber",
    feature = "thalassa-mukade",
    feature = "thalassa-porcelain-city"
))]
mod district;
mod geometry;
#[cfg(any(feature = "thalassa-mukade", feature = "thalassa-porcelain-city"))]
mod maps;
#[cfg(feature = "thalassa-mukade")]
pub(super) use maps::ArenaMaps;
#[cfg(feature = "thalassa-mukade")]
pub use maps::ArenaProgress;
#[cfg(feature = "thalassa-porcelain")]
mod porcelain;

const DUEL_SCALE: f32 = 4.;
const PORCELAIN_CITY: bool = cfg!(all(
    feature = "thalassa-porcelain-city",
    not(feature = "thalassa-mukade")
));
const AMBER: bool = cfg!(all(
    feature = "thalassa-amber",
    not(feature = "thalassa-porcelain")
));
#[cfg(not(any(feature = "thalassa-porcelain", feature = "thalassa-amber")))]
const SUN: [f32; 3] = [-55., 48., 32.];
const GUARD_PLACEMENTS: [([f32; 3], bool); 6] = [
    ([-1.2, 0., 34.8], false),
    ([4., 0., 17.], true),
    ([-19., 0., 16.], false),
    ([22., 0., 16.], true),
    ([-6., 0., -4.], false),
    ([4., 0., -15.], true),
];

#[derive(Deserialize)]
struct CityBlock {
    name: String,
    /// Ground translation X/Z and vertical scale of each static instance.
    places: Vec<[f32; 3]>,
}

#[derive(Deserialize)]
struct Course {
    #[serde(default, rename = "cityBlocks")]
    city_blocks: Vec<CityBlock>,
    #[cfg(not(feature = "thalassa-mukade"))]
    #[serde(default, rename = "streetGrid")]
    street_grid: Option<[f32; 5]>,
    #[serde(default, rename = "approachWarden")]
    approach_warden: Option<[f32; 4]>,
    #[serde(default, rename = "trainingSpawn")]
    training_spawn: Option<[f32; 3]>,
    #[cfg(feature = "thalassa-belfry")]
    #[serde(rename = "approachSpawn")]
    approach_spawn: [f32; 3],
    #[serde(default, rename = "swingTargets")]
    swing_targets: Vec<[f32; 3]>,
    #[serde(default)]
    arcades: Vec<[f32; 3]>,
    #[serde(default)]
    court: Option<[f32; 4]>,
    shapes: Value,
    landing: [f32; 3],
}

pub(super) struct LandingSeal {
    id: u32,
    origin: Vec3,
    lit: bool,
}

pub fn load(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<RimContent, String> {
    let belfry = cfg!(feature = "thalassa-belfry");
    #[cfg(feature = "thalassa-porcelain")]
    let (course, sky_file, map_file, boss_file, sun_position, sun_color, scale) = (
        porcelain::course(),
        "stage-sky.glb",
        "stage.glb",
        porcelain::BOSS_FILE,
        porcelain::sun_position(),
        porcelain::sun_color(),
        DUEL_SCALE,
    );
    #[cfg(not(any(feature = "thalassa-porcelain", feature = "thalassa-amber")))]
    let (course, sky_file, map_file, boss_file, sun_position, sun_color, scale) = {
        let map_file = if belfry { "belfry.glb" } else { "ravine.glb" };
        let course: Course =
            serde_json::from_slice(&read(if belfry { "belfry.json" } else { "ravine.json" })?)
                .map_err(|error| format!("Thalassa collision map: {error}"))?;
        let (sky_file, sun_color) = if belfry {
            ("highlands.glb", Vec3::new(3.16, 2.52, 1.58))
        } else {
            ("sky.glb", Vec3::new(4.45, 1.91, 0.96))
        };
        (
            course,
            sky_file,
            map_file,
            "warden.glb",
            Vec3::from_array(SUN),
            sun_color,
            1.,
        )
    };
    #[cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
    let (boss_file, sun_position, sun_color) = (
        amber::BOSS_FILE,
        Vec3::from_array(amber::SUN) * DUEL_SCALE,
        amber::SUN_COLOR,
    );
    scene.clear();
    let _sun = scene
        .add_light(sun_position, sun_color)
        .ok_or("Cannot allocate Thalassa sun")?;

    let model = |scene: &mut SceneManager, file: &str| scene.add_model(import(file, read)?);
    #[cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
    let course = amber::cathedral(scene, read)?;
    #[cfg(any(feature = "thalassa-porcelain", not(feature = "thalassa-amber")))]
    let scenery_roots = if PORCELAIN_CITY {
        None
    } else {
        Some(scenery(scene, read, &course, sky_file, map_file, scale)?)
    };
    if !belfry {
        let prisoner = animated_model(scene, read, "skyhand.glb", Some("The prisoner"))?;
        scene.set_object_position(prisoner, Vec3::new(-6., 0., 0.));
        animated_model(scene, read, "storm.glb", Some("Ashstorm"))?;
        animated_model(scene, read, "fire.glb", Some("Furnace"))?;
        animated_model(scene, read, "embers.glb", None)?;
    }

    let warden = model(scene, boss_file)?;
    let (patrol, health_bars) = if belfry || cfg!(feature = "thalassa-training") {
        (None, Vec::new())
    } else {
        let (patrol, health_bars) = load_patrol(scene, read)?;
        (Some(patrol), health_bars)
    };

    let swords = [
        model(scene, "blade-left.glb")?,
        model(scene, "blade-right.glb")?,
    ];
    let shield = model(scene, "shield.glb")?;
    let pistol = model(scene, "pistol.glb")?;
    let tether = import("tether.glb", read)?;
    let ropes = [scene.add_model(tether.clone())?, scene.add_model(tether)?];
    let pulse = model(scene, "pulse.glb")?;
    let marker = sphere(scene, 1.3);
    scene.set_object_scale(marker, Vec3::new(0.32, 0.035, 0.32));
    let seal = model(scene, "seal.glb")?;
    for id in swords
        .into_iter()
        .chain(ropes)
        .chain([shield, pistol, pulse, seal])
    {
        scene.set_render_options(id, unlit());
    }
    scene.set_object_position(seal, HIDDEN);

    let mut duel = json!({
        "warden": warden,
        "shield": shield,
        "pistol": pistol,
        "ropes": ropes,
        "pulse": pulse,
        "origin": course.landing,
        "scale": DUEL_SCALE,
    });
    #[cfg(feature = "thalassa-porcelain")]
    {
        duel["porcelain"] = porcelain::encounter(scene, read)?;
    }
    #[cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
    {
        duel["amber"] = amber::encounter(scene, read)?;
    }
    if let Some(patrol) = patrol {
        duel["patrol"] = patrol;
        duel["checkpoints"] = json!([
            [0., 0., 16.],
            [-26., 0., 16.],
            [26., 0., 16.],
            [0., 0., -23.]
        ]);
    } else {
        #[cfg(feature = "thalassa-belfry")]
        let start = course.approach_spawn;
        #[cfg(not(feature = "thalassa-belfry"))]
        let start = course.training_spawn.unwrap_or([0., 0., 11.]);
        duel["trainingSpawn"] = json!(start);
        duel["swingTargets"] = json!(course.swing_targets);
        duel["court"] = json!(course.court);
        #[cfg(all(
            not(feature = "thalassa-mukade"),
            any(feature = "thalassa-porcelain", not(feature = "thalassa-amber"))
        ))]
        if let Some((_, _, blocks)) = &scenery_roots {
            duel["streetGrid"] = json!(course.street_grid);
            duel["cityBlocks"] = json!(blocks);
        }
        if belfry {
            duel["loadouts"] = serde_json::from_slice(&read("loadouts.json")?)
                .map_err(|error| format!("Thalassa character catalog: {error}"))?;
        }
        duel["checkpoints"] = json!([]);
    }

    // Keep the authored values and scene handles so restart can reconstruct
    // engine-owned encounter state without reimporting any models or textures.
    let restart_config = json!({
        "approachWarden": course.approach_warden,
        "nearSpawn": course.training_spawn,
        "practice": true,
        "shapes": course.shapes,
        "obstacles": [],
        "enemies": [],
        "swords": swords,
        "marker": marker,
        "healthBars": health_bars,
        "hud": [],
        "bolts": [],
        "beams": [],
        "charges": [],
        "duel": duel,
    });
    #[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
    let restart_config = {
        let mut recipe = restart_config;
        maps::install_city(scene, read, &mut recipe)?;
        recipe
    };
    let config = game_config(&restart_config)?;
    #[cfg(feature = "thalassa-belfry")]
    if let Some(setup) = &config.duel {
        let profile = &setup.loadout;
        log::info!(
            "Koruna loadout character={} weapon={} shot={}m/s return={}m/s",
            profile.character,
            profile.weapon_id,
            profile.hooks.shot_mps,
            profile.hooks.return_mps
        );
    }
    let mut game = Game::new(config, scene)?;
    game.input(
        Input {
            start: true,
            look: if AMBER || PORCELAIN_CITY {
                None
            } else {
                Some([
                    0.,
                    if belfry && !cfg!(feature = "thalassa-porcelain") {
                        -90.
                    } else {
                        -36.
                    },
                ])
            },
            ..Input::default()
        },
        scene,
    )?;
    #[cfg(all(
        feature = "thalassa-belfry",
        not(any(feature = "thalassa-porcelain", feature = "thalassa-amber"))
    ))]
    log::info!(
        "Koruna vetru: south spawn {:?}, {} city blocks, {} arcades",
        game.player.position,
        course
            .city_blocks
            .iter()
            .map(|b| b.places.len())
            .sum::<usize>(),
        course.arcades.len()
    );
    let mut player = XrPlayer::default();
    for (hand, sword) in swords.into_iter().enumerate() {
        player.bind_hand(scene, hand, Some(sword), false)?;
    }
    #[cfg(feature = "thalassa-mukade")]
    let arenas = {
        let (map, sky, _) = scenery_roots.ok_or("Mukade courtyard scenery missing")?;
        ArenaMaps::new(map, sky, _sun, &restart_config)?
    };
    Ok(RimContent {
        game,
        player,
        restart_config,
        #[cfg(all(
            feature = "thalassa-belfry",
            not(feature = "thalassa-mukade"),
            not(feature = "thalassa-porcelain-city"),
            any(feature = "thalassa-porcelain", not(feature = "thalassa-amber"))
        ))]
        alternate_spawn: course.training_spawn.ok_or("Belfry near start missing")?,
        #[cfg(feature = "thalassa-mukade")]
        arenas,
        route_hold: None,
        #[cfg(feature = "thalassa-belfry")]
        restart_hold: None,
        #[cfg(feature = "thalassa-belfry")]
        boost_armed: false,
        #[cfg(feature = "thalassa-belfry")]
        pointers: Pointers::new(scene)?,
        swords,
        seal: LandingSeal {
            id: seal,
            origin: Vec3::from_array(course.landing),
            lit: false,
        },
    })
}

#[cfg(any(feature = "thalassa-porcelain", not(feature = "thalassa-amber")))]
fn scenery(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    course: &Course,
    sky_file: &str,
    map_file: &str,
    scale: f32,
) -> Result<(u32, u32, Vec<(u32, [f32; 3])>), String> {
    let scenery = |scene: &mut SceneManager, file: &str| {
        let mut asset = import(file, read)?;
        let removed = geometry::compact(std::sync::Arc::make_mut(&mut asset));
        log::info!("Thalassa {file}: {removed} duplicate vertices removed");
        scene.add_model(asset)
    };
    // sky.glb also contains surfaces below the bridge. Preserve depth ties
    // with the ravine by submitting these primitives in their authored order.
    let sky = scenery(scene, sky_file)?;
    scene.set_object_scale(sky, Vec3::splat(scale));
    scene.set_render_options(
        sky,
        RenderOptions {
            is_static: true,
            ..unlit()
        },
    );
    let map = scenery(scene, map_file)?;
    scene.set_object_scale(map, Vec3::splat(scale));
    scene.set_render_options(
        map,
        RenderOptions {
            is_static: true,
            ..RenderOptions::default()
        },
    );
    let mut city_blocks = Vec::new();
    for block in &course.city_blocks {
        let mut asset = import(&format!("{}.glb", block.name), read)?;
        geometry::compact(std::sync::Arc::make_mut(&mut asset));
        for &[x, height, z] in &block.places {
            let id = scene.add_model(asset.clone())?;
            scene.set_object_position(id, Vec3::new(x, 0., z));
            scene.set_object_scale(id, Vec3::new(1., height, 1.));
            city_blocks.push((id, [x, height, z]));
            scene.set_render_options(
                id,
                RenderOptions {
                    is_static: true,
                    ..RenderOptions::default()
                },
            );
        }
    }
    if !course.arcades.is_empty() {
        let mut bay = import("arcade.glb", read)?;
        geometry::compact(std::sync::Arc::make_mut(&mut bay));
        for position in &course.arcades {
            let id = scene.add_model(bay.clone())?;
            scene.set_object_position(id, Vec3::from_array(*position));
            scene.set_render_options(
                id,
                RenderOptions {
                    is_static: true,
                    ..RenderOptions::default()
                },
            );
        }
    }
    Ok((map, sky, city_blocks))
}

pub(super) fn game_config(recipe: &Value) -> Result<Config, String> {
    let mut config: Config = serde_json::from_value(recipe.clone())
        .map_err(|error| format!("Thalassa encounter: {error}"))?;
    if recipe["duel"]["trainingSpawn"] != recipe["nearSpawn"] && !recipe["approachWarden"].is_null()
    {
        let [x, y, z, scale]: [f32; 4] =
            serde_json::from_value(recipe["approachWarden"].clone()).map_err(|e| e.to_string())?;
        if let Some(duel) = config.duel.as_mut() {
            duel.origin = [x, y, z];
            duel.scale = scale;
        }
    }
    Ok(config)
}

#[cfg(feature = "thalassa-belfry")]
mod pointers;
#[cfg(feature = "thalassa-belfry")]
pub(super) use pointers::Pointers;

impl RimContent {
    pub fn sync_thalassa(&mut self, scene: &mut SceneManager) {
        #[cfg(feature = "thalassa-belfry")]
        {
            self.pointers
                .update(scene, &self.game, self.player.head().map(|h| h.matrix));
        }
        let lit = self.game.landing_seal_active();
        let center = self.game.warden_audio().map_or(self.seal.origin, |w| w.0);
        if lit != self.seal.lit || (lit && self.seal.origin != center) {
            self.seal.origin = center;
            let position = if lit { center } else { HIDDEN };
            scene.set_object_position(self.seal.id, position);
            self.seal.lit = lit;
        }
    }
}

fn animated_model(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    file: &str,
    clip: Option<&str>,
) -> Result<u32, String> {
    let asset = import(file, read)?;
    let index = match clip {
        Some(name) => asset
            .animations
            .iter()
            .position(|animation| animation.name.as_deref() == Some(name))
            .ok_or_else(|| format!("{file} has no {name} animation"))?,
        None => 0,
    };
    let id = scene.add_model(asset)?;
    scene.set_render_options(id, unlit());
    scene.play_model_animation(id, index, true, 1.)?;
    Ok(id)
}

fn load_patrol(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(Value, Vec<[u32; 2]>), String> {
    let seated = scene.add_model(import("warden-seated.glb", read)?)?;
    let far = scene.add_model(import("warden-far.glb", read)?)?;
    let sentry = import("sentry.glb", read)?;
    let sentry_far = import("sentry-far.glb", read)?;
    let hunter = import("hunter.glb", read)?;
    let hunter_far = import("hunter-far.glb", read)?;
    let mut guards = Vec::with_capacity(GUARD_PLACEMENTS.len());
    for (position, is_hunter) in GUARD_PLACEMENTS {
        let (near_asset, far_asset) = if is_hunter {
            (&hunter, &hunter_far)
        } else {
            (&sentry, &sentry_far)
        };
        let id = scene.add_model(near_asset.clone())?;
        let far = scene.add_model(far_asset.clone())?;
        guards.push(json!({"id": id, "far": far, "position": position, "hunter": is_hunter}));
    }
    let health_bars = health_bars(scene, guards.len())?;
    let patrol = json!({
        "throne": [0., 8., -54.],
        "seated": seated,
        "far": far,
        "guards": guards,
    });
    Ok((patrol, health_bars))
}

fn health_bars(scene: &mut SceneManager, count: usize) -> Result<Vec<[u32; 2]>, String> {
    let mut bars = vec![[0; 2]; count];
    for (column, color) in [[0.025, 0.009, 0.014], [0.94, 0.04, 0.018]]
        .into_iter()
        .enumerate()
    {
        let colors = color.repeat(BAR_INDICES.len() / 3);
        let mesh = scene.register_mesh_variants(
            BAR_POSITIONS.as_flattened(),
            &BAR_INDICES,
            &colors,
            false,
        )?;
        let result = bars.iter_mut().try_for_each(|pair| -> Result<(), String> {
            let id = scene.add_mesh_variant(mesh, 0)?;
            configure_bar(scene, id);
            pair[column] = id;
            Ok(())
        });
        scene.remove_mesh_variants(mesh);
        result?;
    }
    Ok(bars)
}

pub fn background() -> [f32; 3] {
    if PORCELAIN_CITY {
        [0.43, 0.56, 0.69]
    } else if AMBER || cfg!(feature = "thalassa-porcelain") {
        [0.044, 0.086, 0.109]
    } else if cfg!(feature = "thalassa-belfry") {
        [0.67, 0.66, 0.55]
    } else {
        [0.18, 0.018, 0.036]
    }
}

pub fn appearance() -> render_appearance::Config {
    #[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
    return maps::city_appearance();
    #[cfg(all(
        feature = "thalassa-porcelain",
        any(not(feature = "thalassa-porcelain-city"), feature = "thalassa-mukade")
    ))]
    return porcelain::appearance();
    #[cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
    return amber::appearance();
    #[cfg(not(any(feature = "thalassa-porcelain", feature = "thalassa-amber")))]
    city_appearance()
}

#[cfg(not(any(feature = "thalassa-porcelain", feature = "thalassa-amber")))]
fn city_appearance() -> render_appearance::Config {
    let belfry = cfg!(feature = "thalassa-belfry");
    render_appearance::Config {
        sky: if belfry {
            [1.19, 1.42, 1.59]
        } else {
            [1.2, 0.95, 1.36]
        },
        ground: if belfry {
            [0.79, 0.65, 0.49]
        } else {
            [2.64, 0.42, 0.18]
        },
        sun_direction: SUN,
        exposure: 1.04,
        fog_color: if belfry {
            [0.68, 0.64, 0.5]
        } else {
            [0.12, 0.009, 0.014]
        },
        fog_near: if belfry { 28. } else { 51. },
        fog_far: if belfry { 1960. } else { 518. },
        shadow_extent: 76.,
        shadow_target: [0., 4., -6.],
        shadow_near: 1.,
        shadow_far: 210.,
        shadow_normal_bias: 0.049,
        specular_aa: true,
    }
}
