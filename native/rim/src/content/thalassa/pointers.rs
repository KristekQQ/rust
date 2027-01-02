//! Two independent wrist sights. Both eyes see the same depth-tested beam.
//! All geometry and colour variants are shared and allocated once on load.
use super::{configure_bar, Game, SceneManager, Vec3, BAR_INDICES, BAR_POSITIONS, HIDDEN};
use glam::Mat4;

const READY: usize = 0;
const BUSY: usize = 1;
const MISS: usize = 2;
const COLOURS: [[f32; 3]; 3] = [[0., 0.24, 0.012], [0.24, 0.10, 0.], [0.24, 0.001, 0.002]];

pub(in crate::content) struct Pointers {
    dots: [[u32; 3]; 2],
    beams: [[u32; 3]; 2],
    shown: [Option<usize>; 2],
}

fn pairs(
    scene: &mut SceneManager,
    positions: &[f32],
    indices: &[u32],
    colours: &[f32],
) -> Result<[[u32; 3]; 2], String> {
    // Keep varying faces below the glow threshold. The scene emission
    // and sun supply the luminance without washing out the status colour.
    let mesh = scene.register_mesh_variants(positions, indices, colours, false)?;
    let mut ids = [[0; 3]; 2];
    for hand in &mut ids {
        for (variant, slot) in hand.iter_mut().enumerate() {
            *slot = scene.add_mesh_variant(mesh, variant as u32)?;
            configure_bar(scene, *slot);
        }
    }
    scene.remove_mesh_variants(mesh);
    Ok(ids)
}

impl Pointers {
    pub(in crate::content) fn new(scene: &mut SceneManager) -> Result<Self, String> {
        // Dark annulus keeps the aim point readable against the sky and limestone.
        const N: u32 = 16;
        let mut positions = vec![0., 0., 0., 0., 0., -0.09];
        let mut indices = Vec::new();
        for i in 0..N {
            let (y, x) = (std::f32::consts::TAU * i as f32 / N as f32).sin_cos();
            positions.extend([0.75 * x, 0.75 * y, 0., x, y, 0.]);
            let a = 2 + 2 * i;
            let b = 2 + 2 * ((i + 1) % N);
            indices.extend([0, a, b, a, a + 1, b + 1, a, b + 1, b, 1, b + 1, a + 1]);
        }
        let mut disc_colours = Vec::new();
        let mut beam_colours = Vec::new();
        for colour in COLOURS {
            for _ in 0..N {
                disc_colours.extend(colour);
                disc_colours.extend([0.; 9]);
            }
            beam_colours.extend(colour.repeat(BAR_INDICES.len() / 3));
        }
        let dots = pairs(scene, &positions, &indices, &disc_colours)?;
        // Taper from the wrist toward a wider far end to keep long shots legible.
        let beam = BAR_POSITIONS.map(|[x, y, z]| {
            let width = if z < 0. { 0.06 } else { 1. };
            [x * width, y * width, z + 0.5]
        });
        let beams = pairs(scene, beam.as_flattened(), &BAR_INDICES, &beam_colours)?;
        Ok(Self {
            dots,
            beams,
            shown: [None; 2],
        })
    }

    pub(in crate::content) fn update(
        &mut self,
        scene: &mut SceneManager,
        game: &Game,
        head: Option<Mat4>,
    ) {
        let p = &game.player;
        for i in 0..2 {
            let aim = p.xr_pointer[i]
                .zip(head)
                .and_then(|((socket, target, valid), head)| {
                    let toward = head.w_axis.truncate() - target;
                    let n = toward.try_normalize()?;
                    let radius = (toward.length() * 0.0125).max(0.003);
                    let dot = target + n * (radius * 1.35);
                    let wrist = game.xr_origin.transform_point3(socket);
                    let line = dot - wrist;
                    let forward = line.try_normalize()?;
                    let colour = if p.hooks[i].is_some()
                        || p.returning[i].is_some()
                        || p.xr_outbound[i].is_some()
                        || (valid && !p.xr_hook_ready(i))
                    {
                        BUSY
                    } else if valid {
                        READY
                    } else {
                        MISS
                    };
                    Some((colour, wrist, forward, line.length(), dot, n, radius))
                });
            let next = aim.map(|v| v.0);
            if self.shown[i] != next {
                if let Some(old) = self.shown[i] {
                    scene.set_object_position(self.dots[i][old], HIDDEN);
                    scene.set_object_position(self.beams[i][old], HIDDEN);
                }
                self.shown[i] = next;
            }
            if let Some((colour, wrist, forward, length, dot, n, radius)) = aim {
                // Keep the laser aligned even for a vertical shot from a moving wrist.
                let rotation = |d: Vec3| Vec3::new(-d.y.atan2(d.x.hypot(d.z)), d.x.atan2(d.z), 0.);
                scene.set_object_transform(
                    self.dots[i][colour],
                    dot,
                    rotation(n),
                    Vec3::splat(radius),
                );
                let width = (0.0040 * length).clamp(0.009, 0.175);
                scene.set_object_transform(
                    self.beams[i][colour],
                    wrist,
                    rotation(forward),
                    Vec3::new(width, width, length),
                );
            }
        }
    }
}
