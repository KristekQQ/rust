//! Geometry shared by both eyes. Authored unit meshes come from the encounter.
use super::{Game, SceneManager, HIDDEN};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct Hud {
    bars: [[u32; 2]; 2],
    // Per hand: beam and dot pairs for ready, busy and miss, in that order.
    pointers: [[u32; 6]; 2],
    skills: [u32; 2],
}
impl Hud {
    pub(super) fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.bars
            .iter()
            .flatten()
            .chain(self.pointers.iter().flatten())
            .copied()
            .chain(self.skills)
    }
}
fn place(scene: &mut SceneManager, id: u32, at: Vec3, q: Quat, size: Vec3) {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    scene.set_object_transform(id, at, Vec3::new(x, y, z), size);
}
pub(crate) fn update(scene: &mut SceneManager, game: &Game, head: Option<Mat4>) {
    let Some(hud) = game.duel.as_ref().and_then(|d| d.setup.xr_hud.as_ref()) else {
        return;
    };
    let (Some(head), Some((hp, max))) = (head, game.court_health()) else {
        for id in hud.ids() {
            scene.set_object_position(id, HIDDEN);
        }
        return;
    };
    let rot = Quat::from_mat4(&head);
    let fractions = [hp as f32 / max.max(1) as f32, game.health / 100.];
    for (i, [track, fill]) in hud.bars.into_iter().enumerate() {
        let width = if i == 0 { 0.73 } else { 0.41 };
        let y = 0.48 - i as f32 * 0.036;
        let progress = fractions[i].clamp(0., 1.);
        place(
            scene,
            track,
            head.transform_point3(Vec3::new(0., y, -1.62)),
            rot,
            Vec3::new(width + 0.009, 0.026, 0.003),
        );
        if progress > 0. {
            place(
                scene,
                fill,
                head.transform_point3(Vec3::new((progress - 1.) * width * 0.5, y, -1.616)),
                rot,
                Vec3::new(width * progress, 0.015, 0.003),
            );
        } else {
            scene.set_object_position(fill, HIDDEN);
        }
    }
    let skills = game.blade_skills();
    for (i, id) in hud.skills.into_iter().enumerate() {
        if [skills.charged, skills.empowered][i] {
            place(
                scene,
                id,
                head.transform_point3(Vec3::new(0.24 + i as f32 * 0.04, 0.444, -1.616)),
                rot * Quat::from_rotation_z(std::f32::consts::FRAC_PI_4),
                Vec3::splat(0.019),
            );
        } else {
            scene.set_object_position(id, HIDDEN);
        }
    }
    let player = &game.player;
    let head_at = head.w_axis.truncate();
    // The local +Z axis points toward the far end of the beam or the viewer.
    let rotation = |d: Vec3| Vec3::new(-d.y.atan2(d.x.hypot(d.z)), d.x.atan2(d.z), 0.);
    for (hand, ids) in hud.pointers.into_iter().enumerate() {
        let aim = player.xr_pointer[hand]
            .filter(|_| game.health > 0. && hp > 0)
            .and_then(|(socket, target, valid)| {
                let toward = head_at - target;
                let normal = toward.try_normalize()?;
                let radius = (toward.length() * 0.0125).max(0.003);
                let dot = target + normal * (radius * 1.35);
                let wrist = game.xr_origin.transform_point3(socket);
                let line = dot - wrist;
                let forward = line.try_normalize()?;
                let variant = if player.hooks[hand].is_some()
                    || player.returning[hand].is_some()
                    || player.xr_outbound[hand].is_some()
                    || (valid && !player.xr_hook_ready(hand))
                {
                    1 // Busy.
                } else if valid {
                    0 // Ready.
                } else {
                    2 // Miss.
                };
                Some((variant, wrist, forward, line.length(), dot, normal, radius))
            });
        for (variant, pair) in ids.as_chunks::<2>().0.iter().enumerate() {
            if let Some((_, wrist, forward, length, dot, normal, radius)) =
                aim.filter(|(active, ..)| *active == variant)
            {
                let width = (0.0040 * length).clamp(0.009, 0.175);
                scene.set_object_transform(
                    pair[0],
                    wrist,
                    rotation(forward),
                    Vec3::new(width, width, length),
                );
                scene.set_object_transform(pair[1], dot, rotation(normal), Vec3::splat(radius));
            } else {
                for &id in pair {
                    if scene
                        .objects()
                        .get(&id)
                        .is_some_and(|object| object.transform.position != HIDDEN)
                    {
                        scene.set_object_position(id, HIDDEN);
                    }
                }
            }
        }
    }
}
