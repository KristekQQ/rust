use super::*;
use std::sync::{Arc, OnceLock};

fn fixture() -> (Game, SceneManager) {
    fixture_with_playing_pool(false)
}
fn fixture_with_playing_pool(playing: bool) -> (Game, SceneManager) {
    fixture_with_shadow_pool(playing, false)
}
fn fixture_with_shadow_pool(playing: bool, blobs: bool) -> (Game, SceneManager) {
    static ASSETS: OnceLock<Vec<Arc<crate::gltf_model::ModelAsset>>> = OnceLock::new();
    let assets = ASSETS.get_or_init(|| {
        [
            include_bytes!("../assets/models/rim/drone-orbiter.glb").as_slice(),
            include_bytes!("../assets/models/rim/core-tank.glb").as_slice(),
            include_bytes!("../assets/models/rim/blade-wraith.glb").as_slice(),
        ]
        .iter()
        .map(|bytes| Arc::new(crate::gltf_loader::parse_model(bytes, &[], &[]).unwrap()))
        .collect()
    });
    let layout: Value =
        serde_json::from_str(include_str!("../assets/models/rim/layout.json")).unwrap();
    let collision: Value =
        serde_json::from_str(include_str!("../assets/models/rim/collisions.json")).unwrap();
    let mut scene = SceneManager::default();
    let mut enemies = Vec::new();
    for (index, kind) in ["drone-orbiter", "core-tank", "blade-wraith"]
        .into_iter()
        .enumerate()
    {
        let spec = layout["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["slug"] == kind)
            .unwrap();
        for _ in 0..if index == 0 { 8 } else { 3 } {
            let id = scene.add_model(assets[index].clone()).unwrap();
            let offset: [f32; 3] =
                serde_json::from_value(spec["root"]["position"].clone()).unwrap();
            let scale: [f32; 3] = serde_json::from_value(spec["root"]["scale"].clone()).unwrap();
            scene.set_object_transform(
                id,
                Vec3::from_array(offset),
                Vec3::ZERO,
                Vec3::from_array(scale),
            );
            if playing {
                let name = if kind == "blade-wraith" {
                    "Run"
                } else {
                    "Idle"
                };
                let clip = assets[index]
                    .animations
                    .iter()
                    .position(|clip| clip.name.as_deref() == Some(name))
                    .unwrap();
                scene.play_model_animation(id, clip, true, 1.).unwrap();
            }
            enemies.push(EnemySpec {
                id,
                kind: kind.into(),
                height: spec["height"].as_f64().unwrap() as f32,
                offset,
                scale,
            });
        }
    }
    let swords = std::array::from_fn(|_| scene.add_cube(HIDDEN));
    let bolts = (0..32).map(|_| scene.add_cube(HIDDEN)).collect();
    let beams = (0..14).map(|_| scene.add_cube(HIDDEN)).collect();
    let charges = (0..14).map(|_| scene.add_cube(HIDDEN)).collect();
    let health_bars = (0..14)
        .map(|_| [scene.add_cube(HIDDEN), scene.add_cube(HIDDEN)])
        .collect();
    let hud = (0..5).map(|_| scene.add_cube(HIDDEN)).collect();
    let marker = scene.add_cube(HIDDEN);
    let shapes = serde_json::from_value(collision["shapes"].clone()).unwrap();
    let obstacles = collision["obstacles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            [
                r["minX"].as_f64().unwrap() as f32,
                r["maxX"].as_f64().unwrap() as f32,
                r["minZ"].as_f64().unwrap() as f32,
                r["maxZ"].as_f64().unwrap() as f32,
            ]
        })
        .collect();
    let game = Game::new(
        Config {
            practice: false,
            duel: None,
            enemies,
            swords,
            bolts,
            beams,
            charges,
            health_bars,
            blob_shadows: if blobs {
                (0..14).map(|_| scene.add_cube(HIDDEN)).collect()
            } else {
                Vec::new()
            },
            health_drops: Vec::new(),
            stage_panel: None,
            hud,
            marker,
            shapes,
            obstacles,
        },
        &mut scene,
    )
    .unwrap();
    (game, scene)
}
fn start(game: &mut Game, scene: &mut SceneManager) {
    game.input(
        Input {
            start: true,
            ..Default::default()
        },
        scene,
    )
    .unwrap();
}

fn practice_config(scene: &mut SceneManager) -> Config {
    let swords = [scene.add_cube(HIDDEN), scene.add_cube(HIDDEN)];
    let marker = scene.add_cube(HIDDEN);
    serde_json::from_value(json!({
        "practice": true,
        "enemies": [], "bolts": [], "beams": [], "charges": [], "hud": [],
        "swords": swords, "marker": marker, "obstacles": [],
        "shapes": [{
            "bounds": {"minX": -80, "maxX": 80, "minY": -1, "maxY": 0, "minZ": -82, "maxZ": 60},
            "planes": [
                {"x": 1, "y": 0, "z": 0, "d": 80}, {"x": -1, "y": 0, "z": 0, "d": 80},
                {"x": 0, "y": 1, "z": 0, "d": 0}, {"x": 0, "y": -1, "z": 0, "d": 1},
                {"x": 0, "y": 0, "z": 1, "d": 60}, {"x": 0, "y": 0, "z": -1, "d": 82}
            ]
        }]
    }))
    .unwrap()
}

fn practice_fixture() -> (Game, SceneManager) {
    let mut scene = SceneManager::default();
    let config = practice_config(&mut scene);
    (Game::new(config, &mut scene).unwrap(), scene)
}

fn practice_aim(game: &mut Game, scene: &mut SceneManager, pressed: bool) {
    game.input(
        Input {
            aim: Some(pressed),
            ..Default::default()
        },
        scene,
    )
    .unwrap();
}

#[test]
fn practice_aim_and_flight_slow_time_but_swords_use_real_time() {
    let (mut game, mut scene) = practice_fixture();
    assert_eq!(game.player.position, Vec3::new(0., 0., 42.));
    start(&mut game, &mut scene);
    let dt = 0.02;
    game.tick(&mut scene, dt, None, [None; 2]);
    assert_eq!(game.state()["timeScale"], 1.);
    practice_aim(&mut game, &mut scene, true);
    game.tick(&mut scene, dt, None, [None; 2]);
    assert!(game.player.target.is_some());
    assert!((game.time_scale - 0.12).abs() < 1e-6);
    game.input(
        Input {
            aim: Some(false),
            slash: Some(0),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    game.tick(&mut scene, dt, None, [None; 2]);
    assert_eq!(game.player.jump_count, 1);
    assert_eq!(game.player.stamina, 3.);
    assert!((game.time_scale - 0.45).abs() < 1e-6);
    assert_eq!(game.swing[0], dt);
    assert!(game.blades.iter().all(Option::is_some));
    for _ in 0..180 {
        game.tick(&mut scene, dt, None, [None; 2]);
    }
    let state = game.state();
    assert_eq!(state["timeScale"], 1.);
    assert_eq!(state["wave"], 0);
    assert_eq!(state["wavePopulation"], json!([0, 0, 0]));
    assert_eq!(state["completedWaves"], 0);
    assert_eq!(state["enemies"], json!([]));
    assert_eq!(state["projectiles"]["fired"], 0);
}

#[test]
fn practice_brief_aim_tap_is_consumed_once_and_respects_reset_and_stamina() {
    let (mut game, mut scene) = practice_fixture();
    start(&mut game, &mut scene);
    for (reset, stamina, jumps) in [(true, 4., 0), (false, 0., 0), (false, 4., 1)] {
        game.player.stamina = stamina;
        practice_aim(&mut game, &mut scene, true);
        practice_aim(&mut game, &mut scene, false);
        if reset {
            game.input(
                Input {
                    reset: true,
                    ..Default::default()
                },
                &mut scene,
            )
            .unwrap();
        }
        for _ in 0..2 {
            game.tick(&mut scene, 0.02, None, [None; 2]);
            assert_eq!(game.player.jump_count, jumps);
        }
    }
    assert_eq!(game.player.stamina, 3.);
}

#[test]
fn original_models_normalize_and_wave_waits_for_every_orbiter() {
    let (mut game, mut scene) = fixture();
    for e in &game.enemies {
        let model = scene.model(e.spec.id).unwrap();
        let (min, max) = crate::gltf_animation::model_bounds(&model.asset, &model.pose).unwrap();
        assert!(((max.y - min.y) * e.spec.scale[1] - e.spec.height).abs() < 0.01);
    }
    game.wave = 1;
    start(&mut game, &mut scene);
    assert_eq!(game.enemies.iter().filter(|e| e.phase == 1).count(), 2);
    assert!(game
        .enemies
        .iter()
        .filter(|e| e.phase == 1)
        .all(|e| e.spec.kind == "drone-orbiter"));
    let serial = game.enemies[0].serial;
    for i in 0..1 {
        game.defeat(&mut scene, i, Vec3::X);
        game.enemies[i].age = 3.21;
    }
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.wave, 1);
    assert_eq!(game.kills, 1);
    assert_eq!(game.enemies[0].serial, serial);
    assert_eq!(game.enemies[1].phase, 1);
    game.defeat(&mut scene, 1, Vec3::Y);
    game.enemies[1].age = 3.21;
    game.cut_failed(); // This test retires deaths without a worker.
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.wave, 2);
    assert_eq!(game.kills, 2);
    assert!(game.enemies.iter().all(|e| e.serial == serial + 1));
    let active: Vec<_> = game.enemies.iter().filter(|e| e.phase == 1).collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].spec.kind, "core-tank");
}

#[test]
fn swept_bolt_reflects_and_returns_to_original_enemy() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.enemies[0].position = Vec3::new(0., 1.04, 36.);
    let head = Vec3::new(0., 1.7, 42.);
    game.shoot(0, Vec3::new(0., 1.45, 39.5), head - Vec3::Y * 0.25);
    let blade = Blade {
        a: Vec3::new(-0.4, 1.45, 40.2),
        b: Vec3::new(0.4, 1.45, 40.2),
        grip: Vec3::new(-0.4, 1.45, 40.2),
        rotation: Quat::IDENTITY,
    };
    game.update_bolts(&mut scene, 0.5, head, &[Some((blade, blade, true)), None]);
    assert_eq!(game.reflected, 1);
    assert_eq!(game.health, 100.);
    assert_eq!(game.bolts.len(), 1);
    assert!(game.bolts[0].friendly && game.bolts[0].velocity.z < 0.);
    game.update_bolts(&mut scene, 1., head, &[None; 2]);
    assert_eq!(game.returned, 1);
    assert_eq!(game.kills, 1);
    assert_eq!(game.enemies[0].phase, 3);
    assert!(game.bolts.is_empty());
}

#[test]
fn imported_city_roof_blocks_fast_projectiles_and_supports_body() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    let from = Vec3::new(4., 25., -40.);
    let below = Vec3::new(4., 8., -40.);
    let roof = game.world.cast(from, below).expect("original temple roof");
    assert!(roof.normal.y > 0.55 && roof.normal.x.abs() > 0.1);
    assert!(roof.point.y > 14. && roof.point.y < 16.5);
    let landing = game.world.move_body(from, below - from, 1.7);
    assert!(landing.grounded);
    assert!(landing.position.y > roof.point.y);
    assert!(game.world.clear(landing.position, 1.7));
    game.shoot(0, from, below);
    game.bolts[0].velocity = (below - from) * 10.;
    game.update_bolts(&mut scene, 0.1, game.player.head(1.7), &[None; 2]);
    assert_eq!(game.blocked, 1);
    assert!(game.bolts.is_empty());
    assert_eq!(game.health, 100.);
}

#[test]
fn death_respawns_after_three_real_seconds() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    let serial = game.enemies[0].serial;
    for _ in 0..4 {
        game.damage(25.);
    }
    assert_eq!(game.health, 0.);
    assert_eq!(game.deaths, 1);
    assert_eq!(game.hits, 4);
    game.damage(25.);
    assert_eq!(game.deaths, 1);
    game.dead_age = 2.9;
    game.tick(&mut scene, 0.05, None, [None; 2]);
    assert_eq!(game.health, 0.);
    game.dead_age = 2.99;
    game.tick(&mut scene, 0.02, None, [None; 2]);
    assert_eq!(game.health, 100.);
    assert_eq!(game.enemies[0].serial, serial + 1);
    assert_eq!(game.enemies.iter().filter(|e| e.phase == 1).count(), 1);
}

#[test]
fn xr_tracking_discontinuity_does_not_sweep_through_enemy() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.set_xr(true);
    game.sim_dt = 0.01;
    let e = &mut game.enemies[0];
    e.position = Vec3::new(0., 1.04, 38.);
    e.beam_age = 0.;
    let head = Mat4::from_translation(game.player.head(1.7));
    let left = Mat4::from_translation(Vec3::new(-2., 1.45, 38.5));
    let right = Mat4::from_translation(Vec3::new(2., 1.45, 38.5));
    game.tick(&mut scene, 0.01, Some(head), [Some(left), None]);
    game.tick(&mut scene, 0.01, Some(head), [Some(right), None]);
    assert_eq!(game.kills, 0);
    assert_eq!(game.enemies[0].phase, 1);
    // Returning after tracking loss must initialize a fresh sample too.
    game.xr_move(None, None, [0.; 3], false, 0.01);
    game.tick(&mut scene, 0.01, Some(head), [Some(left), None]);
    assert_eq!(game.kills, 0);
}

