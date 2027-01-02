//! Native placements and collisions for the authored duel arenas.
use super::district::{scale_collisions, serialize_collisions, MapFile, MapModel};
#[cfg(feature = "thalassa-mukade")]
use super::RimContent;
use super::{geometry, import, RenderOptions, SceneManager, DUEL_SCALE as SCALE, HIDDEN};
#[cfg(feature = "thalassa-mukade")]
use glam::Mat4;
use glam::Vec3;
use serde_json::{json, Value};
#[cfg(feature = "thalassa-mukade")]
use std::thread::JoinHandle;
use std::{collections::VecDeque, sync::Arc};
use webgpu_wasm::{gltf_model::ModelAsset, render_appearance, rim_movement::World};

struct Root {
    id: u32,
    position: Vec3,
    casts: bool,
}

#[cfg(feature = "thalassa-mukade")]
const MAP_NAMES: [&str; 3] = ["courtyard", "city", "cathedral"];
#[cfg(feature = "thalassa-mukade")]
type AssetReader = dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync;

pub(super) const CITY_LIGHT: Vec3 = Vec3::new(3.60, 2.85, 2.10);

pub(super) fn city_appearance() -> render_appearance::Config {
    let mut cfg = super::porcelain::appearance();
    cfg.sky = [0.96, 1.24, 1.58];
    cfg.ground = [0.65, 0.50, 0.41];
    cfg.fog_color = [0.43, 0.56, 0.69];
    cfg.fog_near = 12. * SCALE;
    cfg.fog_far = 217. * SCALE;
    cfg
}

#[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
pub(super) fn install_city(
    scene: &mut SceneManager,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    recipe: &mut Value,
) -> Result<(), String> {
    let spawn = serde_json::from_value::<[f32; 3]>(recipe["duel"]["trainingSpawn"].clone())
        .map(Vec3::from_array)
        .map_err(|error| format!("City arena spawn: {error}"))?;
    let mut stage = StagedArena::decode("city", read, spawn)?;
    while stage.stage_next_root(scene)?.is_some() {}
    stage.arena.set_visible(scene, true);
    stage.arena.apply(recipe);
    log::info!(
        "Porcelain Priestess: city loaded with {} roots",
        stage.arena.roots.len()
    );
    Ok(())
}

struct Arena {
    name: &'static str,
    roots: Vec<Root>,
    shapes: Value,
    blocks: Vec<Value>,
    swing_targets: Value,
    court: Value,
    radius: Option<f32>,
}

struct Placement {
    position: Vec3,
    scale: Vec3,
    hull: Option<[usize; 2]>,
}

struct Module {
    asset: Arc<ModelAsset>,
    casts: bool,
    breakable: bool,
    placements: VecDeque<Placement>,
    pool: Vec<u32>,
}

struct StagedArena {
    arena: Arena,
    modules: VecDeque<Module>,
    ids: Vec<u32>,
}

