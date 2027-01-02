//! Deterministic native renderer/tracking replay; no headset or OpenXR emulation claim.
use glam::{Mat4, Vec3};
use kristek_rim_native::{
    app::{projection, App},
    content,
};
use std::{error::Error, path::PathBuf};
use webgpu_wasm::render::target::{RenderTarget, RenderView, Viewport};
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    let assets = std::env::var_os("RIM_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/models/rim")
        });
    let read = {
        let assets = assets.clone();
        move |name: &str| std::fs::read(assets.join(name)).map_err(|e| format!("{name}: {e}"))
    };
    if args.iter().any(|a| a == "--xr") {
        return kristek_rim_native::xr::run(read, &mut || true);
    }
    let out = args
        .iter()
        .position(|a| a == "--output")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("output/native-rim"));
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
    #[cfg(feature = "thalassa-mukade")]
    app.content.set_arena_reader(read);
    app.content.game.set_xr(true);
    let thalassa = cfg!(feature = "thalassa");
    let strip = args.iter().any(|s| s == "--collapse-rgba");
    let width: u32 = if strip {
        896
    } else if thalassa {
        1680
    } else if args.iter().any(|a| a == "--look-at-info") {
        1792
    } else {
        640
    };
    let height = if strip {
        936
    } else if thalassa {
        1760
    } else {
        width
    };
    let stride = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Replay eye"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color = target.create_view(&Default::default());
    let (_depth, depth) = webgpu_wasm::render::depth::create(
        &device,
        width,
        height,
        wgpu::TextureFormat::Depth32Float,
    );
    let head = if args.iter().any(|a| a == "--look-at-info") {
        glam::camera::rh::view::look_at_mat4(
            Vec3::new(0., 1.7, 0.),
            kristek_rim_native::info::OFFSET,
            Vec3::Y,
        )
        .inverse()
    } else {
        Mat4::from_translation(Vec3::new(0., 1.7, 0.))
    };
    let fov = openxr::Fovf {
        angle_left: -0.7,
        angle_right: 0.7,
        angle_up: 0.7,
        angle_down: -0.7,
    };
    let replay_view =
        thalassa.then(|| std::env::var("THALASSA_VIEW").unwrap_or_else(|_| "bridge".into()));
    #[cfg(feature = "thalassa")]
    {
        let teleport = match replay_view.as_deref() {
            Some("ronin") => Some([-1.2, 0., 40.95]),
            Some("fire") => Some([0., 0., 28.]),
            Some("hunter") => Some([4., 0., 18.7]),
            Some("court") => Some([0., 0., -5.]),
            #[cfg(feature = "thalassa-mukade")]
            Some(
                view @ ("city" | "city-roof" | "city-break" | "city-rubble" | "city-cut"
                | "cathedral"),
            ) => {
                use kristek_rim_native::xr::HostApp;
                // Exercise the same left-X transitions and GPU registrations as
                // the headset, including switching from city into the nave.
                let switches = if view == "cathedral" { 2 } else { 1 };
                for _ in 0..switches {
                    for down in [false].into_iter().chain([true; 74]).chain([false]) {
                        app.route_input(Some(down), Some(head), 1. / 90.)?;
                    }
                    let started = std::time::Instant::now();
                    while app.content.arena_switch_pending() {
                        if started.elapsed() > std::time::Duration::from_secs(60) {
                            return Err("arena loading timed out".into());
                        }
                        app.progress_arena(Some(head))?;
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                }
                match replay_view.as_deref() {
                    Some("city-cut") => Some([18., 0., -23.]),
                    Some("city-break" | "city-rubble") => Some([78., 0., 78.]),
                    _ => None,
                }
            }
            Some("bridge" | "hooks" | "edge" | "down") => None,
            _ => return Err("unknown THALASSA_VIEW".into()),
        };
        app.content.game.input(
            webgpu_wasm::rim_game::Input {
                teleport,
                ..Default::default()
            },
            &mut app.renderer.scene,
        )?;
    }
    let mut tracking_recovery = false;
    for frame in 0..8 {
        let hands = if frame == 3 {
            [None; 2]
        } else {
            [
                Some(Mat4::from_translation(Vec3::new(-0.25, 1.25, -0.4))),
                Some(Mat4::from_translation(Vec3::new(0.25, 1.25, -0.4))),
            ]
        };
        app.tick_xr(1. / 72., Some(head), hands, hands[1], [0.; 3], false, false)?;
        if frame == 4 {
            tracking_recovery =
                app.content.player.hand(0).is_some() && app.content.player.hand(1).is_some();
        }
    }
    if args.iter().any(|a| a == "--look-at-info") {
        // Readability capture: tracked hands already passed recovery checks;
        // hide equipment now so a sword cannot occlude the diagnostics glyphs.
        app.tick_xr(1. / 72., Some(head), [None; 2], None, [0.; 3], false, false)?;
    }
    #[cfg(feature = "thalassa")]
    if replay_view.as_deref() == Some("hooks") {
        grapple_replay(&mut app, head)?;
    }
    #[cfg(feature = "thalassa-mukade")]
    if let Some(view @ ("city-break" | "city-rubble" | "city-cut")) = replay_view.as_deref() {
        // Follow a real chase into a street. Capture relative to first contact,
        // so timing edits to the boss don't turn the replay into an idle view.
        let age = std::env::var("THALASSA_CAPTURE_AGE")
            .ok()
            .map(|value| value.parse::<usize>())
            .transpose()?
            .unwrap_or(if view == "city-break" { 32 } else { 175 });
        let mut contact = None;
        for frame in 0..(900 + age) {
            app.tick_xr(1. / 90., Some(head), [None; 2], None, [0.; 3], false, false)?;
            if contact.is_none() && frame % 5 == 0 && {
                let duel = &app.content.game.state()["duel"];
                if view == "city-cut" {
                    duel["cityCut"].is_array()
                } else {
                    duel["destroyedBlocks"].as_u64().unwrap_or_default() > 0
                }
            } {
                contact = Some(frame);
            }
            if contact.is_some_and(|start| frame - start >= age) {
                break;
            }
        }
        if contact.is_none() {
            return Err("No city impact during pursuit".into());
        }
    }
    let render_target = &RenderTarget {
        color: &color,
        depth: &depth,
        material_mask: false,
        auxiliary: None,
        color_format: format,
        depth_format: wgpu::TextureFormat::Depth32Float,
        width,
        height,
        viewport: Viewport::full(width, height),
        color_load: wgpu::LoadOp::Load,
        depth_load: wgpu::LoadOp::Clear(1.),
        depth_store: wgpu::StoreOp::Discard,
    };
    let render_eye = |app: &mut App, eye: u32| -> Result<(), String> {
        // Keep the same simulation while checking depth ties below the bridge.
        let camera = match replay_view.as_deref() {
            #[cfg(feature = "thalassa-mukade")]
            Some("city-cut") => glam::camera::rh::view::look_at_mat4(
                Vec3::new(9., 14., -47.),
                Vec3::new(-12., 9., -21.),
                Vec3::Y,
            )
            .inverse(),
            #[cfg(feature = "thalassa-mukade")]
            Some("city-break" | "city-rubble") => glam::camera::rh::view::look_at_mat4(
                Vec3::new(48., 20., -8.),
                Vec3::new(29., 8., 26.),
                Vec3::Y,
            )
            .inverse(),
            #[cfg(feature = "thalassa-mukade")]
            Some("city-roof") => {
                Mat4::from_translation(Vec3::new(0., 33., 43.))
                    * Mat4::from_rotation_y(-0.25)
                    * Mat4::from_rotation_x(-0.34)
            }
            Some("down") => {
                Mat4::from_translation(Vec3::new(0., 1.7, 37.)) * Mat4::from_rotation_x(-1.05)
            }
            Some("edge") => {
                Mat4::from_translation(Vec3::new(-4.2, 1.7, 31.))
                    * Mat4::from_rotation_y(0.45)
                    * Mat4::from_rotation_x(-0.88)
            }
            _ => app.content.game.xr_origin * head,
        };
        let world = camera
            * Mat4::from_translation(Vec3::new(if eye == 0 { -0.032 } else { 0.032 }, 0., 0.));
        let view = RenderView {
            view_projection: projection(
                fov,
                0.08,
                if cfg!(feature = "thalassa-belfry") {
                    2520.
                } else {
                    350.
                },
            ) * world.inverse(),
            camera_position: world.w_axis.truncate(),
        };
        app.render(view, &render_target, eye + 1)
    };
    if args.iter().any(|a| a == "--time-stereo") {
        // Synchronized throughput, including simulation, host work and GPU.
        // Identical tracking samples and simulation ticks. No OpenXR compositor.
        let mut batches = Vec::new();
        let hands = [-0.25, 0.25].map(|x| Some(Mat4::from_translation(Vec3::new(x, 1.25, -0.4))));
        for batch in 0..6 {
            let start = std::time::Instant::now();
            for _ in 0..40 {
                app.tick_xr(1. / 72., Some(head), hands, hands[1], [0.; 3], false, false)?;
                render_eye(&mut app, 0)?;
                render_eye(&mut app, 1)?;
            }
            device.poll(wgpu::PollType::wait_indefinitely())?;
            if batch > 0 {
                batches.push(start.elapsed().as_secs_f64() * 1000. / 40.);
            }
        }
        let timing = serde_json::json!({"backend": format!("{:?}",info.backend),"adapter":info.name,"host":"native offscreen stereo, wall clock","openxrRuntime":false,"view":replay_view,"width":width,"height":height,"warmupPairs":40,"pairsPerBatch":40,"msPerPair":batches,"game": app.content.game.state()});
        std::fs::write(out.join("timing.json"), serde_json::to_vec_pretty(&timing)?)?;
        eprintln!("Offscreen stereo ms/pair {batches:?}");
        return Ok(());
    }
    let mut pixels = Vec::new();
    for frame in 0..if strip { 60 } else { 2 } {
        let eye = if strip { 0 } else { frame };
        if strip && frame > 0 {
            for _ in 0..3 {
                app.tick_xr(1. / 90., Some(head), [None; 2], None, [0.; 3], false, false)?;
            }
        }
        render_eye(&mut app, eye)?;
        let bytes = (stride * height) as u64;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Replay readback"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let (send, recv) = std::sync::mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = send.send(result);
            });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        recv.recv()??;
        let data: Vec<u8> = buffer
            .slice(..)
            .get_mapped_range()?
            .chunks_exact(stride as usize)
            .flat_map(|row| row[..width as usize * 4].iter().copied())
            .collect();
        buffer.unmap();
        if strip {
            use std::io::Write;
            std::io::stdout().lock().write_all(&data)?;
            continue;
        }
        let file =
            std::fs::File::create(out.join(if eye == 0 { "left.png" } else { "right.png" }))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&data)?;
        pixels.push(data);
    }
    if strip {
        return Ok(());
    }
    let different = pixels[0]
        .chunks_exact(4)
        .zip(pixels[1].chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    let unique = pixels[0]
        .chunks_exact(4)
        .map(|p| [p[0], p[1], p[2]])
        .collect::<std::collections::HashSet<_>>()
        .len();
    if different < 10000 || unique < 1000 || !tracking_recovery {
        return Err("Native replay did not produce valid stereo/tracking evidence".into());
    }
    let report = serde_json::json!({"status":"PASS","host":"native offscreen replay","backend":format!("{:?}",info.backend),"adapter":info.name,"stereoDifferentPixels":different,"uniqueColors":unique,"sceneModelRoots":app.renderer.scene.models().len(),"renderer":app.renderer.debug_values(),"trackingLossRecovery":tracking_recovery,"game":app.content.game.state(),"physicalQuest":if cfg!(target_os="android") { None } else { Some(false) },"thalassaView":replay_view,"width":width,"height":height,"openxrRuntime":false,"assets":assets,"background":content::background()});
    std::fs::write(out.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
    eprintln!(
        "Native replay PASS: {unique} colors, {different} stereo pixels; {}",
        out.display()
    );
    Ok(())
}

/// Inject controller samples only in the offscreen diagnostic executable.
/// Aim at the two stone towers flanking the spawn bridge, then release one
/// squeeze and simulate tracking loss on the other hand.
#[cfg(feature = "thalassa")]
fn grapple_replay(app: &mut App, head: Mat4) -> Result<(), String> {
    use webgpu_wasm::{frame_input::FrameInput, rim_game::XrGrappleInput};
    let start = app.content.game.player.position;
    let mut samples = [-1., 1.].map(|side| {
        let from = Vec3::new(side * 0.32, 1.28, -0.4);
        let target = Vec3::new(side * 6.4, 6.0, 33.) - start;
        let ray = glam::camera::rh::view::look_at_mat4(from, target, Vec3::Y).inverse();
        XrGrappleInput {
            ray: Some(ray),
            grip: Some(ray),
            squeeze: Some(0.),
        }
    });
    let step = |app: &mut App, samples: [XrGrappleInput; 2]| {
        app.tick_xr_with_grapples(
            FrameInput {
                dt: 1. / 72.,
                head: Some(head),
                hands: samples.map(|h| h.grip),
                rays: samples.map(|h| h.ray),
                ..Default::default()
            },
            samples,
        )
    };
    step(app, samples)?;
    for s in &mut samples {
        s.squeeze = Some(1.);
    }
    for _ in 0..15 {
        step(app, samples)?;
    }
    let [Some(a), Some(b)] = app.content.game.player.hooks else {
        return Err("failed to hook both bridge towers".into());
    };
    if a.x > -5.
        || b.x < 5.
        || a.y < 3.
        || b.y < 3.
        || app.content.game.player.position.z >= start.z - 0.1
    {
        return Err(format!("invalid bridge pull {a} {b}"));
    }
    samples[0].squeeze = Some(0.);
    step(app, samples)?;
    if app.content.game.player.hooks != [None, Some(b)] {
        return Err("grapple release affected wrong hand".into());
    }
    let right = samples[1];
    samples[1] = Default::default();
    step(app, samples)?;
    if app.content.game.player.hooks != [None, None] {
        return Err("grapple survived tracking loss".into());
    }
    samples[1] = right;
    step(app, samples)?;
    if app.content.game.player.hooks != [None, None] {
        return Err("grapple fired on reacquisition".into());
    }
    for s in &mut samples {
        s.squeeze = Some(0.);
    }
    step(app, samples)?;
    for s in &mut samples {
        s.squeeze = Some(1.);
    }
    step(app, samples)?;
    if app.content.game.player.hooks.iter().any(Option::is_none) {
        return Err("failed to rearm grapples".into());
    }
    eprintln!(
        "XR sample replay PASS: anchors {a}, {b}, start {start}, end {}",
        app.content.game.player.position
    );
    Ok(())
}
