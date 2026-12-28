//! Exercise real native hand input, scene and both eye slots with synthetic poses.
use glam::{Mat4, Vec3};
use kristek_karambol::Karambol;
use kristek_rim_native::xr::{FrameInput, HostApp};
use std::{error::Error, fs, path::PathBuf};
use webgpu_wasm::render::target::{RenderTarget, RenderView, Viewport};
const WIDTH: u32 = 1536;
const HEIGHT: u32 = 1344;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
fn target(
    device: &wgpu::Device,
    label: &'static str,
) -> (
    wgpu::Texture,
    wgpu::TextureView,
    wgpu::Texture,
    wgpu::TextureView,
) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color.create_view(&Default::default());
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("probe eye depth"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&Default::default());
    (color, color_view, depth, depth_view)
}

fn view(eye: usize, side: f32, pitch: f32, origin: Mat4) -> RenderView {
    let eye_offset = if eye == 0 { -0.032 } else { 0.032 };
    let pos = origin.transform_point3(Vec3::new(side + eye_offset, 1.60, 0.));
    let f = 1. / 0.685_f32.tan();
    let projection = Mat4::from_cols_array(&[
        f * HEIGHT as f32 / WIDTH as f32,
        0.,
        0.,
        0.,
        0.,
        f,
        0.,
        0.,
        0.,
        0.,
        -1.0004,
        -1.,
        0.,
        0.,
        -0.040016,
        0.,
    ]);
    let camera = origin
        * Mat4::from_translation(Vec3::new(side + eye_offset, 1.60, 0.))
        * Mat4::from_rotation_y(side.atan2(1.74))
        * Mat4::from_rotation_x(pitch);
    RenderView {
        view_projection: projection * camera.inverse(),
        camera_position: pos,
    }
}

fn capture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    path: &PathBuf,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let row = WIDTH * 4;
    let padded =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe eye readback"),
        size: padded as u64 * HEIGHT as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(HEIGHT),
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buf.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let mapped = buf.slice(..).get_mapped_range()?;
    let rgba = (0..HEIGHT as usize)
        .flat_map(|y| {
            mapped[y * padded as usize..y * padded as usize + row as usize]
                .chunks_exact(4)
                .flat_map(|p| p.iter().copied())
        })
        .collect::<Vec<_>>();
    drop(mapped);
    buf.unmap();
    let file = fs::File::create(path)?;
    let mut encoder = png::Encoder::new(file, WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba)?;
    Ok(rgba)
}