impl StagedArena {
    fn decode(
        name: &'static str,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        spawn: Vec3,
    ) -> Result<Self, String> {
        let MapFile {
            radius,
            mut shapes,
            models,
            mut anchors,
        } = serde_json::from_slice(&read(&format!("{name}.json"))?)
            .map_err(|error| format!("{name} arena: {error}"))?;
        let edge = radius * SCALE;
        if !edge.is_finite() || edge <= 0. || anchors.is_empty() || models.is_empty() {
            return Err(format!("Invalid {name} arena"));
        }
        scale_collisions(&mut shapes, SCALE);
        let world = World::new(shapes.clone()).map_err(|error| format!("{name} arena: {error}"))?;
        let ground = world.move_body(spawn, Vec3::NEG_Y * 0.25, 1.7);
        if !world.clear(spawn, 1.7) || !ground.grounded || !world.clear(ground.position, 1.7) {
            return Err(format!("{name} arena requires a clear player spawn"));
        }
        let shape_count = shapes.len();
        let shapes = serialize_collisions(&shapes);
        // Direct casts can use the whole map. Only nearby authored targets
        // participate in the per-hand aim-assist scan.
        anchors.truncate(16);
        for anchor in &mut anchors {
            *anchor = anchor.map(|v| v * SCALE);
        }
        let mut modules = VecDeque::new();
        for MapModel {
            name,
            places,
            hulls,
        } in models
        {
            if places.is_empty() || (!hulls.is_empty() && hulls.len() != places.len()) {
                return Err(format!("Invalid placements or hulls for {name}"));
            }
            if hulls.iter().any(|&[first, count]| {
                count == 0 || first.checked_add(count).is_none_or(|end| end > shape_count)
            }) {
                return Err(format!("Invalid hull range for {name}"));
            }
            let placements = places
                .into_iter()
                .enumerate()
                .map(|(i, [x, y, z, sx, sy, sz])| {
                    let position = Vec3::new(x, y, z) * SCALE;
                    let scale = Vec3::new(sx, sy, sz) * SCALE;
                    if !position.is_finite() || !scale.is_finite() {
                        return Err(format!("Invalid arena placement of {name}"));
                    }
                    Ok(Placement {
                        position,
                        scale,
                        hull: hulls.get(i).copied(),
                    })
                })
                .collect::<Result<_, String>>()?;
            let casts = !matches!(
                name.as_str(),
                "cathedral-water" | "cathedral-ceiling" | "city-skyline" | "city-streets"
            );
            let mut asset = import(&format!("{name}.glb"), read)?;
            geometry::compact(Arc::make_mut(&mut asset));
            modules.push_back(Module {
                asset,
                casts,
                breakable: !hulls.is_empty(),
                placements,
                pool: Vec::new(),
            });
        }
        Ok(Self {
            arena: Arena {
                name,
                roots: Vec::new(),
                shapes,
                blocks: Vec::new(),
                swing_targets: json!(anchors),
                court: json!([-edge, -edge, edge, edge]),
                radius: Some(radius),
            },
            modules,
            ids: Vec::new(),
        })
    }

    fn stage_next_root(&mut self, scene: &mut SceneManager) -> Result<Option<u32>, String> {
        let Some(module) = self.modules.front_mut() else {
            return Ok(None);
        };
        let id = scene.add_model(module.asset.clone())?;
        self.ids.push(id);
        scene.set_render_options(
            id,
            RenderOptions {
                is_static: false,
                casts_shadow: false,
                receives_shadow: false,
                ..Default::default()
            },
        );
        // Each breakable module shares four pooled wreck instances across its placements.
        if module.breakable && module.pool.len() < 4 {
            scene.set_object_position(id, HIDDEN);
            module.pool.push(id);
            return Ok(Some(id));
        }
        let placement = module
            .placements
            .pop_front()
            .ok_or("Missing arena placement")?;
        if !scene.set_object_transform(id, HIDDEN, Vec3::ZERO, placement.scale) {
            return Err(format!("Cannot stage {} placement", self.arena.name));
        }
        if let Some([first, count]) = placement.hull {
            self.arena.blocks.push(json!({
                "id": id, "pool": module.pool, "first": first, "count": count,
                "at": [placement.position.x, placement.scale.y, placement.position.z],
            }));
        }
        self.arena.roots.push(Root {
            id,
            position: placement.position,
            casts: module.casts,
        });
        if module.placements.is_empty() {
            self.modules.pop_front();
        }
        Ok(Some(id))
    }
}

impl Arena {
    fn set_visible(&self, scene: &mut SceneManager, visible: bool) {
        for root in &self.roots {
            scene.set_render_options(
                root.id,
                RenderOptions {
                    is_static: visible,
                    casts_shadow: visible && root.casts,
                    receives_shadow: visible,
                    ..RenderOptions::default()
                },
            );
            scene.set_object_position(root.id, if visible { root.position } else { HIDDEN });
        }
    }