#[test]
fn worker_batches_cover_full_original_mesh_and_ignore_late_serials() {
    let (mut game, mut scene) = fixture();
    game.wave = 4;
    start(&mut game, &mut scene);
    let owner = 11;
    assert_eq!(game.enemies[owner].phase, 1);
    game.defeat(&mut scene, owner, Vec3::X);
    let task = game.tasks.front().unwrap();
    let expected: usize = task
        .parts
        .iter()
        .map(|&(_, p)| {
            let p = &task.source.asset.primitives[p];
            if p.mode == crate::gltf_model::PrimitiveMode::Triangles {
                p.indices.len() / 3
            } else {
                0
            }
        })
        .sum();
    assert!(
        expected > 3500,
        "fixture must exercise multiple worker batches"
    );
    let mut triangle_count = 0;
    let mut results = Vec::new();
    loop {
        let bytes = game.take_cut_job().unwrap();
        if bytes.is_empty() {
            break;
        }
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert!(count <= PREPARE_TRIANGLES);
        triangle_count += count;
        results.push(crate::rim_cut::split(&bytes).unwrap());
    }
    assert_eq!(triangle_count, expected);
    assert!(results.len() > 1);
    let last = results.pop().unwrap();
    for result in &results {
        game.accept_cut(&mut scene, result).unwrap();
        assert!(game.pieces.is_empty());
    }
    game.accept_cut(&mut scene, &last).unwrap();
    assert!(game.pending.is_empty());
    assert!(game.pieces.is_empty());
    finish_cut_staging(&mut game, &mut scene);
    assert!(game.completed.is_empty());
    assert!(!game.pieces.is_empty());
    assert_eq!(
        scene.objects()[&game.enemies[owner].spec.id]
            .transform
            .position,
        HIDDEN
    );
    // Reuse the real task encoder, then respawn before its worker reply arrives.
    game.enemies[owner].phase = 1;
    game.defeat(&mut scene, owner, Vec3::Y);
    let late = crate::rim_cut::split(&game.take_cut_job().unwrap()).unwrap();
    let old_serial = game.enemies[owner].serial;
    game.spawn(&mut scene);
    assert_ne!(game.enemies[owner].serial, old_serial);
    assert!(game.pieces.is_empty());
    let objects = scene.objects().len();
    game.accept_cut(&mut scene, &late).unwrap();
    assert!(game.pieces.is_empty());
    assert_eq!(scene.objects().len(), objects);
}

#[test]
fn actual_game_input_and_xr_stick_advance_the_city_player() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.input(
        Input {
            movement: Some([0., 1.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    for _ in 0..30 {
        game.tick(&mut scene, 1. / 60., None, [None; 2]);
    }
    assert!(
        (game.player.position.z - 40.75).abs() < 0.002,
        "{}",
        game.state()
    );
    assert!((game.player.position.y).abs() < 0.001, "{}", game.state());

    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.set_xr(true);
    let physical_head = Mat4::from_translation(Vec3::new(0., 1.7, 0.));
    for _ in 0..15 {
        game.xr_move(Some(physical_head), None, [0., -1., 0.], false, 1. / 72.);
        let world_head = game.xr_origin * physical_head;
        game.tick(&mut scene, 1. / 72., Some(world_head), [None; 2]);
    }
    assert!(
        (game.player.position.z - (42. - 1.8 * 15. / 72.)).abs() < 0.002,
        "{}",
        game.state()
    );
    assert!(game.player.position.y.abs() < 0.001, "{}", game.state());
}

#[test]
fn plasma_integrates_only_original_damage_window_and_dead_xr_cannot_dash() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    for e in &mut game.enemies {
        e.shot = 100.;
    }
    game.enemies[0].beam_from = Vec3::new(0., 1.4, 38.);
    game.enemies[0].beam_target = Vec3::new(0., 1.4, 56.);
    game.enemies[0].beam_age = 0.84;
    game.tick(&mut scene, 0.05, None, [None; 2]);
    assert!((game.health - 95.).abs() < 0.002, "{}", game.state());
    game.enemies[0].beam_age = 2.84;
    game.tick(&mut scene, 0.05, None, [None; 2]);
    assert!((game.health - 93.75).abs() < 0.002, "{}", game.state());
    game.health = 0.;
    game.set_xr(true);
    game.xr_buttons(false, false);
    game.xr_buttons(false, true);
    let before = game.player.position;
    let stamina = game.player.stamina;
    game.xr_move(
        Some(Mat4::from_translation(Vec3::Y * 1.7)),
        None,
        [0., -1., 0.],
        false,
        0.05,
    );
    assert!(game.player.position.distance(before) < 0.001);
    assert_eq!(game.player.dash_count, 0);
    assert_eq!(game.player.stamina, stamina);
    assert!(!game.player.teleport(&game.world, Vec3::new(100., 0., 0.)));
}

fn assert_pool_frozen(game: &Game, scene: &mut SceneManager) {
    let snapshots: Vec<_> = game
        .enemies
        .iter()
        .filter(|e| e.phase == 0)
        .map(|e| {
            let model = scene.model(e.spec.id).unwrap();
            assert!(!model.playback.as_ref().is_some_and(|p| p.playing));
            (
                e.spec.id,
                model.revision,
                model.playback.as_ref().map(|p| p.time),
            )
        })
        .collect();
    assert!(!snapshots.is_empty());
    scene.update(0.03);
    for (id, revision, time) in snapshots {
        let model = scene.model(id).unwrap();
        assert_eq!(model.revision, revision);
        assert_eq!(model.playback.as_ref().map(|p| p.time), time);
        assert_eq!(scene.objects()[&id].transform.position, HIDDEN);
    }
}

#[test]
fn pooled_animations_freeze_and_spawn_restarts_each_kind() {
    let (mut game, mut scene) = fixture_with_playing_pool(true);
    assert_pool_frozen(&game, &mut scene);
    for (wave, name) in [(0, "Idle"), (1, "Idle"), (4, "Run"), (3, "Idle")] {
        game.wave = wave;
        game.spawn(&mut scene);
        for e in game.enemies.iter().filter(|e| e.phase == 1) {
            let model = scene.model(e.spec.id).unwrap();
            let playback = model.playback.as_ref().unwrap();
            assert!(playback.playing && playback.looping);
            assert_eq!(playback.time, 0.);
            assert_eq!(
                model.asset.animations[playback.clip].name.as_deref(),
                Some(name)
            );
        }
        assert_pool_frozen(&game, &mut scene);
        // Visibility alone must not freeze an active enemy outside the camera view.
        let id = game.enemies.iter().find(|e| e.phase == 1).unwrap().spec.id;
        scene.set_object_position(id, HIDDEN);
        let before = scene.model(id).unwrap().playback.as_ref().unwrap().time;
        scene.update(0.03);
        assert!(scene.model(id).unwrap().playback.as_ref().unwrap().time > before);
    }
}

#[test]
fn owned_snapshot_worker_matches_binary_geometry_and_waits_for_uploads() {
    let (mut web, mut web_scene) = fixture();
    let (mut native, mut native_scene) = fixture();
    for (game, scene) in [(&mut web, &mut web_scene), (&mut native, &mut native_scene)] {
        start(game, scene);
        game.defeat(scene, 0, Vec3::X);
    }
    loop {
        let bytes = web.take_cut_job().unwrap();
        if bytes.is_empty() {
            break;
        }
        web.accept_cut(&mut web_scene, &crate::rim_cut::split(&bytes).unwrap())
            .unwrap();
    }
    while let Some(work) = native.take_cut_work().unwrap() {
        let owner = std::thread::current().id();
        let prepared = std::thread::spawn(move || {
            assert_ne!(owner, std::thread::current().id());
            work.execute().unwrap()
        })
        .join()
        .unwrap();
        native
            .accept_prepared_cut(&mut native_scene, prepared)
            .unwrap();
    }
    for _ in 0..20 {
        native.tick(&mut native_scene, 0.001, None, [None; 2]);
        assert!(
            native.pieces.is_empty(),
            "worker completion does not bypass GPU acknowledgement"
        );
    }
    finish_cut_staging(&mut web, &mut web_scene);
    finish_cut_staging(&mut native, &mut native_scene);
    fn vertices(game: &Game, scene: &SceneManager, sign: f32) -> Vec<[u32; 9]> {
        game.pieces
            .iter()
            .filter(|id| game.piece_motion[id].direction.x * sign > 0.)
            .flat_map(|id| {
                scene.triangle_meshes()[id]
                    .mesh
                    .cpu()
                    .unwrap()
                    .render_mesh()
                    .vertices
            })
            .map(|v| {
                [
                    v.position[0],
                    v.position[1],
                    v.position[2],
                    v.normal[0],
                    v.normal[1],
                    v.normal[2],
                    v.color[0],
                    v.color[1],
                    v.color[2],
                ]
                .map(f32::to_bits)
            })
            .collect()
    }
    for sign in [-1., 1.] {
        assert_eq!(
            vertices(&native, &native_scene, sign),
            vertices(&web, &web_scene, sign)
        );
    }
    for id in native.pieces {
        let data = &native_scene.triangle_meshes()[&id].mesh;
        assert!(
            data.prepared_render().is_some(),
            "XR upload reuses worker-prepared vertices"
        );
        assert!(data.contact_shape().is_none());
    }
}

#[test]
fn death_impact_pose_stays_intact_until_atomic_cut_publication() {
    for mode in ["cut", "dissolve"] {
        let (mut game, mut scene) = fixture_with_playing_pool(true);
        game.wave = 1;
        start(&mut game, &mut scene);
        game.death_mode = mode.into();
        let id = game.enemies[0].spec.id;
        let impact_pose = scene.model(id).unwrap().revision;
        game.defeat(&mut scene, 0, Vec3::X);
        assert!(!scene.model(id).unwrap().playback.as_ref().unwrap().playing);
        scene.update(0.03);
        assert_eq!(scene.model(id).unwrap().revision, impact_pose);
        let mut results = Vec::new();
        loop {
            let bytes = game.take_cut_job().unwrap();
            if bytes.is_empty() {
                break;
            }
            results.push(crate::rim_cut::split(&bytes).unwrap());
        }
        let last = results.pop().unwrap();
        for bytes in results {
            game.accept_cut(&mut scene, &bytes).unwrap();
        }
        assert!(!scene.model(id).unwrap().playback.as_ref().unwrap().playing);
        assert_ne!(scene.objects()[&id].transform.position, HIDDEN);
        game.accept_cut(&mut scene, &last).unwrap();
        assert!(game.pieces.is_empty());
        finish_cut_staging(&mut game, &mut scene);
        assert_eq!(game.enemies[0].phase, 3);
        assert!(!scene.model(id).unwrap().playback.as_ref().unwrap().playing);
        let frozen = scene.model(id).unwrap().revision;
        assert!(!game.pieces.is_empty());
        scene.update(3.);
        assert_eq!(scene.model(id).unwrap().revision, frozen);
        assert!(game.pieces.iter().all(|id| !scene.object_exists(*id)));
        game.enemies[0].age = 3.21;
        game.tick(&mut scene, 0.01, None, [None; 2]);
        assert_eq!(game.enemies[0].phase, 0);
        assert_pool_frozen(&game, &mut scene);
    }
}

#[test]
fn death_timeout_and_teardown_pause_pool_and_reject_late_cut_results() {
    let (mut game, mut scene) = fixture_with_playing_pool(true);
    game.wave = 1;
    start(&mut game, &mut scene);
    game.defeat(&mut scene, 0, Vec3::Y);
    game.enemies[0].age = 3.21;
    game.cut_failed(); // Explicit failure releases a stalled cut; timeout then retires the enemy.
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.enemies[0].phase, 0);
    assert_pool_frozen(&game, &mut scene);
    game.defeat(&mut scene, 1, Vec3::Y);
    let late = crate::rim_cut::split(&game.take_cut_job().unwrap()).unwrap();
    game.teardown(&mut scene);
    assert!(!game.playing());
    assert!(game.tasks.is_empty() && game.pending.is_empty() && game.completed.is_empty());
    game.accept_cut(&mut scene, &late).unwrap();
    assert!(game.pieces.is_empty());
    assert_pool_frozen(&game, &mut scene);
    game.wave = 1;
    start(&mut game, &mut scene);
    assert_eq!(game.enemies.iter().filter(|e| e.phase == 1).count(), 2);
    assert!(game.enemies.iter().filter(|e| e.phase == 1).all(|e| {
        scene
            .model(e.spec.id)
            .unwrap()
            .playback
            .as_ref()
            .unwrap()
            .playing
    }));
}

#[test]
fn health_damage_is_nonfatal_until_zero_and_resets_for_all_intro_types() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    for (wave, kind, count, hp) in [
        (0, "drone-orbiter", 1, 100.),
        (1, "drone-orbiter", 2, 100.),
        (2, "core-tank", 1, 200.),
        (4, "blade-wraith", 1, 150.),
        (6, "core-tank", 2, 200.),
    ] {
        game.wave = wave;
        game.spawn(&mut scene);
        let active: Vec<_> = game
            .enemies
            .iter()
            .enumerate()
            .filter(|(_, e)| e.phase == 1)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(active.len(), count);
        for &i in &active {
            assert_eq!(game.enemies[i].spec.kind, kind);
            assert_eq!(game.enemies[i].hp, hp);
            assert_eq!(game.enemies[i].max_hp, hp);
        }
        let i = active[0];
        let kills = game.kills;
        game.hurt_enemy(&mut scene, i, 50., Vec3::Y);
        assert_eq!(game.enemies[i].hp, hp - 50.);
        assert_eq!(game.enemies[i].phase, 1);
        assert_eq!(game.kills, kills);
        assert!(game.tasks.is_empty());
        assert_eq!(game.wave, wave);
        game.hurt_enemy(&mut scene, i, 1000., Vec3::Y);
        assert_eq!(game.enemies[i].hp, 0.);
        assert_eq!(game.enemies[i].phase, 3);
        assert_eq!(game.kills, kills + 1);
        assert!(!game.tasks.is_empty());
        game.hurt_enemy(&mut scene, i, 50., Vec3::Y);
        assert_eq!(game.kills, kills + 1);
        game.spawn(&mut scene);
        assert_eq!(game.enemies[i].hp, hp);
        assert_eq!(game.enemies[i].contacts, [false; 2]);
        assert_eq!(game.enemies[i].cooldowns, [0.; 2]);
        assert_eq!(game.state()["enemies"][0]["maxHp"], hp);
    }
}