// Synthetic OpenXR order, including knuckles and tips to exercise the exact
// optical path used by the headset. No trigger or controller poses supplied.
fn optical_hand(left: bool, z: f32, closed: bool) -> kristek_rim_native::xr::FingerJoints {
    let side = if left { -1. } else { 1. };
    let center = Vec3::new(0., 0.81075, z);
    let at = |x: f32, y: f32, z: f32| Some(center + Vec3::new(x * side, y, z));
    let mut j = [None; 26];
    j[0] = Some(center);
    j[1] = at(0.055, 0.008, 0.05);
    j[2] = at(0.015, 0., 0.024);
    j[3] = at(-0.012, 0.004, -0.002);
    j[4] = at(-0.019, 0., -0.032);
    for f in 0..4 {
        let x = 0.014 + f as f32 * 0.020;
        let i = 6 + 5 * f;
        j[i] = at(x, -0.004, 0.016);
        j[i + 1] = at(x, 0., -0.033);
        j[i + 2] = at(x, -0.003, -0.061);
        j[i + 3] = at(x, -0.024, -0.071);
        j[i + 4] = at(x, -0.036, -0.052);
    }
    let half = if closed { 0.009 } else { 0.032 };
    j[5] = at(-half, 0., -0.05);
    j[10] = at(half, 0., -0.05);
    j
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../../output/karambol"));
    fs::create_dir_all(&out)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))?;
    eprintln!("Stereo preview on {}", adapter.get_info().name);
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;
    let mut app = Karambol::new(device.clone(), queue.clone())?;
    let (texture, color, _depth_tex, depth) = target(&device, "carom");
    let draw = |app: &mut Karambol, name: &str, side: f32| -> Result<(), Box<dyn Error>> {
        for eye in 0..2 {
            app.render(
                view(
                    eye,
                    side,
                    if name == "hands-grip" { -1.02 } else { -0.355 },
                    if name.starts_with("hands-") {
                        app.reference() * Mat4::from_translation(Vec3::Y * -0.25)
                    } else if name == "recentered" {
                        app.reference()
                            * Mat4::from_translation(Vec3::new(0.6, 0., 0.4))
                            * Mat4::from_rotation_y(1.1)
                    } else {
                        app.reference()
                    },
                ),
                &RenderTarget {
                    color: &color,
                    material_mask: false,
                    auxiliary: None,
                    depth: &depth,
                    color_format: FORMAT,
                    depth_format: wgpu::TextureFormat::Depth32Float,
                    width: WIDTH,
                    height: HEIGHT,
                    viewport: Viewport::full(WIDTH, HEIGHT),
                    color_load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    depth_load: wgpu::LoadOp::Clear(1.),
                    depth_store: wgpu::StoreOp::Discard,
                },
                eye as u32 + 1,
            )?;
            capture(
                &device,
                &queue,
                &texture,
                &out.join(format!("{name}-{eye}.png")),
            )?;
        }
        Ok(())
    };
    if std::env::var_os("KARAMBOL_LIVE_ONLY").is_some() {
        let sample = |app: &mut Karambol, t: f32, grips: [f32; 2]| {
            app.set_squeeze(grips);
            app.tick_input(FrameInput {
                dt: 1. / 90.,
                head: Some(Mat4::from_translation(Vec3::Y * 1.35)),
                hands: [
                    Some(Mat4::from_translation(Vec3::new(0., 0.81075, -0.54825))),
                    Some(Mat4::from_translation(Vec3::new(0., 0.81075, -0.02825 - t))),
                ],
                ..Default::default()
            })
        };
        for _ in 0..40 {
            sample(&mut app, 0., [0.; 2])?;
        }
        draw(&mut app, "take", 0.)?;
        for _ in 0..8 {
            sample(&mut app, 0., [0., 1.])?;
        }
        for _ in 0..8 {
            sample(&mut app, 0., [1.; 2])?;
        }
        draw(&mut app, "hands-live", 0.30)?;
        for i in 1..=10 {
            sample(&mut app, -0.01 * i as f32, [1.; 2])?;
        }
        draw(&mut app, "hands-grip", 0.12)?;
        assert_eq!(app.game().shots, 0);
        for i in 1..=10 {
            sample(&mut app, -0.1 + 0.02 * i as f32, [1.; 2])?;
        }
        assert_eq!(app.game().shots, 1);
        draw(&mut app, "hands-follow", 0.30)?;
        for _ in 0..900 {
            sample(&mut app, 0., [0.; 2])?;
            if app.game().score == 1 {
                break;
            }
        }
        assert_eq!((app.game().shots, app.game().score), (1, 1));
        eprintln!("PASS side grips only, both hands, stroke without triggers, contact, score");
        return Ok(());
    }
    if let Some(mode) = std::env::var_os("KARAMBOL_JUMP_ONLY") {
        let hands = mode == "hands";
        let scoop = mode == "scoop";
        let pitch = if scoop { 0_f32 } else { 55_f32.to_radians() };
        let axis = Vec3::new(0., -pitch.sin(), -pitch.cos());
        let sample = |app: &mut Karambol, travel: f32, held: bool, locked: bool| {
            let front = Vec3::new(0., 0.81075, -0.87) - axis * (0.24 + 0.045 + 0.03675);
            let back = front - axis * (0.42 - travel);
            let mut input = FrameInput {
                dt: 1. / 90.,
                head: Some(Mat4::from_translation(Vec3::Y * 1.52)),
                ..Default::default()
            };
            if hands {
                let mut right = optical_hand(false, back.z, held);
                for point in right.iter_mut().flatten() {
                    point.y += back.y - 0.81075;
                }
                let mut left = optical_hand(true, front.z + 0.05, locked);
                for point in left.iter_mut().flatten() {
                    point.y += front.y - 0.81075;
                }
                app.set_fingers([Some(left), Some(right)]);
            } else {
                input.hands = [
                    Some(Mat4::from_translation(front)),
                    Some(Mat4::from_translation(back)),
                ];
                if mode == "grips" {
                    app.set_squeeze([locked as u8 as f32, held as u8 as f32]);
                } else {
                    input.triggers = [true, locked];
                }
                if scoop && held {
                    input.axes[1] = 1.;
                }
            }
            app.tick_input(input)
        };
        for _ in 0..40 {
            sample(&mut app, 0., false, false)?;
        }
        for _ in 0..20 {
            sample(&mut app, 0., true, false)?;
        }
        let prefix = if mode == "grips" {
            "grips-hop"
        } else if hands {
            "hands-hop"
        } else if scoop {
            "scoop"
        } else {
            "jump"
        };
        draw(&mut app, &format!("{prefix}-aim"), 0.25)?;
        for _ in 0..10 {
            sample(&mut app, 0., true, true)?;
        }
        for i in 1..=10 {
            sample(&mut app, -0.01 * i as f32, true, true)?;
        }
        for i in 1..=5 {
            sample(&mut app, -0.10 + 3.5 * i as f32 / 90., true, true)?;
        }
        assert_eq!(app.game().shots, 1);
        let mut peak = 0_f32;
        let mut land = 0_f32;
        for i in 0..65 {
            sample(&mut app, 0., false, false)?;
            peak = peak.max(app.game().height[0]);
            land = land.max(app.game().landing);
            if i == if scoop { 6 } else { 9 } {
                draw(&mut app, prefix, 0.32)?;
            }
        }
        assert!(peak > if scoop { 0.02 } else { 0.0615 });
        assert!(land > 0.6 && app.game().height[0] == 0.);
        eprintln!("PASS {prefix}, peak {peak:.5} m, landing {land:.4} m/s");
        return Ok(());
    }
    if std::env::var_os("KARAMBOL_OPTICAL_ONLY").is_some() {
        let sample = |app: &mut Karambol, z: f32, l: bool, r: bool, missing: bool| {
            app.set_fingers([
                Some(optical_hand(true, -0.49825, l)),
                (!missing).then(|| optical_hand(false, z - 0.13825, r)),
            ]);
            app.tick_input(FrameInput {
                dt: 1. / 90.,
                head: Some(Mat4::from_translation(Vec3::Y * 1.35)),
                ..Default::default()
            })
        };
        for _ in 0..40 {
            sample(&mut app, 0., false, false, false)?;
        }
        draw(&mut app, "hands-open", 0.)?;
        for _ in 0..15 {
            sample(&mut app, 0., false, true, false)?;
        }
        draw(&mut app, "hands-aim", 0.)?;
        for _ in 0..7 {
            sample(&mut app, 0., true, true, false)?;
        }
        for i in 1..=8 {
            sample(&mut app, i as f32 * 0.011, true, true, false)?;
        }
        draw(&mut app, "hands-draw", 0.30)?;
        draw(&mut app, "hands-grip", 0.)?;
        sample(&mut app, 0., true, true, true)?;
        for _ in 0..12 {
            sample(&mut app, -0.08, true, true, false)?;
        }
        assert_eq!(app.game().shots, 0);
        for _ in 0..6 {
            sample(&mut app, 0., false, false, false)?;
        }
        for _ in 0..10 {
            sample(&mut app, 0., false, true, false)?;
        }
        for _ in 0..10 {
            sample(&mut app, 0., true, true, false)?;
        }
        for i in 1..=9 {
            sample(&mut app, i as f32 / 90., true, true, false)?;
        }
        for i in 1..=12 {
            sample(&mut app, 0.1 - i as f32 * 0.02, true, true, false)?;
        }
        assert_eq!(app.game().shots, 1);
        for _ in 0..1800 {
            sample(&mut app, 0., true, true, false)?;
            if app.game().score == 1 {
                break;
            }
        }
        assert_eq!((app.game().shots, app.game().score), (1, 1));
        draw(&mut app, "hands-point", 0.)?;
        eprintln!(
            "PASS optical-only grip, arm, loss cancellation, fresh pinch, single shot and score"
        );
        return Ok(());
    }
    let frame = |z: f32, trigger: bool| FrameInput {
        dt: 1. / 90.,
        head: Some(Mat4::from_translation(Vec3::Y * 1.6)),
        hands: [
            Some(Mat4::from_translation(Vec3::new(0.1, 0.88, -0.65))),
            Some(Mat4::from_translation(Vec3::new(0.1, 0.91, z))),
        ],
        triggers: [true, trigger],
        ..Default::default()
    };
    for _ in 0..30 {
        app.tick_input(frame(0., false))?;
    }
    draw(&mut app, "bridge", 0.)?;
    app.tick_input(FrameInput {
        axes: [0.6, -0.8, 0.],
        ..frame(0., false)
    })?;
    draw(&mut app, "spin", 0.)?;
    app.tick_input(FrameInput {
        triggers: [false; 2],
        ..frame(0., false)
    })?;
    draw(&mut app, "ready", 0.)?;
    app.toggle_info()?;
    app.tick_input(frame(0., false))?;
    draw(&mut app, "manual", 0.)?;
    app.tick_input(frame(0., true))?;
    draw(&mut app, "draw", 0.)?;
    let locked_at = app.reference();
    for _ in 0..12 {
        app.tick_input(FrameInput {
            axes: [0., 0., 1.],
            ..frame(0., true)
        })?;
    }
    assert_eq!(app.reference(), locked_at);
    draw(&mut app, "trim", 0.)?;
    // Cancel with the stick still deflected: must not snap-turn or strike.
    for _ in 0..4 {
        app.tick_input(FrameInput {
            axes: [0., 0., 1.],
            triggers: [false; 2],
            ..frame(0., false)
        })?;
    }
    assert_eq!(app.reference(), locked_at);
    assert_eq!(app.game().shots, 0);
    app.tick_input(frame(0., false))?;
    app.tick_input(frame(0., true))?;
    for i in 1..=9 {
        let mut draw_frame = frame(i as f32 / 90., true);
        if i == 4 {
            draw_frame.hands[0] = None;
        }
        app.tick_input(draw_frame)?;
    }
    draw(&mut app, "stroke", 0.48)?;
    for i in 1..=16 {
        app.tick_input(frame(0.1 - i as f32 * 0.02, true))?;
    }
    assert_eq!(app.game().shots, 1);
    for _ in 0..1800 {
        app.tick_input(frame(0., false))?;
        if app.game().score == 1 {
            break;
        }
    }
    assert_eq!((app.game().score, app.game().hits), (1, 3));
    draw(&mut app, "point", 0.)?;
    for _ in 0..1800 {
        app.tick_input(frame(0., false))?;
        if !app.game().moving() {
            break;
        }
    }
    assert!(!app.game().moving());
    app.tick_input(frame(0., false))?;
    draw(&mut app, "next", 0.)?;
    let idle = FrameInput {
        triggers: [false; 2],
        ..frame(0., false)
    };
    let a = FrameInput {
        primary: true,
        ..idle
    };
    let chord = FrameInput {
        primary: true,
        ..frame(0., false)
    };
    let saved = app.game().pos;
    // A can lead the left trigger by one frame, and holding the chord must
    // never reset the personal game.
    app.tick_input(a)?;
    for _ in 0..120 {
        app.tick_input(chord)?;
    }
    app.tick_input(idle)?;
    assert!(app.watching());
    for _ in 0..235 {
        app.tick_input(idle)?;
    }
    assert_eq!(app.game().shots, 1);
    draw(&mut app, "ai", 0.)?;
    app.tick_input(a)?;
    app.tick_input(idle)?;
    assert!(!app.watching());
    assert_eq!(app.game().pos, saved);
    assert_eq!(app.game().score, 1);
    for _ in 0..120 {
        app.tick_input(a)?;
    }
    assert_eq!((app.game().score, app.game().shots), (0, 0));
    app.tick_input(idle)?;
    app.tick_input(a)?;
    app.tick_input(idle)?;
    app.tick_input(frame(0., true))?;
    for z in [0.03, 0.06, 0.03, 0., -0.03, -0.06] {
        app.tick_input(frame(z, true))?;
    }
    assert_eq!(app.game().shots, 1);
    assert!(app.game().vel[0].y > 0.);
    app.tick_input(idle)?;
    app.tick_input(chord)?;
    app.tick_input(idle)?;
    assert!(app.watching());
    let motion = |x, z, yaw| FrameInput {
        axes: [x, z, yaw],
        ..idle
    };
    for _ in 0..108 {
        app.tick_input(motion(1., 0., 0.))?;
    }
    for _ in 0..144 {
        app.tick_input(motion(0., -1., 0.))?;
    }
    for _ in 0..3 {
        app.tick_input(motion(0., 0., -1.))?;
        app.tick_input(idle)?;
    }
    let head = app.reference() * idle.head.unwrap();
    assert!(head.w_axis.x > 1.2 && (head.w_axis.z + 1.53).abs() < 0.05);
    assert!(head.transform_vector3(Vec3::NEG_Z).x < -0.99);
    draw(&mut app, "side", 0.)?;
    for _ in 0..149 {
        app.tick_input(motion(1., 0., 0.))?;
    }
    for _ in 0..108 {
        app.tick_input(motion(0., -1., 0.))?;
    }
    for _ in 0..3 {
        app.tick_input(motion(0., 0., -1.))?;
        app.tick_input(idle)?;
    }
    let far = app.reference() * idle.head.unwrap();
    assert!(far.w_axis.z < -3.19 && far.w_axis.x.abs() < 0.04);
    assert!(far.transform_vector3(Vec3::NEG_Z).z > 0.99);
    draw(&mut app, "far", 0.)?;
    app.tick_input(a)?;
    app.tick_input(idle)?;
    assert!(!app.watching());
    let saved = (app.game().score, app.game().shots, app.game().pos);
    let offset = Mat4::from_translation(Vec3::new(0.6, 0., 0.4)) * Mat4::from_rotation_y(1.1);
    let worn = FrameInput {
        head: Some(offset * idle.head.unwrap()),
        hands: idle.hands.map(|h| h.map(|m| offset * m)),
        ..idle
    };
    for prior in [Some(offset.inverse()), None] {
        app.reference_space_changed(prior);
        for _ in 0..35 {
            app.tick_input(FrameInput {
                triggers: [false, true],
                ..worn
            })?;
        }
        let centred = app.reference() * worn.head.unwrap();
        assert!(centred.abs_diff_eq(Mat4::from_translation(Vec3::new(0., 1.6, 0.12)), 1e-5));
        assert_eq!((app.game().score, app.game().shots), (saved.0, saved.1));
        assert!((app.reference() * worn.hands[1].unwrap())
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(0.1, 0.91, 0.12), 1e-5));
    }
    app.tick_input(worn)?;
    draw(&mut app, "recentered", 0.)?;
    eprintln!(
        "PASS shot despite missing bridge frame, score, reset, reversal, spin display, demo isolation, walk and turn, stereo at three sides"
    );
    Ok(())
}