    fn apply(&self, recipe: &mut Value) {
        recipe["shapes"] = self.shapes.clone();
        let duel = &mut recipe["duel"];
        duel["swingTargets"] = self.swing_targets.clone();
        duel["court"] = self.court.clone();
        let encounter = &mut duel["porcelain"];
        encounter["blocks"] = Value::Array(self.blocks.clone());
        if let Some(radius) = self.radius {
            encounter["radius"] = json!(radius);
        } else if let Some(encounter) = encounter.as_object_mut() {
            encounter.remove("radius");
        }
    }
}

#[cfg(feature = "thalassa-mukade")]
enum Load {
    Decode(usize, JoinHandle<Result<StagedArena, String>>),
    Upload(usize, StagedArena),
    Ready(usize),
}

#[cfg(feature = "thalassa-mukade")]
pub enum ArenaProgress {
    Idle,
    Upload(u32),
    Switched,
}

#[cfg(feature = "thalassa-mukade")]
pub(in crate::content) struct ArenaMaps {
    maps: [Option<Arena>; MAP_NAMES.len()],
    current: usize,
    sky: u32,
    sun: u32,
    spawn: Vec3,
    read: Option<Arc<AssetReader>>,
    pending: Option<Load>,
}

#[cfg(feature = "thalassa-mukade")]
impl ArenaMaps {
    pub(super) fn new(
        courtyard_root: u32,
        sky: u32,
        sun: u32,
        recipe: &Value,
    ) -> Result<Self, String> {
        let courtyard = Arena {
            name: MAP_NAMES[0],
            roots: vec![Root {
                id: courtyard_root,
                position: Vec3::ZERO,
                casts: true,
            }],
            shapes: recipe["shapes"].clone(),
            blocks: Vec::new(),
            swing_targets: recipe["duel"]["swingTargets"].clone(),
            court: recipe["duel"]["court"].clone(),
            radius: None,
        };
        let spawn = serde_json::from_value::<[f32; 3]>(recipe["duel"]["trainingSpawn"].clone())
            .map(Vec3::from_array)
            .map_err(|error| format!("Mukade arena spawn: {error}"))?;
        Ok(Self {
            maps: [Some(courtyard), None, None],
            current: 0,
            sky,
            sun,
            spawn,
            read: None,
            pending: None,
        })
    }

    fn request(&mut self) -> Result<(), String> {
        if self.pending.is_some() {
            return Ok(());
        }
        let next = (self.current + 1) % self.maps.len();
        self.pending = Some(if self.maps[next].is_some() {
            Load::Ready(next)
        } else {
            let read = self
                .read
                .clone()
                .ok_or("Missing Mukade arena asset reader")?;
            let spawn = self.spawn;
            let name = MAP_NAMES[next];
            let worker = std::thread::Builder::new()
                .name("mukade-map".into())
                .spawn(move || StagedArena::decode(name, read.as_ref(), spawn))
                .map_err(|error| format!("Mukade {name} worker: {error}"))?;
            log::info!("Mukade: loading {name}");
            Load::Decode(next, worker)
        });
        Ok(())
    }

    fn stage(&mut self, scene: &mut SceneManager) -> Result<Option<u32>, String> {
        if matches!(&self.pending, Some(Load::Decode(_, worker)) if worker.is_finished()) {
            let Some(Load::Decode(next, worker)) = self.pending.take() else {
                unreachable!()
            };
            let decoded = worker
                .join()
                .map_err(|_| "Mukade arena worker panicked")??;
            self.pending = Some(Load::Upload(next, decoded));
        }
        if let Some(Load::Upload(_, stage)) = &mut self.pending {
            if let Some(id) = stage.stage_next_root(scene)? {
                return Ok(Some(id));
            }
            let Some(Load::Upload(next, stage)) = self.pending.take() else {
                unreachable!()
            };
            self.maps[next] = Some(stage.arena);
            self.pending = Some(Load::Ready(next));
        }
        Ok(None)
    }
}