#[test]
fn blade_entry_cooldown_two_hands_and_desktop_strike_identity() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    let e = &mut game.enemies[0];
    assert!(!blade_damage_allowed(e, 0, true, false, None));
    assert!(
        !e.contacts[0],
        "stationary initial touch must not consume the hit"
    );
    assert!(blade_damage_allowed(e, 0, true, true, None));
    e.cooldowns[0] = 0.; // Staying inside cannot damage even after cooldown expires.
    assert!(!blade_damage_allowed(e, 0, true, true, None));
    assert!(blade_damage_allowed(e, 1, true, true, None));
    assert!(!blade_damage_allowed(e, 0, false, true, None));
    e.cooldowns[0] = 0.1;
    assert!(!blade_damage_allowed(e, 0, true, true, None));
    e.cooldowns[0] = 0.;
    assert!(blade_damage_allowed(e, 0, true, true, None));
    blade_damage_allowed(e, 0, false, false, None);
    e.cooldowns[0] = 0.;
    assert!(blade_damage_allowed(e, 0, true, true, Some(1)));
    e.cooldowns[0] = 0.;
    blade_damage_allowed(e, 0, false, false, Some(1));
    assert!(
        !blade_damage_allowed(e, 0, true, true, Some(1)),
        "return stroke of same desktop swing"
    );
    blade_damage_allowed(e, 0, false, false, Some(2));
    assert!(blade_damage_allowed(e, 0, true, true, Some(2)));
}

#[test]
fn returned_bolt_removes_exactly_one_hundred_tank_hp() {
    let (mut game, mut scene) = fixture();
    game.wave = 2;
    start(&mut game, &mut scene);
    let i = 8;
    let center = game.enemies[i].position + Vec3::Y * game.enemies[i].spec.height * 0.5;
    for expected in [100., 0.] {
        game.shoot(i, center, center + Vec3::Z);
        game.bolts.last_mut().unwrap().friendly = true;
        game.update_bolts(&mut scene, 0.01, game.player.head(1.7), &[None; 2]);
        assert_eq!(game.enemies[i].hp, expected);
        assert_eq!(game.kills, if expected == 0. { 1 } else { 0 });
        assert_eq!(game.tasks.is_empty(), expected > 0.);
    }
    assert_eq!(game.returned, 2);
}

#[test]
fn health_bars_follow_head_yaw_shrink_from_left_and_hide_on_death_teardown() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    let [background, fill] = game.health_bars[0];
    let head = Mat4::from_translation(Vec3::new(3., 2., 42.));
    game.sync(&mut scene, Some(head));
    let full = scene.objects()[&fill].transform.position;
    let width = scene.objects()[&fill].transform.scale.x;
    game.hurt_enemy(&mut scene, 0, 50., Vec3::Y);
    game.sync(&mut scene, Some(head));
    let t = &scene.objects()[&fill].transform;
    assert!((t.scale.x - width * 0.5).abs() < 1e-5);
    let left = Quat::from_rotation_y(t.rotation.y) * Vec3::X;
    assert!((t.position - left * t.scale.x * 0.5).distance(full - left * width * 0.5) < 1e-5);
    assert!(
        scene.objects()[&background].transform.position.y
            > game.enemies[0].position.y + game.enemies[0].spec.height
    );
    game.hurt_enemy(&mut scene, 0, 50., Vec3::Y);
    game.sync(&mut scene, Some(head));
    assert_eq!(scene.objects()[&fill].transform.position, HIDDEN);
    assert_eq!(scene.objects()[&background].transform.position, HIDDEN);
    game.teardown(&mut scene);
    assert!(game
        .health_bars
        .iter()
        .flatten()
        .all(|id| scene.objects()[id].transform.position == HIDDEN));
}

#[test]
fn actual_desktop_gladius_requires_two_separate_swings() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    let position = game.enemies[0].position;
    game.input(
        Input {
            teleport: Some([position.x, 0., position.z + 1.1]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    for e in &mut game.enemies {
        e.beam_age = 0.;
        e.shot = 100.;
    }
    game.tick(&mut scene, 0.01, None, [None; 2]);
    for expected in [50., 0.] {
        game.input(
            Input {
                slash: Some(1),
                ..Default::default()
            },
            &mut scene,
        )
        .unwrap();
        for _ in 0..42 {
            game.tick(&mut scene, 0.01, None, [None; 2]);
        }
        assert_eq!(game.enemies[0].hp, expected, "{}", game.state());
        assert_eq!(game.kills, if expected == 0. { 1 } else { 0 });
        assert_eq!(game.tasks.is_empty(), expected > 0.);
    }
}

#[test]
fn tracked_blade_pause_inside_never_rearms_and_real_time_allows_separate_return() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.set_xr(true);
    game.sim_dt = 0.001; // Slow simulation must not lengthen the real-time hit cooldown.
    game.enemies[0].position = Vec3::new(0., 1.04, 38.);
    game.enemies[0].beam_age = 0.;
    let head = Mat4::from_translation(Vec3::new(0., 1.7, 42.));
    let step = |game: &mut Game, scene: &mut SceneManager, x| {
        game.tick(
            scene,
            0.01,
            Some(head),
            [None, Some(Mat4::from_translation(Vec3::new(x, 1.45, 38.5)))],
        );
    };
    for x in [0.9, 0.75, 0.6, 0.45, 0.3, 0.15, 0.] {
        step(&mut game, &mut scene, x);
    }
    assert_eq!(game.enemies[0].hp, 50.);
    for _ in 0..30 {
        step(&mut game, &mut scene, 0.);
    }
    step(&mut game, &mut scene, 0.1);
    assert_eq!(
        game.enemies[0].hp, 50.,
        "stationary blade inside must remain latched"
    );
    for x in [
        0.25, 0.4, 0.55, 0.7, 0.85, 1., 0.85, 0.7, 0.55, 0.4, 0.25, 0.1,
    ] {
        step(&mut game, &mut scene, x);
    }
    assert_eq!(game.enemies[0].hp, 0.);
    assert_eq!(game.kills, 1);
    assert!(game.sim_dt < 0.002);
}

#[test]
fn xr_aim_cancel_and_tracking_loss_do_not_launch_but_trigger_release_does() {
    let head = Mat4::from_translation(Vec3::Y * 1.7);
    let ray = head * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_4);
    for (reason, next_ray, cancel) in [
        ("B or source replacement", Some(ray), true),
        ("right tracking loss", None, false),
    ] {
        let (mut game, mut scene) = fixture();
        start(&mut game, &mut scene);
        game.set_xr(true);
        game.xr_buttons(true, false);
        game.xr_move(Some(head), Some(ray), [0.; 3], false, 0.01);
        assert!(
            game.player.aiming && game.player.target.is_some(),
            "{reason}"
        );
        let stamina = game.player.stamina;
        // Tracking loss reports an unpressed trigger; B/source changes may
        // cancel while it remains held. Neither is an intentional release.
        game.xr_buttons(cancel, false);
        game.xr_move(Some(head), next_ray, [0.; 3], cancel, 0.01);
        assert!(!game.player.aiming, "{reason}");
        assert!(game.player.target.is_none(), "{reason}");
        assert_eq!(game.player.jump_count, 0, "{reason}");
        assert_eq!(game.player.stamina, stamina, "{reason}");
        assert_eq!(game.state()["player"]["stamina"]["spent"], 0, "{reason}");
        // A recovered ray with the trigger already up must not launch later.
        game.xr_buttons(false, false);
        game.xr_move(Some(head), Some(ray), [0.; 3], false, 0.01);
        assert_eq!(game.player.jump_count, 0, "{reason}");
    }

    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.set_xr(true);
    game.xr_buttons(true, false);
    game.xr_move(Some(head), Some(ray), [0.; 3], false, 0.01);
    assert!(game.player.aiming && game.player.target.is_some());
    game.xr_buttons(false, false);
    game.xr_move(Some(head), Some(ray), [0.; 3], false, 0.01);
    assert_eq!(game.player.jump_count, 1);
    assert_eq!(game.player.stamina, 3.);
    assert_eq!(game.state()["player"]["stamina"]["spent"], 1);
}

fn finish_cut_staging(game: &mut Game, scene: &mut SceneManager) {
    let initial_commits = game.commits;
    for _ in 0..200 {
        let ids: Vec<_> = game.staged_cut_ids().collect();
        game.ack_cut_uploads(&ids);
        game.tick(scene, 0.001, None, [None; 2]);
        assert!(game.staged_vertices <= INSTALL_VERTICES);
        if game.commits != initial_commits {
            assert!(game
                .pieces
                .iter()
                .all(|id| game.piece_motion.contains_key(id)));
            assert!(
                game.pieces.iter().all(|id| {
                    !scene.is_cuttable(*id)
                        && scene.triangle_meshes()[id].mesh.contact_shape().is_none()
                }),
                "dead fragments never bake collision proxies"
            );
            return;
        }
        assert!(game.pieces.is_empty(), "no partial publication");
        for id in game.staged_cut_ids() {
            assert_eq!(scene.objects()[&id].transform.position, HIDDEN);
        }
    }
    panic!("cut staging did not finish");
}

#[test]
fn cut_staging_waits_for_gpu_ack_and_cleans_up_on_failure() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.defeat(&mut scene, 0, Vec3::Y);
    loop {
        let bytes = game.take_cut_job().unwrap();
        if bytes.is_empty() {
            break;
        }
        game.accept_cut(&mut scene, &crate::rim_cut::split(&bytes).unwrap())
            .unwrap();
    }
    assert!(
        game.staged_cut_ids().next().is_none(),
        "onmessage does no scene installation"
    );
    for _ in 0..30 {
        game.tick(&mut scene, 0.001, None, [None; 2]);
    }
    assert!(game.completed.is_empty());
    assert!(game.pieces.is_empty());
    assert_ne!(
        scene.objects()[&game.enemies[0].spec.id].transform.position,
        HIDDEN
    );
    let ids: Vec<_> = game.staged_cut_ids().collect();
    assert!(!ids.is_empty());
    game.cut_failed();
    game.tick(&mut scene, 0.001, None, [None; 2]);
    assert!(ids.iter().all(|id| !scene.object_exists(*id)));
    assert!(game.staged.is_empty());
}

#[test]
fn single_huge_primitive_prepares_only_requested_triangles() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    game.defeat(&mut scene, 0, Vec3::X);
    let task = game.tasks.front_mut().unwrap();
    let (node, primitive) = *task
        .parts
        .iter()
        .find(|&&(_, p)| {
            let p = &task.source.asset.primitives[p];
            p.mode == crate::gltf_model::PrimitiveMode::Triangles && p.vertices.len() > 6
        })
        .unwrap();
    let p = &task.source.asset.primitives[primitive];
    let triangle = p.indices[..3].to_vec();
    let full = crate::gltf_animation::deformed_vertices(
        &task.source.asset,
        &task.source.pose,
        node,
        primitive,
    )
    .unwrap();
    let subset = crate::gltf_animation::deformed_vertex_subset(
        &task.source.asset,
        &task.source.pose,
        node,
        primitive,
        triangle.iter().copied(),
    )
    .unwrap();
    for (v, &index) in subset.iter().zip(&triangle) {
        assert_eq!(v.position, full[index as usize].position);
        assert_eq!(v.normal, full[index as usize].normal);
        assert_eq!(v.tangent, full[index as usize].tangent);
    }
    let unused = (0..p.vertices.len())
        .find(|i| !triangle.contains(&(*i as u32)))
        .unwrap();
    let first_vertex = p.vertices.start;
    let asset = Arc::make_mut(&mut Arc::get_mut(&mut task.source).unwrap().asset);
    asset.primitives[primitive].indices = triangle.repeat(10_001);
    // Whole-primitive deformation now fails: bounded subset must never touch this vertex.
    asset.vertices[first_vertex + unused].position = [f32::NAN; 3];
    task.parts = vec![(node, primitive)];
    let mut counts = Vec::new();
    let mut first_triangle = Vec::new();
    loop {
        let bytes = game.take_cut_job().unwrap();
        if bytes.is_empty() {
            break;
        }
        counts.push(u32::from_le_bytes(bytes[4..8].try_into().unwrap()));
        if first_triangle.is_empty() {
            first_triangle = bytes[32..140].to_vec();
        }
        for tri in bytes[32..].as_chunks::<108>().0 {
            assert_eq!(tri.as_slice(), first_triangle);
        }
    }
    assert_eq!(counts, [3500, 3500, 3001]);
}

