use glam::{Mat4, Vec3};
use kristek_rim_native::app::App;
use std::{error::Error, path::PathBuf};
use webgpu_wasm::{
    render::target::{RenderTarget, RenderView, Viewport},
    rim_game::Input,
};
const HZ: i32 = 144;
const START: i32 = -72;
const STEP: f32 = 1. / HZ as f32;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn step(app: &mut App, i: i32, transfer: bool, arc: bool) -> Result<()> {
    let game = &mut app.content.game;
    let scene = &mut app.renderer.scene;
    if arc && (74..=330).contains(&i) {
        let p = &game.player;
        let delta = Vec3::new(0., 25.7, -4.) - p.head(1.7);
        let yaw = (-delta.x).atan2(-delta.z);
        let pitch = (delta.y / delta.length()).asin();
        let k = 0.052 / 0.003;
        game.input(
            Input {
                look: Some([(p.yaw - yaw) * k, (p.pitch - pitch) * k]),
                ..Default::default()
            },
            scene,
        )?;
    }
    let mut press = |input: Input| game.input(input, scene);
    let mut hook = |hand, on| {
        press(Input {
            hook: Some((hand, on)),
            ..Default::default()
        })
    };
    if arc {
        match i {
            0 => hook(0, true)?,
            175 => hook(0, false)?,
            180 => hook(1, true)?,
            212 => hook(0, true)?,
            _ => {}
        }
    } else {
        match i {
            0 => {
                hook(0, true)?;
                hook(1, true)?;
            }
            144 => {
                hook(0, false)?;
                hook(1, false)?;
            }
            166 if transfer => hook(0, true)?,
            187 if transfer => hook(1, true)?,
            _ => {}
        }
    }
    if i == if arc {
        344
    } else if transfer {
        310
    } else {
        241
    } {
        press(Input {
            slash: Some(1),
            ..Default::default()
        })?;
    }
    let dt = game.tick(scene, STEP, None, [None; 2]);
    app.content.sync_thalassa(scene);
    app.renderer.advance_scene_with_elapsed(STEP, dt);
    Ok(())
}

pub fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let assets =
        PathBuf::from(std::env::var_os("RIM_ASSETS").ok_or("Set RIM_ASSETS to examples/thalassa")?);
    let read = |name: &str| std::fs::read(assets.join(name)).map_err(|e| format!("{name}: {e}"));
    let out = PathBuf::from(
        std::env::var_os("RIM_MOTION_OUT").unwrap_or_else(|| "output/thalassa-web/motion".into()),
    );
    let (arc, transfer) = match args.get(1).map(String::as_str) {
        Some("arc") => (true, false),
        Some("catch") => (false, true),
        Some("dive" | "switch" | "helmet" | "march" | "panorama" | "gates" | "weave") | None => {
            (false, false)
        }
        _ => {
            return Err(
                "Expected dive, arc, catch, switch, helmet, gates, weave march or panorama".into(),
            )
        }
    };
    std::fs::create_dir_all(&out)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    let info = adapter.get_info();
    eprintln!("Native GPU: {} / {:?}", info.name, info.backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("Rim native replay"),
        ..Default::default()
    }))?;
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let mut app = App::new(device.clone(), queue.clone(), format, &read)?;
    // The short camera takes begin at the inner gate. The long takes use the
    // same southern default as the standalone game.
    if !matches!(args.get(1).map(String::as_str), Some("gates" | "weave")) {
        let map: serde_json::Value = serde_json::from_slice(&read("belfry.json")?)?;
        app.content.game.input(
            Input {
                teleport: Some(serde_json::from_value(map["trainingSpawn"].clone())?),
                ..Default::default()
            },
            &mut app.renderer.scene,
        )?;
    }
    if let Some(mode @ ("panorama" | "march")) = args.get(1).map(String::as_str) {
        return transfer::panorama(app, &out, mode == "march");
    }
    if let Some(shot @ ("switch" | "helmet" | "gates" | "weave")) = args.get(1).map(String::as_str)
    {
        return transfer::render(app, &out, shot, args.iter().any(|a| a == "--check"));
    }
    let file = out.join(if arc {
        "oblouk.mp4"
    } else if transfer {
        "oci.mp4"
    } else {
        "nalet.mp4"
    });
    let mut capture = capture::Capture::new(device, queue, &file, 36)?;
    let aspect = capture::WIDTH as f32 / capture::HEIGHT as f32;
    let end = if arc {
        408
    } else if transfer {
        378
    } else {
        310
    };
    let mut actor = if transfer {
        None
    } else {
        Some(acrobat::Actor::load(&mut app, &out, end, arc, false, None)?)
    };
    for i in START..=end {
        step(&mut app, i, transfer, arc)?;
        let hooks = app.content.game.player.hooks;
        if i == 0 {
            assert!(hooks[0].is_some_and(|p| p.x < 0. && p.z > 0.));
            assert_eq!(hooks[1].is_some_and(|p| p.x > 0. && p.z > 0.), !arc);
        }
        if i == if arc { 175 } else { 144 } {
            assert_eq!(hooks, [None; 2]);
        }
        if i == if arc { 212 } else { 187 } && (arc || transfer) {
            assert!(hooks.iter().all(|hook| hook.is_some_and(|p| p.z < 0.)));
        }
        if i % 2 != 0 {
            continue;
        }
        let (view_projection, camera_position) = app.content.game.camera(aspect);
        let view = if let Some(a) = actor.as_mut() {
            a.frame(&mut app, i, aspect)?
        } else {
            RenderView {
                view_projection,
                camera_position,
            }
        };
        app.renderer.finish_scene_updates();
        capture.frame(&mut app, view)?;
        if i % 48 == 0 {
            eprintln!("frame {i}");
        }
    }
    capture.finish()?;
    let hp = app.content.game.state()["duel"]["hp"].as_i64().unwrap();
    eprintln!("{} HP {hp}", file.display());
    assert_eq!(hp, if transfer || arc { 90 } else { 76 });
    std::fs::write(out.join("index.html"), include_str!("player.html"))?;
    Ok(())
}
#[path = "capture.rs"]
mod capture;

#[path = "acrobat.rs"]
mod acrobat;

#[path = "transfer.rs"]
mod transfer;