#[cfg(feature = "thalassa-mukade")]
impl Drop for ArenaMaps {
    fn drop(&mut self) {
        // Join the map worker before dropping the app.
        if let Some(Load::Decode(_, worker)) = self.pending.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(feature = "thalassa-mukade")]
impl RimContent {
    pub fn set_arena_reader(
        &mut self,
        read: impl Fn(&str) -> Result<Vec<u8>, String> + Send + Sync + 'static,
    ) {
        self.arenas.read = Some(Arc::new(read));
    }

    pub fn arena_switch_pending(&self) -> bool {
        self.arenas.pending.is_some()
    }

    pub(in crate::content) fn request_arena_switch(&mut self) -> Result<(), String> {
        self.arenas.request()
    }

    pub(crate) fn abort_arena_upload(&mut self, scene: &mut SceneManager) {
        if matches!(self.arenas.pending, Some(Load::Upload(..))) {
            if let Some(Load::Upload(_, stage)) = self.arenas.pending.take() {
                for id in stage.ids {
                    scene.remove_object(id);
                }
            }
        }
    }

    /// The caller registers each returned root before advancing again.
    pub fn advance_arena(
        &mut self,
        scene: &mut SceneManager,
        head: Option<Mat4>,
    ) -> Result<ArenaProgress, String> {
        if let Some(id) = self.arenas.stage(scene)? {
            return Ok(ArenaProgress::Upload(id));
        }
        let Some(pose) = head.filter(|pose| pose.is_finite()) else {
            return Ok(ArenaProgress::Idle);
        };
        if !matches!(self.arenas.pending, Some(Load::Ready(_))) {
            return Ok(ArenaProgress::Idle);
        }
        let Some(Load::Ready(next)) = self.arenas.pending.take() else {
            unreachable!()
        };
        let f = -pose.z_axis.truncate();
        self.switch_arena(scene, next, pose, f.x.atan2(-f.z))?;
        Ok(ArenaProgress::Switched)
    }

    pub(crate) fn arena_appearance(&self) -> render_appearance::Config {
        if MAP_NAMES[self.arenas.current] == "city" {
            return city_appearance();
        }
        let mut cfg = super::porcelain::appearance();
        if MAP_NAMES[self.arenas.current] == "cathedral" {
            cfg.fog_near = 9. * SCALE;
            cfg.fog_far = 103. * SCALE;
        }
        cfg
    }

    fn switch_arena(
        &mut self,
        scene: &mut SceneManager,
        next: usize,
        pose: Mat4,
        yaw: f32,
    ) -> Result<(), String> {
        let current = self.arenas.current;
        self.arenas.maps[next]
            .as_ref()
            .unwrap()
            .apply(&mut self.restart_config);
        if let Err(error) = self.restart_at_spawn(scene, Some(pose), yaw) {
            self.arenas.maps[current]
                .as_ref()
                .unwrap()
                .apply(&mut self.restart_config);
            self.restart_at_spawn(scene, Some(pose), yaw)
                .map_err(|restore| format!("{error}; could not restore active arena: {restore}"))?;
            return Err(error);
        }
        self.arenas.maps[current]
            .as_ref()
            .unwrap()
            .set_visible(scene, false);
        self.arenas.maps[next]
            .as_ref()
            .unwrap()
            .set_visible(scene, true);
        self.arenas.current = next;
        let city = MAP_NAMES[next] == "city";
        scene.set_object_position(self.arenas.sky, if city { HIDDEN } else { Vec3::ZERO });
        scene.set_light(
            self.arenas.sun,
            super::porcelain::sun_position(),
            if city {
                CITY_LIGHT
            } else {
                Vec3::new(2.4, 2.62, 2.85)
            },
        );
        log::info!("Mukade: switched to {}", MAP_NAMES[next]);
        Ok(())
    }
}