#[test]
fn staged_reset_and_nonfinite_result_leave_no_partial_pieces() {
    let (mut game, mut scene) = fixture();
    start(&mut game, &mut scene);
    for fail in [false, true] {
        game.defeat(&mut scene, 0, Vec3::Y);
        let mut results = Vec::new();
        loop {
            let bytes = game.take_cut_job().unwrap();
            if bytes.is_empty() {
                break;
            }
            results.push(crate::rim_cut::split(&bytes).unwrap());
        }
        for result in &results {
            game.accept_cut(&mut scene, result).unwrap();
        }
        game.tick(&mut scene, 0.001, None, [None; 2]);
        let ids: Vec<_> = game.staged_cut_ids().collect();
        assert!(!ids.is_empty());
        assert!(game.pieces.is_empty());
        assert!(ids
            .iter()
            .all(|id| scene.projectile_velocity(*id).is_none()));
        if fail {
            let result = game.completed.front_mut().unwrap();
            // Poison a remaining vertex, after the first bounded chunk was staged.
            let start = 12
                + (if result.side == 1 {
                    result.counts[0]
                } else {
                    0
                } + result.offset)
                    * 36;
            result.bytes[start..start + 4].copy_from_slice(&f32::NAN.to_le_bytes());
            game.tick(&mut scene, 0.001, None, [None; 2]);
            assert!(game.staged.is_empty());
            assert_eq!(game.cut_errors, 1);
        } else {
            game.spawn(&mut scene);
        }
        assert!(ids.iter().all(|id| !scene.object_exists(*id)));
        assert!(game.pieces.is_empty());
    }
}

#[test]
fn published_halves_separate_before_dissolve_then_evaporate() {
    let (mut game, mut scene) = fixture_with_playing_pool(true);
    start(&mut game, &mut scene);
    game.defeat(&mut scene, 0, Vec3::X);
    loop {
        let job = game.take_cut_job().unwrap();
        if job.is_empty() {
            break;
        }
        game.accept_cut(&mut scene, &crate::rim_cut::split(&job).unwrap())
            .unwrap();
    }
    finish_cut_staging(&mut game, &mut scene);
    let ids = game.pieces.clone();
    assert!(ids.iter().any(|id| game.piece_motion[id].direction.x > 0.));
    assert!(ids.iter().any(|id| game.piece_motion[id].direction.x < 0.));
    for _ in 0..20 {
        game.tick(&mut scene, 0.05, None, [None; 2]);
        scene.update(0.05);
    }
    for id in &ids {
        let object = &scene.objects()[id];
        let direction = game.piece_motion[id].direction.x;
        assert!(
            object.transform.position.x * direction > 0.5,
            "half must visibly separate despite being a fading piece"
        );
        assert_eq!(
            object.visual_fade, 1.,
            "full silhouette must survive the first second"
        );
        assert!(object.visual_dissolve);
    }
    for _ in 0..20 {
        game.tick(&mut scene, 0.05, None, [None; 2]);
        scene.update(0.05);
    }
    for id in &ids {
        let object = &scene.objects()[id];
        assert!((object.transform.position.x.abs() - 0.65).abs() < 1e-5);
        assert!(object.visual_fade > 0. && object.visual_fade < 1.);
    }
    for _ in 0..21 {
        game.tick(&mut scene, 0.05, None, [None; 2]);
        scene.update(0.05);
    }
    assert!(ids.iter().all(|id| !scene.object_exists(*id)));
    // Scene removes dissolved meshes after gameplay; prune its IDs next frame.
    game.tick(&mut scene, 0.05, None, [None; 2]);
    assert!(game.pieces.is_empty());
}

#[test]
fn lost_worker_and_upload_ack_expire_only_the_stalled_enemy_in_real_time() {
    let (mut game, mut scene) = fixture();
    game.wave = 1;
    start(&mut game, &mut scene);
    game.defeat(&mut scene, 0, Vec3::X);
    let stale = crate::rim_cut::split(&game.take_cut_job().unwrap()).unwrap();
    game.defeat(&mut scene, 1, Vec3::Y);
    let other_serial = game.enemies[1].serial;
    // A stale transaction must not cancel its neighbour or require aim-time progress.
    game.enemies[0].cut_idle = 10.01;
    game.enemies[0].age = 3.21;
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.enemies[0].phase, 0);
    assert_eq!(game.cut_errors, 1);
    assert!(game
        .tasks
        .iter()
        .any(|t| t.owner == 1 && t.serial == other_serial));
    game.accept_cut(&mut scene, &stale).unwrap();
    assert!(
        game.completed.is_empty(),
        "expired reply cannot resurrect a death"
    );
    while !game.tasks.is_empty() {
        let result = crate::rim_cut::split(&game.take_cut_job().unwrap()).unwrap();
        game.accept_cut(&mut scene, &result).unwrap();
    }
    for _ in 0..100 {
        game.tick(&mut scene, 0.001, None, [None; 2]);
        if game.completed.is_empty() {
            break;
        }
    }
    let hidden: Vec<_> = game.staged_cut_ids().collect();
    assert!(!hidden.is_empty());
    assert!(game.pieces.is_empty());
    game.enemies[1].cut_idle = 10.01;
    game.enemies[1].age = 3.21;
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.enemies[1].phase, 0);
    assert_eq!(game.cut_errors, 2);
    assert!(hidden.iter().all(|id| !scene.object_exists(*id)));
    assert!(game.staged.is_empty());
}

#[test]
fn every_kill_finishes_real_slicing_then_advances_the_wave() {
    let (mut game, mut scene) = fixture();
    game.wave = 1;
    start(&mut game, &mut scene);
    for i in 0..2 {
        game.defeat(&mut scene, i, Vec3::X);
    }
    while !game.tasks.is_empty() {
        let result = crate::rim_cut::split(&game.take_cut_job().unwrap()).unwrap();
        game.accept_cut(&mut scene, &result).unwrap();
    }
    for _ in 0..200 {
        let ids: Vec<_> = game.staged_cut_ids().collect();
        game.ack_cut_uploads(&ids);
        game.tick(&mut scene, 0.001, None, [None; 2]);
        if game.commits == 2 {
            break;
        }
    }
    assert_eq!(game.commits, 2);
    assert!(!game.pieces.is_empty());
    assert_eq!(game.wave, 1);
    for e in game.enemies.iter_mut().filter(|e| e.phase == 3) {
        e.age = 3.21;
    }
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.kills, 2);
    assert_eq!(game.wave, 2);
    assert_eq!(game.enemies.iter().filter(|e| e.phase == 1).count(), 1);
    assert!(game
        .enemies
        .iter()
        .filter(|e| e.phase == 1)
        .all(|e| e.spec.kind == "core-tank"));
}

#[test]
fn failed_cuts_cannot_block_wave_during_continuous_bullet_time() {
    let (mut game, mut scene) = fixture();
    game.wave = 1;
    start(&mut game, &mut scene);
    for i in 0..2 {
        game.defeat(&mut scene, i, Vec3::Y);
    }
    game.set_xr(true);
    game.sim_dt = 0.0001;
    let head = Mat4::from_translation(Vec3::new(0., 1.7, 42.));
    for _ in 0..202 {
        game.tick(&mut scene, 0.05, Some(head), [None; 2]);
    }
    assert_eq!(
        game.wave, 2,
        "real-time inactivity retires deaths even when sim time barely advances"
    );
    assert_eq!(game.cut_errors, 2);
    assert_eq!(game.enemies.iter().filter(|e| e.phase == 1).count(), 1);
}

#[test]
fn same_physical_vr_swings_hit_at_72_90_and_120_hz() {
    for hz in [72., 90., 120.] {
        let (mut game, mut scene) = fixture();
        start(&mut game, &mut scene);
        game.set_xr(true);
        game.sim_dt = 0.; // Hold the target still; hand motion uses real tracking dt.
        game.enemies[0].position = Vec3::new(0., 1.04, 40.95);
        let head = Some(Mat4::from_translation(Vec3::new(0., 1.7, 42.)));
        let dt = 1. / hz;
        let sweep = |game: &mut Game, scene: &mut SceneManager, start: f32, sign: f32| {
            for frame in 0..=(0.8_f32 * hz).ceil() as usize {
                let x = start + sign * 1.5 * (frame as f32 * dt).min(0.8);
                game.tick(
                    scene,
                    dt,
                    head,
                    [None, Some(Mat4::from_translation(Vec3::new(x, 1.4, 41.6)))],
                );
            }
        };
        sweep(&mut game, &mut scene, 0.6, -1.);
        assert_eq!(
            game.enemies[0].hp, 50.,
            "same 1.5m/s swing must hit at {hz} Hz"
        );
        for _ in 0..(hz * 0.35) as usize {
            game.tick(
                &mut scene,
                dt,
                head,
                [
                    None,
                    Some(Mat4::from_translation(Vec3::new(-0.6, 1.4, 41.6))),
                ],
            );
        }
        sweep(&mut game, &mut scene, -0.6, 1.);
        assert_eq!(game.enemies[0].hp, 0., "return swing kills at {hz} Hz");
        assert_eq!(game.enemies[0].phase, 3);
        assert!(
            !game.tasks.is_empty(),
            "HP zero queues actual worker geometry at {hz} Hz"
        );
    }
}

#[test]
fn blob_shadows_follow_living_npcs_without_invalidating_shadow_maps() {
    let (mut game, mut scene) = fixture_with_shadow_pool(false, true);
    assert!(game
        .enemies
        .iter()
        .all(|e| !scene.objects()[&e.spec.id].render_options.casts_shadow));
    // Match the authored encounter's non-casters; retain one unrelated caster in
    // each layer to catch accidental broad invalidation during NPC movement.
    let ids: Vec<_> = scene.objects().keys().copied().collect();
    for id in ids {
        scene.set_render_options(
            id,
            crate::scene::RenderOptions {
                casts_shadow: false,
                ..Default::default()
            },
        );
    }
    let city = scene.add_cube(Vec3::new(5., 0., 5.));
    scene.set_render_options(
        city,
        crate::scene::RenderOptions {
            is_static: true,
            ..Default::default()
        },
    );
    let dynamic = scene.add_cube(Vec3::new(-5., 0., 5.));
    start(&mut game, &mut scene);
    let revisions = (scene.shadow_revision(true), scene.shadow_revision(false));
    game.enemies[0].position = Vec3::new(3., 2., -7.);
    game.sync(&mut scene, None);
    let id = game.blob_shadows[0];
    let t = &scene.objects()[&id].transform;
    assert_eq!(t.position, Vec3::new(3., 0.136, -7.));
    assert!(t.scale.x > 0. && t.scale.x <= 0.9);
    assert_eq!(
        revisions,
        (scene.shadow_revision(true), scene.shadow_revision(false))
    );
    game.hurt_enemy(&mut scene, 0, 50., Vec3::Y);
    game.sync(&mut scene, None);
    assert_ne!(scene.objects()[&id].transform.position, HIDDEN);
    game.hurt_enemy(&mut scene, 0, 50., Vec3::Y);
    game.sync(&mut scene, None);
    assert_eq!(scene.objects()[&id].transform.position, HIDDEN);
    game.teardown(&mut scene);
    assert!(game
        .blob_shadows
        .iter()
        .all(|id| scene.objects()[id].transform.position == HIDDEN));
    assert!(game
        .enemies
        .iter()
        .all(|e| scene.objects()[&e.spec.id].render_options.casts_shadow));
    assert!(game
        .blob_shadows
        .iter()
        .all(|id| scene.objects()[id].render_options.casts_shadow));
    // The generic dynamic shadow path still invalidates independently.
    let revisions = (scene.shadow_revision(true), scene.shadow_revision(false));
    scene.set_object_position(dynamic, Vec3::new(-4., 0., 5.));
    assert_eq!(scene.shadow_revision(true), revisions.0);
    assert!(scene.shadow_revision(false) > revisions.1);
}

#[test]
fn stress_count_is_bounded_preserves_combat_reset_and_clears_on_teardown() {
    let (mut game, mut scene) = fixture();
    assert_eq!(game.state()["stressModels"], 0);
    game.input(
        Input {
            stress_count: Some(128),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    assert_eq!(game.stress_count(), 128);
    assert!(game
        .input(
            Input {
                stress_count: Some(MAX_STRESS_MODELS + 1),
                reset: true,
                ..Default::default()
            },
            &mut scene
        )
        .is_err());
    assert_eq!(game.stress_count(), 128);
    start(&mut game, &mut scene);
    game.input(
        Input {
            reset: true,
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    assert_eq!(game.stress_count(), 128);
    game.teardown(&mut scene);
    assert_eq!(game.stress_count(), 0);
}

fn recovery_fixture() -> (Game, SceneManager) {
    let (mut game, mut scene) = fixture();
    game.health_drop_ids = (0..4)
        .map(|_| std::array::from_fn(|_| scene.add_cube(HIDDEN)))
        .collect();
    game.health_drops = vec![None; 4];
    game.stage_panel = Some(scene.add_info_panel("debug-text", 0.34, 0.025).unwrap());
    (game, scene)
}
#[test]
fn introductory_waves_teach_single_types_before_bounded_mixed_groups() {
    let (mut game, mut scene) = fixture();
    for (wave, expected) in [
        (0, [1, 0, 0]),
        (1, [2, 0, 0]),
        (2, [0, 1, 0]),
        (3, [2, 1, 0]),
        (4, [0, 0, 1]),
        (5, [3, 0, 1]),
    ] {
        game.wave = wave;
        game.spawn(&mut scene);
        let mut population = [0; 3];
        for e in game.enemies.iter().filter(|e| e.phase == 1) {
            population[kind_index(&e.spec.kind)] += 1;
        }
        assert_eq!(population, expected);
    }
    for wave in 0..1000 {
        let counts = wave_population(wave);
        assert!(counts[0] <= 8 && counts[1] <= 3 && counts[2] <= 3);
        assert!((1..=10).contains(&counts.iter().sum::<usize>()));
    }
}
#[test]
fn completed_waves_and_spatial_stage_text_advance_only_after_all_enemies_retire() {
    let (mut game, mut scene) = recovery_fixture();
    start(&mut game, &mut scene);
    game.tick(&mut scene, 0.01, None, [None; 2]);
    let panel = game.stage_panel.unwrap();
    assert!(
        !scene
            .info_panels
            .get_mut(&panel)
            .unwrap()
            .update(vec![("", "VLNA 1  HOTOVO 0".into())]),
        "same expected text is already cached"
    );
    game.defeat(&mut scene, 0, Vec3::Y);
    assert_eq!(game.state()["completedWaves"], 0);
    game.enemies[0].age = 3.21;
    game.cut_failed();
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(game.state()["completedWaves"], 1);
    assert!(
        !scene
            .info_panels
            .get_mut(&panel)
            .unwrap()
            .update(vec![("", "VLNA 2  HOTOVO 1".into())]),
        "completed wave is already published in text"
    );
    game.set_xr(true);
    game.tick(&mut scene, 0.01, None, [None; 2]);
    assert_eq!(scene.objects()[&panel].transform.position, HIDDEN);
    game.teardown(&mut scene);
    assert_eq!(scene.objects()[&panel].transform.position, HIDDEN);
}
#[test]
fn third_kill_can_drop_health_and_pickup_heals_once_without_overhealing() {
    let (mut game, mut scene) = recovery_fixture();
    start(&mut game, &mut scene);
    for kill in 1..=3 {
        game.enemies[0].phase = 1;
        game.enemies[0].hp = 100.;
        game.enemies[0].position = Vec3::new(0., 1., 36.);
        game.hurt_enemy(&mut scene, 0, 100., Vec3::Y);
        assert_eq!(game.kills, kill);
        assert_eq!(game.drops_spawned, if kill == 3 { 1 } else { 0 });
    }
    game.defeat(&mut scene, 0, Vec3::Y);
    assert_eq!(game.drops_spawned, 1, "same dead actor never pays twice");
    let drop = game.health_drops[0].unwrap();
    let head = drop.ground + Vec3::Y * 1.7;
    game.sync_health_drops(&mut scene);
    assert!(game.health_drop_ids[0]
        .iter()
        .all(|id| scene.objects()[id].transform.position.y > 0.));
    game.health = 70.;
    game.update_health_drops(0.2, head);
    assert_eq!(game.health, 70.);
    game.update_health_drops(0.2, head);
    assert_eq!(game.health, 95.);
    assert_eq!(game.drops_collected, 1);
    game.update_health_drops(1., head);
    assert_eq!(game.health, 95.);
    game.health = 100.;
    game.maybe_drop_health(Vec3::new(0., 1., 36.));
    game.update_health_drops(0.5, head);
    assert!(
        game.health_drops[0].is_some(),
        "full HP keeps pickup available"
    );
    game.health = 90.;
    game.update_health_drops(0.01, head);
    assert_eq!(game.health, 100.);
    assert_eq!(game.healed, 35.);
    assert_eq!(game.drops_collected, 2);
}
#[test]
fn health_drops_persist_into_next_wave_expire_and_clear_on_death_or_teardown() {
    let (mut game, mut scene) = recovery_fixture();
    start(&mut game, &mut scene);
    game.kills = 3;
    game.maybe_drop_health(Vec3::new(0., 1., 36.));
    assert_eq!(game.drops_spawned, 1);
    game.wave += 1;
    game.spawn(&mut scene);
    assert!(game.health_drops[0].is_some());
    game.update_health_drops(DROP_LIFETIME, Vec3::new(15., 1.7, 42.));
    game.sync_health_drops(&mut scene);
    assert!(game.health_drops.iter().all(Option::is_none));
    assert!(game
        .health_drop_ids
        .iter()
        .flatten()
        .all(|id| scene.objects()[id].transform.position == HIDDEN));
    game.maybe_drop_health(Vec3::new(0., 1., 36.));
    let ground = game.health_drops[0].unwrap().ground;
    game.health = 80.;
    game.update_health_drops(0.5, ground + Vec3::Y * 6.);
    assert_eq!(game.health, 80., "cannot collect from another floor");
    game.damage(100.);
    assert!(game.health_drops.iter().all(Option::is_none));
    game.update_health_drops(1., ground + Vec3::Y * 1.7);
    assert_eq!(game.health, 0., "pickup never resurrects a dead player");
    game.health = 50.;
    for _ in 0..10 {
        game.maybe_drop_health(Vec3::new(0., 1., 36.));
    }
    assert_eq!(game.health_drops.iter().filter(|d| d.is_some()).count(), 4);
    game.teardown(&mut scene);
    assert!(game.health_drops.iter().all(Option::is_none));
    assert!(game
        .health_drop_ids
        .iter()
        .flatten()
        .all(|id| scene.objects()[id].transform.position == HIDDEN));
    let drops = (3..1000).filter(|k| health_drop_roll(*k)).count();
    assert!(
        (200..400).contains(&drops),
        "deterministic occasional drops, not every enemy"
    );
}

fn training_config(scene: &mut SceneManager, spawn: [f32; 3]) -> Config {
    let mut config = practice_config(scene);
    config.duel = Some(
        serde_json::from_value(json!({
            "warden": scene.add_cube(HIDDEN), "shield": scene.add_cube(HIDDEN),
            "pistol": scene.add_cube(HIDDEN), "pulse": scene.add_cube(HIDDEN),
            "ropes": [scene.add_cube(HIDDEN),scene.add_cube(HIDDEN)],
            "origin": [0.,0.,-5.], "scale":4., "trainingSpawn":spawn
        }))
        .unwrap(),
    );
    config
}

/// Use the actual spawn, boss collider, reticle pitch and input handler.
fn hook_training_boss() -> (Game, SceneManager, Vec3) {
    let mut scene = SceneManager::default();
    let mut game = Game::new(training_config(&mut scene, [0., 0., 11.]), &mut scene).unwrap();
    start(&mut game, &mut scene);
    game.input(
        Input {
            look: Some([0., -248.]),
            hook: Some((0, true)),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let anchor = game.player.hooks[0].unwrap();
    assert!((anchor.z + 1.52).abs() < 0.01 && anchor.y > 12.);
    (game, scene, anchor)
}

#[test]
fn grapple_training_brakes_before_armor_and_second_hook_allows_a_strike() {
    for rate in [60, 72, 90, 120] {
        let (mut game, mut scene, anchor) = hook_training_boss();
        let dt = 1. / rate as f32;
        for hand in 0..=1 {
            if hand == 1 {
                game.input(
                    Input {
                        hook: Some((1, true)),
                        ..Default::default()
                    },
                    &mut scene,
                )
                .unwrap();
                assert!(game.player.hooks[1].is_some());
            }
            let mut settled = Vec3::ZERO;
            for i in 1..=rate * 3 {
                game.tick(&mut scene, dt, None, [None; 2]);
                let p = game.player.position;
                let gap = p.z - anchor.z;
                assert!(
                    gap > if hand == 0 { 3. } else { 1.35 },
                    "gap {gap} at {rate} Hz"
                );
                if i == rate * 2 {
                    settled = p;
                }
                if i > rate * 2 {
                    assert!(p.distance(settled) < 0.02);
                }
            }
            assert!(settled.y > 8.);
        }
        game.strikes[1] += 1;
        game.tick(&mut scene, dt, None, [None; 2]);
        assert_eq!(game.state()["duel"]["hp"], 90);
    }
}

#[test]
fn grapple_training_swing_clears_either_shoulder_then_flies_free() {
    for rate in [60, 72, 90, 120] {
        for side in [-1., 1.] {
            let (mut game, _, anchor) = hook_training_boss();
            let dt = 1. / rate as f32;
            let p = &mut game.player;
            for _ in 0..rate * 6 / 5 {
                p.step(&game.world, dt, [side, 0.], false, false, false, 1.7, None);
            }
            let release = p.position;
            assert!(side * release.x > 6. && release.z < anchor.z + 0.25 && release.y > 4.);
            p.hooks[0] = None;
            for _ in 0..rate / 2 {
                p.step(&game.world, dt, [0.; 2], false, false, false, 1.7, None);
            }
            assert!(p.position.z < -7. && p.position.y < release.y);
            assert_eq!(p.yaw, 0.);
        }
    }
}

#[test]
fn grapple_training_second_catch_during_swing_and_close_retreat() {
    for rate in [60, 72, 90, 120] {
        let (mut game, mut scene, anchor) = hook_training_boss();
        let dt = 1. / rate as f32;
        // Steer on a single line and aim the other hand at another chest
        // plate while moving sideways at full speed.
        for _ in 0..rate * 2 / 3 {
            game.player
                .step(&game.world, dt, [0.72, 0.], false, false, false, 1.7, None);
        }
        let p = &mut game.player;
        assert!(p.position.x > 4.);
        let aim = (anchor + Vec3::X * 2. - p.head(1.7)).normalize();
        p.yaw = (-aim.x).atan2(-aim.z);
        p.pitch = aim.y.asin();
        game.input(
            Input {
                hook: Some((1, true)),
                ..Default::default()
            },
            &mut scene,
        )
        .unwrap();
        let hit = game.player.hooks[1].unwrap();
        assert!((hit.x - 2.).abs() < 0.01);
        let mut min_gap = f32::INFINITY;
        for _ in 0..rate * 2 {
            game.tick(&mut scene, dt, None, [None; 2]);
            min_gap = min_gap.min(game.player.position.z - anchor.z);
        }
        let p = &mut game.player;
        assert!(min_gap > 1.);
        assert!(p.head(1.7).distance((anchor + hit) * 0.5) < 2.45);
        for _ in 0..rate {
            p.step(&game.world, dt, [0., -0.72], false, false, false, 1.7, None);
        }
        assert!(p.position.z - anchor.z > 3.);
        assert!(p.hooks.iter().all(Option::is_some));
    }
}

#[test]
fn grapple_training_has_one_reusable_target_and_no_attack_timer() {
    let mut scene = SceneManager::default();
    let spawn = Vec3::new(0., 0., 11.);
    for invalid in [[0., 0., -5.], [0., 10., 11.]] {
        assert!(Game::new(training_config(&mut scene, invalid), &mut scene).is_err());
    }
    let mut game = Game::new(training_config(&mut scene, spawn.to_array()), &mut scene).unwrap();
    start(&mut game, &mut scene);
    assert!(game.player.position.distance(spawn) < 0.01);
    let status = game.state();
    assert!(status["duel"]["patrol"].is_null());
    assert_eq!(status["duel"]["awake"], true);
    assert_eq!(status["duel"]["windup"], false);
    for _ in 0..300 {
        game.tick(&mut scene, 0.05, None, [None; 2]);
    }
    assert_eq!(game.health, 100.);
    game.player.position.y = -9.;
    game.tick(&mut scene, 0.02, None, [None; 2]);
    assert!(game.player.position.distance(spawn) < 0.01);
    assert_eq!(game.state()["duel"]["falls"], 1);
    game.player.position = Vec3::new(0., 0., -0.7);
    for strike in 1..=11 {
        game.strikes[1] += 1;
        game.tick(&mut scene, 0.02, None, [None; 2]);
        assert_eq!(game.state()["duel"]["hp"], 100 - (strike % 10) * 10);
    }
}

#[cfg(feature = "native-render")]
#[test]
fn grapple_training_xr_both_grips_land_on_the_boss_and_pull_up() {
    let mut scene = SceneManager::default();
    let mut game = Game::new(training_config(&mut scene, [0., 0., 11.]), &mut scene).unwrap();
    start(&mut game, &mut scene);
    game.set_xr(true);
    assert!(game.landing_seal_active());
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let mut hands = std::array::from_fn(|hand| {
        let side = if hand == 0 { -1. } else { 1. };
        let grip = Mat4::from_translation(Vec3::new(side * 0.25, 1.3, -0.36));
        XrGrappleInput {
            grip: Some(grip),
            ray: Some(grip * Mat4::from_rotation_y(-side * 0.17) * Mat4::from_rotation_x(0.82)),
            squeeze: Some(0.),
        }
    });
    let step =
        |game: &mut Game, inputs| game.xr_move_with_grapples(head, None, [0.; 3], 0.025, inputs);
    step(&mut game, hands);
    for hand in &mut hands {
        hand.squeeze = Some(1.);
    }
    step(&mut game, hands);
    let [left, right] = game.player.hooks.map(Option::unwrap);
    assert!(left.x < -1. && right.x > 1.);
    for hit in [left, right] {
        assert!((hit.z + 1.52).abs() < 0.01 && hit.y > 10. && hit.y < 24.4);
    }
    for _ in 0..18 {
        step(&mut game, hands);
    }
    assert!(game.player.position.y > 0.3 && game.player.position.z < 10.);
    hands[0].squeeze = Some(0.);
    step(&mut game, hands);
    assert_eq!(game.player.hooks, [None, Some(right)]);
    hands[1].squeeze = Some(0.);
    step(&mut game, hands);
    assert_eq!(game.player.hooks, [None; 2]);
}

fn duel_fixture() -> (Game, SceneManager) {
    let (mut game, mut scene) = practice_fixture();
    game.duel = Some(duel::Duel::new(duel::Setup {
        #[cfg(feature = "native-render")]
        porcelain: None,
        #[cfg(feature = "native-render")]
        amber: None,
        loadout: Default::default(),
        warden: scene.add_cube(HIDDEN),
        shield: scene.add_cube(HIDDEN),
        pistol: scene.add_cube(HIDDEN),
        pulse: scene.add_cube(HIDDEN),
        ropes: [scene.add_cube(HIDDEN), scene.add_cube(HIDDEN)],
        origin: [0., 0., 26.],
        scale: 1.,
        checkpoints: Vec::new(),
        patrol: None,
        training_spawn: None,
        swing_targets: Vec::new(),
        street_grid: None,
        city_blocks: vec![],
        court: None,
    }));
    start(&mut game, &mut scene);
    (game, scene)
}

#[cfg(feature = "native-render")]
#[test]
fn native_xr_grapples_cast_and_release_each_tracked_hand_independently() {
    let (mut game, mut scene) = duel_fixture();
    game.player.position.y = 6.;
    game.player.yaw = 0.62;
    game.set_xr(true);
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let grips = [
        Mat4::from_translation(Vec3::new(-0.26, 1.18, -0.41)),
        Mat4::from_translation(Vec3::new(0.26, 1.42, -0.38)),
    ];
    let mut samples = std::array::from_fn(|hand| XrGrappleInput {
        grip: Some(grips[hand]),
        ray: Some(
            grips[hand]
                * Mat4::from_rotation_y(if hand == 0 { 0.34 } else { -0.37 })
                * Mat4::from_rotation_x(-0.52),
        ),
        squeeze: Some(0.),
    });
    let step = |game: &mut Game, scene: &mut SceneManager, samples: [XrGrappleInput; 2]| {
        game.xr_move_with_grapples(Some(head), None, [0.; 3], 0.05, samples);
        game.sync_xr_grapples(scene, samples.map(|hand| hand.grip));
    };
    step(&mut game, &mut scene, samples);
    let origin = game.xr_origin;
    let expected = samples.map(|hand| {
        let ray = origin * hand.ray.unwrap();
        let start = ray.w_axis.truncate();
        game.world
            .cast(start, start - 26. * ray.z_axis.truncate())
            .unwrap()
            .point
    });
    for hand in &mut samples {
        hand.squeeze = Some(1.);
    }
    step(&mut game, &mut scene, samples);
    let anchors = game.player.hooks.map(Option::unwrap);
    assert!(anchors[0].distance(anchors[1]) > 1.);
    for (anchor, expected) in anchors.into_iter().zip(expected) {
        assert!(anchor.distance(expected) < 1e-4);
    }
    assert_eq!(game.xr_origin.x_axis, origin.x_axis);

    let ropes = game.duel.as_ref().unwrap().setup.ropes;
    samples[0].grip = Some(grips[0] * Mat4::from_translation(Vec3::Y * 0.15));
    samples[0].ray = Some(grips[0] * Mat4::from_rotation_x(0.6));
    step(&mut game, &mut scene, samples);
    assert_eq!(game.player.hooks, anchors.map(Some));
    for (hand, rope) in ropes.into_iter().enumerate() {
        let expected_base = (game.xr_origin * samples[hand].grip.unwrap())
            .w_axis
            .truncate();
        let transform = scene.objects()[&rope].transform;
        assert!(transform.position.distance(expected_base) < 1e-4);
        assert!((transform.scale.z - anchors[hand].distance(expected_base)).abs() < 1e-4);
    }

    samples[0].squeeze = Some(0.);
    step(&mut game, &mut scene, samples);
    assert_eq!(game.player.hooks, [None, Some(anchors[1])]);
    assert_eq!(scene.objects()[&ropes[0]].transform.position, HIDDEN);
    let position_before_loss = game.player.position;
    let right_ray = samples[1].ray.take();
    step(&mut game, &mut scene, samples);
    assert_eq!(game.player.hooks, [None; 2]);
    assert_eq!(scene.objects()[&ropes[1]].transform.position, HIDDEN);
    let forward = -origin.z_axis.truncate();
    assert!((game.player.position - position_before_loss).dot(forward) > 0.01);
    samples[1].ray = right_ray;
    step(&mut game, &mut scene, samples);
    assert_eq!(game.player.hooks, [None; 2]);

    samples[1].squeeze = Some(0.);
    step(&mut game, &mut scene, samples);
    samples[1].squeeze = Some(1.);
    step(&mut game, &mut scene, samples);
    assert!(game.player.hooks[1].is_some());
    game.reset_xr_grapples(&mut scene);
    assert_eq!(scene.objects()[&ropes[1]].transform.position, HIDDEN);
    step(&mut game, &mut scene, samples);
    assert_eq!(game.player.hooks, [None; 2]);
}

#[test]
fn practice_xr_duel_rebases_grips_and_keeps_encounter_alive() {
    let (mut game, mut scene) = duel_fixture();
    game.player.yaw = 0.6;
    game.player.position.y = -10.;
    game.set_xr(true);
    let local = Mat4::from_translation(Vec3::new(0.18, 1.65, 0.1));
    let grip = Mat4::from_translation(Vec3::new(-0.2, 1.1, -0.5));
    let origin = game.xr_origin;
    let sword = game.config_ids.0[0];
    game.sim_dt = 0.014;
    game.tick(
        &mut scene,
        0.014,
        Some(origin * local),
        [Some(origin * grip), None],
    );
    assert_eq!(game.state()["duel"]["falls"], 1);
    assert_eq!(game.player.position, duel::PRACTICE_SPAWN);
    assert_eq!(game.player.yaw, 0.6);
    assert_eq!(origin.x_axis, game.xr_origin.x_axis);
    let expected = (game.xr_origin * grip).w_axis.truncate();
    assert!(
        scene.objects()[&sword]
            .transform
            .position
            .distance(expected)
            < 1e-4
    );
    let setup = &game.duel.as_ref().unwrap().setup;
    assert_ne!(scene.objects()[&setup.warden].transform.position, HIDDEN);
    assert_eq!(scene.objects()[&setup.shield].transform.position, HIDDEN);
    game.tick(&mut scene, 0.014, Some(game.xr_origin * local), [None; 2]);
    assert_eq!(scene.objects()[&sword].transform.position, HIDDEN);
}

#[test]
fn practice_wave_block_and_death_release_controls() {
    let (mut game, mut scene) = duel_fixture();
    game.input(
        Input {
            swap: Some(0),
            guard: Some(true),
            wake: true,
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let period = |g: &mut Game, s: &mut SceneManager| {
        for _ in 0..250 {
            g.tick(s, 0.02, None, [None; 2]);
        }
    };
    game.player.pitch = 1.35; // Looking up at the seal still blocks a horizontal wave.
    period(&mut game, &mut scene);
    assert_eq!(game.health, 100.);
    game.input(
        Input {
            guard: Some(false),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    for _ in 0..5 {
        period(&mut game, &mut scene);
    }
    assert_eq!((game.health, game.deaths, game.hits), (0., 1, 5));
    game.input(
        Input {
            hook: Some((0, true)),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    assert_eq!(game.player.hooks, [None; 2]);
}

#[test]
fn practice_seal_strike_from_behind() {
    let (mut game, mut scene) = duel_fixture();
    game.player.position = Vec3::new(0., 3.85, 23.5);
    game.player.yaw = std::f32::consts::PI;
    game.input(
        Input {
            slash: Some(1),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    game.tick(&mut scene, 0.015, None, [None; 2]);
    assert_eq!(game.state()["duel"]["hp"], 45);
    game.tick(&mut scene, 0.015, None, [None; 2]);
    assert_eq!(game.state()["duel"]["hp"], 45);
}

#[test]
fn practice_scaled_warden_uses_body_surface_and_scaled_seal() {
    let (mut game, mut scene) = duel_fixture();
    let encounter = game.duel.as_mut().unwrap();
    encounter.setup.scale = 4.;
    let warden = encounter.setup.warden;
    game.player.position = Vec3::new(0., 0., 31.5);
    game.input(
        Input {
            slash: Some(0),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    game.tick(&mut scene, 0.015, None, [None; 2]);
    assert_eq!(game.state()["duel"]["hp"], 90);
    assert_eq!(scene.objects()[&warden].transform.scale, Vec3::splat(4.));

    game.player.position = Vec3::new(0., 20.5, 21.3);
    game.player.yaw = std::f32::consts::PI;
    game.input(
        Input {
            slash: Some(1),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    game.tick(&mut scene, 0.015, None, [None; 2]);
    assert_eq!(game.state()["duel"]["hp"], 35);
}

#[test]
fn practice_falls_restore_the_last_grounded_checkpoint() {
    let (mut game, mut scene) = duel_fixture();
    let setup = &mut game.duel.as_mut().unwrap().setup;
    setup.checkpoints = vec![[4., 0.1, 35.], [8., 0., 29.]];
    setup.prepare_checkpoints(&game.world).unwrap();
    let tick = |g: &mut Game, s: &mut SceneManager| g.tick(s, 0.015, None, [None; 2]);

    game.player.position.y = -8.;
    tick(&mut game, &mut scene);
    assert_eq!(game.player.position, duel::PRACTICE_SPAWN);
    assert_eq!(game.state()["duel"]["checkpoint"], 0);

    assert!(game.player.teleport(&game.world, Vec3::new(4., 1., 35.)));
    tick(&mut game, &mut scene);
    assert_eq!(game.state()["duel"]["checkpoint"], 0);
    assert!(game.player.teleport(&game.world, Vec3::new(4., 0., 33.)));
    tick(&mut game, &mut scene);
    assert_eq!(game.state()["duel"]["checkpoint"], 1);
    assert_eq!(game.state()["duel"]["feedback"], "Záchytný bod uložen");

    assert!(game.player.teleport(&game.world, Vec3::new(8., 0., 29.)));
    tick(&mut game, &mut scene);
    assert_eq!(game.state()["duel"]["checkpoint"], 2);
    game.player.position.y = -8.;
    game.player.hooks[0] = Some(Vec3::new(8., 5., 25.));
    tick(&mut game, &mut scene);
    assert_eq!(game.player.position, Vec3::new(8., 0., 29.));
    assert_eq!(game.player.hooks, [None; 2]);
    assert_eq!(game.state()["duel"]["falls"], 2);
}
#[test]
fn belfry_xr_can_retreat_after_standing_up_under_a_ledge() {
    let (mut game, _) = belfry_fixture();
    game.set_xr(true);
    let mut slab = game.world.mobile.take().unwrap();
    // A wide horizontal overhang. Its lower face is at 1.20 m.
    slab.bounds.min_x = 0.;
    slab.bounds.max_x = 2.;
    slab.bounds.min_y = 1.2;
    slab.bounds.max_y = 2.;
    let z = -5.;
    for p in &mut slab.planes {
        if p.x < 0. {
            p.d = 0.;
        }
        if p.x > 0. {
            p.d = 2.;
        }
        if p.y < 0. {
            p.d = -1.2;
        }
        if p.y > 0. {
            p.d = 2.;
        }
    }
    game.world.body_guard = None;
    game.world.mobile = Some(slab);
    let feet = Vec3::new(0.18, 0., z);
    game.player.position = feet;
    game.xr_origin = Mat4::from_translation(feet);
    assert!(game.world.clear(feet, 1.1) && !game.world.clear(feet, 1.35));
    for n in 0..61 {
        let head = Mat4::from_translation(Vec3::Y * if n == 0 { 1.1 } else { 1.35 });
        game.xr_move(Some(head), None, [-1., 0., 0.], false, 1. / 90.);
    }
    assert!(
        game.player.position.x < -0.5,
        "blocked at {:?}",
        game.player.position
    );
    assert!(game.world.clear(game.player.position, 1.35));
}

#[test]
fn belfry_xr_column_collar_and_wall_escape() {
    let (mut game, _) = belfry_fixture();
    game.set_xr(true);
    for y in [13.49, 13.7, 13.95] {
        assert!(game
            .world
            .cast(Vec3::new(5.2, y, 42.6), Vec3::new(4.1, y, 42.6))
            .is_some());
    }
    let wall = game
        .world
        .cast(Vec3::new(32.5, 4., 19.), Vec3::new(49., 4., 19.))
        .unwrap();
    assert!((wall.point.x - 44.8).abs() < 0.01);
    let rescued = game.world.course_clearance(Vec3::new(0., 2.1, 28.), 1.7);
    assert!(
        (rescued.y - 5.).abs() < 0.01 && game.world.clear(rescued, 1.7),
        "{rescued:?}"
    );
    let inside = Vec3::new(4.74, 9., 42.6);
    assert!(!game.world.clear(inside, 1.65));
    game.player.position = inside;
    game.xr_origin = Mat4::from_translation(inside);
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let ray = Some(
        Mat4::from_translation(Vec3::new(-0.49, 1.3, 0.))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
    );
    game.xr_move(head, ray, [0.; 3], false, 1. / 90.);
    let at_wall = game.player.position;
    assert!(
        at_wall.x > inside.x && game.world.clear(at_wall, 1.65),
        "{at_wall:?}"
    );
    game.player.stamina = 0.;
    game.player.hooks[0] = Some(Vec3::new(4.89, 10.4, 42.6));
    for press in [true, false] {
        game.xr_buttons(press, false);
        game.xr_move(head, ray, [0.; 3], false, 1. / 90.);
    }
    assert_eq!(game.player.jump_count, 1);
    assert_eq!(game.player.hooks, [None; 2]);
    for _ in 0..28 {
        game.xr_move(head, ray, [0.; 3], false, 1. / 90.);
    }
    assert!(
        game.player.position.x > at_wall.x + 0.4 && game.player.position.y > at_wall.y + 0.3,
        "{:?}",
        game.player.position
    );
}
#[cfg(feature = "native-render")]
#[test]
fn belfry_xr_far_cast_cancel_rearm_and_tracking_loss() {
    for rate in [72, 90, 120] {
        let (mut game, _) = belfry_fixture();
        game.set_xr(true);
        let dt = 1. / rate as f32;
        let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
        let p = Vec3::new(0.25, 1.3, -0.4);
        let from = game.player.position + p;
        let ray =
            |at| Some(glam::camera::rh::view::look_at_mat4(p, at - (from - p), Vec3::Y).inverse());
        let edge = game
            .world
            .course_hit(Vec3::new(670., 2., 0.), Vec3::new(-0.2, 0., 0.96f32.sqrt()))
            .unwrap();
        assert!((edge.point.x - 646.).abs() < 0.01);
        let far = ray(Vec3::new(0., 17., -1.52));
        let near = ray(Vec3::new(8.25, 15., 14.5));
        let step = |game: &mut Game, aim, squeeze| {
            let right = XrGrappleInput {
                grip: Some(Mat4::from_translation(p)),
                ray: aim,
                squeeze: Some(squeeze),
            };
            game.xr_move_with_grapples(head, aim, [0.; 3], dt, [XrGrappleInput::default(), right]);
        };
        step(&mut game, far, 0.);
        let at = game.player.xr_hook_target[1].unwrap();
        assert!(from.distance(at) > 30., "{at:?}");
        step(&mut game, far, 1.);
        assert!(game.player.xr_outbound[1].is_some() && game.player.hooks[1].is_none());
        step(&mut game, far, 0.);
        assert!(game.player.xr_outbound[1].is_none() && game.player.returning[1].is_some());
        step(&mut game, far, 0.);
        // Hold the new squeeze before the same chain has finished returning.
        for _ in 0..rate {
            game.player.reel(1, from, dt);
            step(&mut game, far, 1.);
            if game.player.xr_outbound[1].is_some() {
                break;
            }
        }
        let mut frames = 0;
        while game.player.hooks[1].is_none() && frames < rate {
            step(&mut game, near, 1.);
            frames += 1;
        }
        assert!((frames as f32 * dt - (from.distance(at) - 26.) / 232.).abs() <= dt + 0.001);
        assert!(game.player.hooks[1].unwrap().distance(at) < 0.001);
        for _ in 0..rate / 7 {
            step(&mut game, None, 1.);
        }
        assert!(game.player.hooks[1].is_none());
        step(&mut game, near, 1.);
        assert!(game.player.hooks[1].is_none());
        step(&mut game, near, 0.);
        let sky = Some(Mat4::from_translation(p) * Mat4::from_rotation_x(1.55));
        step(&mut game, sky, 1.);
        assert!(game.player.hooks[1].is_none() && game.player.xr_outbound[1].is_none());
        step(&mut game, near, 1.);
        assert!(game.player.hooks[1].is_some());
    }
}

#[cfg(feature = "native-render")]
#[test]
fn belfry_winch_approach_time() {
    for rate in [72, 90, 120] {
        let dt = 1. / rate as f32;
        for dual in [false, true] {
            let (mut game, _) = belfry_fixture();
            game.set_xr(true);
            let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
            let start = game.player.position;
            let mut hands = [-1., 1.].map(|s| {
                let p = Vec3::new(s * 0.25, 1.3, -0.4);
                let to = Vec3::new(s * 8.25, 15., 14.5) - start;
                XrGrappleInput {
                    grip: Some(Mat4::from_translation(p)),
                    ray: Some(glam::camera::rh::view::look_at_mat4(p, to, Vec3::Y).inverse()),
                    squeeze: Some(0.),
                }
            });
            game.xr_move_with_grapples(head, hands[1].ray, [0.; 3], dt, hands);
            hands[0].squeeze = Some(1.);
            if dual {
                hands[1].squeeze = Some(1.);
            }
            let mut arrival = None;
            let mut peak = 0f32;
            for step in 1..=rate * 2 {
                game.xr_move_with_grapples(head, hands[1].ray, [0.; 3], dt, hands);
                peak = peak.max(game.player.flight_speed());
                if game.player.position.distance(start) >= 12. {
                    arrival = Some(step);
                    break;
                }
            }
            let elapsed = arrival.expect("reach the first 12 metres") as f32 * dt;
            eprintln!("winch {rate}Hz dual={dual} first 12m {elapsed:.3}s peak {peak:.1}m/s");
            assert!((0.25..0.31).contains(&elapsed), "first 12m {elapsed} s");
            assert!((90.0..=96.01).contains(&peak));
        }
    }
}

#[cfg(feature = "native-render")]
#[test]
fn belfry_full_winch_stops_outside_facade_and_releases() {
    for rate in [72, 90, 120] {
        let (mut game, mut scene) = belfry_fixture();
        game.set_xr(true);
        let dt = 1. / rate as f32;
        let start = Vec3::new(24.8, 0., 20.);
        game.input(
            Input {
                teleport: Some(start.to_array()),
                ..Default::default()
            },
            &mut scene,
        )
        .unwrap();
        let p = Vec3::new(0.25, 1.3, -0.4);
        let point = Vec3::new(44.8, 6.8, 18.) - start;
        let aim = Some(glam::camera::rh::view::look_at_mat4(p, point, Vec3::Y).inverse());
        let step = |game: &mut Game, squeeze| {
            let hands = [
                XrGrappleInput::default(),
                XrGrappleInput {
                    grip: Some(Mat4::from_translation(p)),
                    ray: aim,
                    squeeze: Some(squeeze),
                },
            ];
            game.xr_move_with_grapples(
                Some(Mat4::from_translation(Vec3::Y * 1.65)),
                aim,
                [0.; 3],
                dt,
                hands,
            );
        };
        step(&mut game, 0.);
        let mut closest = start.x;
        for _ in 0..rate / 2 {
            step(&mut game, 1.);
            let pos = game.player.position;
            assert!(
                pos.x < 44.8 && game.world.clear(pos, 1.65),
                "{rate} Hz at {pos:?}"
            );
            closest = closest.max(pos.x);
        }
        assert!(closest > 43., "{rate} Hz reached x={closest}");
        step(&mut game, 0.);
        assert!(game.player.hooks[1].is_none());
    }
}

#[cfg(feature = "native-render")]
#[test]
fn belfry_hold_to_pull_release_to_retract_independently() {
    let (mut game, _) = belfry_fixture();
    game.set_xr(true);
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let start = game.player.position;
    let at = Vec3::new(8.25, 15., 14.5);
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.25, 1.3, -0.4);
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, at - start, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    let step = |g: &mut Game, h: [XrGrappleInput; 2]| {
        g.xr_move_with_grapples(head, h[1].ray, [0.; 3], 1. / 90., h)
    };
    step(&mut game, hands);
    hands[1].squeeze = Some(1.);
    for _ in 0..6 {
        step(&mut game, hands);
    }
    assert!(game.player.hooks[1].is_some());
    hands[1].squeeze = Some(0.);
    step(&mut game, hands);
    assert!(game.player.hooks[1].is_none() && game.player.returning[1].is_some());
    hands[0].squeeze = Some(1.);
    for _ in 0..28 {
        step(&mut game, hands);
    }
    assert!(game.player.hooks[0].is_some() && game.player.hooks[1].is_none());
    // Release wins on the same frame the controller pose is lost.
    hands[0].squeeze = Some(0.);
    hands[0].ray = None;
    step(&mut game, hands);
    assert!(game.player.hooks[0].is_none() && game.player.returning[0].is_some());
    for _ in 0..100 {
        for h in 0..2 {
            game.player.reel(h, game.player.head(1.35), 1. / 90.);
        }
        step(&mut game, hands);
    }
    assert_eq!(game.player.hooks, [None; 2]);
    assert_eq!(game.player.returning, [None; 2]);
}

fn belfry_fixture() -> (Game, SceneManager) {
    let course: serde_json::Value =
        serde_json::from_str(include_str!("../examples/thalassa/belfry.json")).unwrap();
    let mut scene = SceneManager::default();
    let mut config = training_config(
        &mut scene,
        serde_json::from_value(course["trainingSpawn"].clone()).unwrap(),
    );
    config.shapes = serde_json::from_value(course["shapes"].clone()).unwrap();
    config.duel.as_mut().unwrap().swing_targets =
        serde_json::from_value(course["swingTargets"].clone()).unwrap();
    config.duel.as_mut().unwrap().court = serde_json::from_value(course["court"].clone()).unwrap();
    config.duel.as_mut().unwrap().street_grid =
        serde_json::from_value(course["streetGrid"].clone()).unwrap();
    config.duel.as_mut().unwrap().loadout =
        serde_json::from_str(include_str!("../examples/thalassa/loadouts.json")).unwrap();
    let mut game = Game::new(config, &mut scene).unwrap();
    start(&mut game, &mut scene);
    game.input(
        Input {
            start: true,
            look: Some([0., -90.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    (game, scene)
}

fn course_hook(game: &mut Game, scene: &mut SceneManager, hand: usize, down: bool) {
    game.input(
        Input {
            hook: Some((hand, down)),
            ..Default::default()
        },
        scene,
    )
    .unwrap();
}

#[test]
fn belfry_split_launch_can_transfer_to_the_boss_or_strike_in_flight() {
    for rate in [60, 72, 90, 120] {
        for transfer in [false, true] {
            let (mut game, mut scene) = belfry_fixture();
            let dt = 1. / rate as f32;
            assert_eq!(game.state()["duel"]["assist"], json!([true, true]));
            for hand in 0..2 {
                course_hook(&mut game, &mut scene, hand, true);
                let a = game.player.hooks[hand].unwrap();
                assert!(
                    (a.z - 14.5).abs() < 0.01
                        && (a.y - 15.).abs() < 0.12
                        && (a.x.abs() - 8.25).abs() < 0.15
                );
                assert_eq!(a.x > 0., hand == 1);
            }
            for _ in 0..rate {
                game.tick(&mut scene, dt, None, [None; 2]);
            }
            assert!(
                game.player.position.z < 14.
                    && game.player.position.y > 11.
                    && game.player.flight_speed() > 19.
            );
            for hand in 0..2 {
                course_hook(&mut game, &mut scene, hand, false);
            }
            if transfer {
                game.input(
                    Input {
                        aim: Some(true),
                        ..Default::default()
                    },
                    &mut scene,
                )
                .unwrap();
                for _ in 0..rate / 3 {
                    game.tick(&mut scene, dt, None, [None; 2]);
                }
                assert_eq!(game.time_scale, 0.28);
                assert!(game.player.stamina < 3.6 && game.player.position.z > 10.);
                game.input(
                    Input {
                        aim: Some(false),
                        ..Default::default()
                    },
                    &mut scene,
                )
                .unwrap();
                course_hook(&mut game, &mut scene, 0, true);
                assert!((game.player.hooks[0].unwrap().z + 1.52).abs() < 0.05);
                assert!(!game.player.swinging());
                for _ in 0..rate * 2 {
                    game.tick(&mut scene, dt, None, [None; 2]);
                }
                assert!(game.player.position.z > 0. && game.player.position.z < 4.);
                assert_eq!(game.player.jump_count, 0);
            } else {
                for _ in 0..rate {
                    if game.player.position.z < 0.7 {
                        break;
                    }
                    game.tick(&mut scene, dt, None, [None; 2]);
                }
                assert!(game.player.diving());
                game.strikes[1] += 1;
                game.tick(&mut scene, dt, None, [None; 2]);
                assert_eq!(game.state()["duel"]["hp"], 976);
                for _ in 0..rate / 3 {
                    game.tick(&mut scene, dt, None, [None; 2]);
                    assert!(game.player.position.z + 1.52 > 1.49);
                }
                // The clearance is not an invisible hook target.
                let at = game.state()["duel"]["anchor"][2].as_f64().unwrap();
                assert!((at + 1.52).abs() < 0.01);
            }
        }
    }
}

#[cfg(feature = "native-render")]
#[test]
fn belfry_reel_counts_from_release_grip_before_flight_and_ignores_aim_offset() {
    let (mut game, mut scene) = belfry_fixture();
    game.set_xr(true);
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let grip = Mat4::from_translation(Vec3::new(0.3, 1.35, -0.4));
    let ray = Mat4::from_translation(Vec3::new(0.3, 1.35, -0.65));
    let open = XrGrappleInput {
        grip: Some(grip),
        ray: Some(ray),
        squeeze: Some(0.),
    };
    let hands = [XrGrappleInput::default(), open];
    game.xr_move_with_grapples(Some(head), Some(ray), [0.; 3], 0.01, hands);
    let origin = game.xr_origin;
    game.player.hooks[1] = Some((origin * grip).w_axis.truncate() - Vec3::Z * 10.);
    game.xr_move_with_grapples(Some(head), Some(ray), [0.; 3], 0.01, hands);
    let mut time = 0.;
    for dt in [0.005, 0.052, 0.0055] {
        time += dt;
        let wrist = Mat4::from_translation(Vec3::Z * 96. * time) * origin * grip;
        game.tick(&mut scene, dt, Some(origin * head), [None, Some(wrist)]);
        if 10. - time * 160. > 1e-4 {
            let remaining = game.player.returning[1]
                .unwrap()
                .distance(wrist.w_axis.truncate());
            assert!((remaining - (10. - time * 160.)).abs() < 1e-4);
        }
    }
    assert!(game.player.returning[1].is_none());
}

#[test]
fn belfry_reel_tracks_length_moving_hand_and_blocks_only_the_released_hook() {
    for rate in [60, 72, 90, 120] {
        let dt = 1. / rate as f32;
        let (mut game, mut scene) = belfry_fixture();
        course_hook(&mut game, &mut scene, 0, true);
        let at = game.player.hooks[0].unwrap();
        let socket = |game: &Game| {
            duel::Duel::socket(
                Mat4::from_rotation_translation(
                    Quat::from_rotation_y(game.player.yaw)
                        * Quat::from_rotation_x(game.player.pitch),
                    game.player.head(1.7),
                ),
                0,
            )
        };
        let released_from = socket(&game);
        course_hook(&mut game, &mut scene, 0, false);
        assert_eq!(game.player.returning, [Some(at), None]);
        assert!(!game.player.swinging());
        course_hook(&mut game, &mut scene, 0, true);
        course_hook(&mut game, &mut scene, 1, true);
        assert!(game.player.hooks[0].is_none() && game.player.hooks[1].is_some());
        game.tick(&mut scene, dt, None, [None; 2]);
        let tip = game.player.returning[0].unwrap();
        assert!(
            (at.distance(released_from) - tip.distance(socket(&game)) - 160. * dt).abs() < 0.0001
        );
        course_hook(&mut game, &mut scene, 0, false);
        assert_eq!(game.player.returning[0], Some(tip));
        game.player.reset_input();
        assert_eq!(game.player.returning, [None; 2]);
        // Each hand pays in the same amount of cable per second, even when
        // the grip overtakes the old anchor, strafes or flies away at top speed.
        for velocity in [Vec3::ZERO, Vec3::Z * 96., Vec3::NEG_Z * 96., Vec3::X * 96.] {
            for (hand, length) in [10., 15.].into_iter().enumerate() {
                game.player.hooks[hand] = Some(Vec3::NEG_Z * length);
                game.player.release_hook(hand, Some(Vec3::ZERO));
            }
            for step in 1..=rate / 2 {
                let elapsed = step as f32 * dt;
                let wrist = velocity * elapsed;
                for (hand, length) in [10., 15.].into_iter().enumerate() {
                    game.player.release_hook(hand, Some(wrist));
                    game.player.reel(hand, wrist, dt);
                    let remaining = length - elapsed * 160.;
                    if remaining <= 1e-4 {
                        assert!(game.player.returning[hand].is_none());
                    } else {
                        let tip = game.player.returning[hand].unwrap();
                        assert!((tip - wrist - Vec3::NEG_Z * remaining).length() < 1e-4);
                    }
                }
            }
        }
        course_hook(&mut game, &mut scene, 0, true);
        assert!(game.player.hooks[0].is_some());
    }
}

#[test]
fn belfry_walking_warden_moves_only_body_hooks_and_sends_a_damaging_wave() {
    let (mut game, mut scene) = belfry_fixture();
    let dt = 1. / 72.;
    // Let the first step begin before checking the two different anchor spaces.
    for _ in 0..440 {
        game.tick(&mut scene, dt, None, [None; 2]);
    }
    let origin = |g: &Game| Vec3::from_array(g.duel.as_ref().unwrap().setup.origin);
    let at = origin(&game);
    let hit = |g: &Game, o: Vec3| {
        g.world
            .cast(o + Vec3::new(0., 13., 12.), o + Vec3::Y * 13.)
            .unwrap()
            .point
    };
    assert!(at.z > -5. && (hit(&game, at).z - at.z - 3.48).abs() < 0.01);
    let stone = Vec3::new(-8.25, 15., 14.5);
    let boss = game.duel.as_ref().unwrap().setup.warden;
    let hook = hit(&game, at);
    let local_hook = scene.objects()[&boss]
        .transform
        .model()
        .inverse()
        .transform_point3(hook);
    game.player.hooks = [Some(hook), Some(stone)];
    for _ in 0..24 {
        game.tick(&mut scene, dt, None, [None; 2]);
    }
    let moved = origin(&game);
    assert!(at.distance(moved) > 0.8);
    // The line stays on the same piece of armour, not the next point the
    // old world-space Z ray would strike after the giant rotates.
    let attached = scene.objects()[&boss]
        .transform
        .model()
        .transform_point3(local_hook);
    assert!(game.player.hooks[0].unwrap().distance(attached) < 0.005);
    let centre = moved + Vec3::Y * 13.;
    let surface = game
        .world
        .cast(centre + (attached - centre) * 2., centre)
        .unwrap();
    assert!(surface.point.distance(attached) < 0.005);
    assert_eq!(game.player.hooks[1], Some(stone));
    game.player.reset_input();
    assert!(game.player.teleport(&game.world, Vec3::new(0., 0., 6.)));
    let before = game.health;
    let mut warned = false;
    for _ in 0..490 {
        game.tick(&mut scene, dt, None, [None; 2]);
        warned |= game.state()["duel"]["windup"] == true;
        assert!(game.world.clear(game.player.position, 1.7));
    }
    assert!(warned && game.health < before);
}

#[test]
fn belfry_pursuit_reaches_both_rear_corners_and_rotates_the_whole_target() {
    let (mut game, mut scene) = belfry_fixture();
    let setup = &game.duel.as_ref().unwrap().setup;
    let boss = setup.warden;
    let [l, b, r, f] = setup.court.unwrap();
    // Ground is 20 times the previous 280 x 288 m footprint. The boss
    // stays seven metres inside the perimeter walls in every orientation.
    assert_eq!((r - l + 14.) * (f - b + 14.), 20. * 280. * 288.);
    for side in [-1., 1.] {
        let target = Vec3::new(side * 36., 0., -70.);
        assert!(game.player.teleport(&game.world, target));
        let mut arrived = false;
        for frame in 0..(35 * 72) {
            game.tick(&mut scene, 1. / 72., None, [None; 2]);
            let pose = scene.objects()[&boss].transform;
            let at = pose.position;
            assert!((l..=r).contains(&at.x) && (b..=f).contains(&at.z));
            assert!(game.world.clear(game.player.position, 1.7));
            if frame % 12 == 0 {
                let centre = at + Vec3::Y * 12.;
                let forward = Quat::from_rotation_y(pose.rotation.y) * Vec3::Z;
                let hit = game.world.cast(centre + forward * 6., centre).unwrap();
                assert!((hit.point - (centre + forward * 3.48)).length() < 0.002);
                assert!(hit.normal.dot(forward) > 0.999);
                let guard = centre + forward * 4.5;
                assert!(!game.world.clear(guard, 1.7));
                assert!(game.world.clear(centre + forward * 5.25, 1.7));
                if at.x * side > 25.
                    && at.z < -55.
                    && at.distance(target) < 15.
                    && forward.dot((target - at).normalize()) > 0.95
                {
                    arrived = true;
                    break;
                }
            }
        }
        assert!(
            arrived,
            "target {target:?}, last {:?}",
            scene.objects()[&boss].transform.position
        );
    }
}

#[test]
fn belfry_defeat_lowers_both_armor_proxies_and_keeps_the_court_open() {
    let (mut game, mut scene) = belfry_fixture();
    let at = Vec3::from_array(game.duel.as_ref().unwrap().setup.origin);
    let point = |height| at + Vec3::Y * height;
    assert!(!game.world.clear(point(18.), 1.7));
    assert!(game
        .world
        .cast(point(18.) + Vec3::Z * 9., point(18.))
        .is_some());
    assert!(game.player.teleport(&game.world, Vec3::new(0., 0., 0.1)));
    game.player.pitch = 0.;
    assert_eq!(game.state()["duel"]["hp"], 1000);
    for _ in 0..100 {
        game.strikes[1] += 1;
        game.tick(&mut scene, 1. / 72., None, [None; 2]);
    }
    assert_eq!(game.state()["duel"]["hp"], 0);
    assert_eq!(game.kills, 1);
    assert!(game.world.clear(point(18.), 1.7));
    assert!(game
        .world
        .cast(point(18.) + Vec3::Z * 9., point(18.))
        .is_none());
    let top = game.world.cast(point(25.), point(5.)).unwrap().point.y;
    assert!((top - 24.4 * 0.58).abs() < 0.001);
    assert!(game.world.clear(Vec3::new(0., 9., 88.), 1.7));
}

#[test]
fn belfry_single_hands_clear_their_tower_and_burst_costs_stamina() {
    for hand in 0..2 {
        let (mut game, mut scene) = belfry_fixture();
        course_hook(&mut game, &mut scene, hand, true);
        for i in 1..=90 {
            if i == 12 && hand == 0 {
                game.input(
                    Input {
                        dash: true,
                        ..Default::default()
                    },
                    &mut scene,
                )
                .unwrap();
            }
            game.tick(&mut scene, 1. / 72., None, [None; 2]);
        }
        let p = &game.player;
        assert!(p.position.z < 10. && p.position.y > 8. && p.position.x.abs() > 4.);
        assert_eq!(p.position.x > 0., hand == 1);
        assert_eq!(p.dash_count, u32::from(hand == 0));
        assert_eq!(p.yaw, 0.);
        if hand == 0 {
            assert!(p.stamina < 4.);
        }
    }
}

#[test]
fn belfry_ignores_out_of_reach_and_occluded_targets() {
    let (mut game, mut scene) = belfry_fixture();
    game.duel.as_mut().unwrap().setup.swing_targets = vec![[-10., 16., 11.], [16., 25., -21.]];
    for hand in 0..2 {
        course_hook(&mut game, &mut scene, hand, true);
    }
    assert_eq!(game.player.hooks, [None; 2]);
}

#[test]
fn belfry_fall_restores_launch_and_empty_focus_stays_at_normal_speed() {
    let (mut game, mut scene) = belfry_fixture();
    game.player.position.y = -9.;
    game.player.pitch = -0.8;
    game.tick(&mut scene, 0.02, None, [None; 2]);
    assert_eq!(game.state()["duel"]["assist"], json!([true, true]));
    for hand in 0..2 {
        course_hook(&mut game, &mut scene, hand, true);
    }
    for _ in 0..12 {
        game.tick(&mut scene, 0.02, None, [None; 2]);
    }
    game.input(
        Input {
            aim: Some(true),
            dash: true,
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    game.tick(&mut scene, 0.02, None, [None; 2]);
    assert!(
        game.player.describe()["stamina"]["regenDelay"]
            .as_f64()
            .unwrap()
            > 1.9
    );
    game.player.stamina = 0.;
    for _ in 0..112 {
        game.tick(&mut scene, 0.02, None, [None; 2]);
        assert_eq!(game.time_scale, 1.);
        assert_eq!(game.player.stamina, 0.);
    }
}
