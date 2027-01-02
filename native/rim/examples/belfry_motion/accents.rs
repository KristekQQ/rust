//! Offline camera accents. Draw narrow facets in world space so the hero
//! and architecture occlude each streak, even during the camera orbit.
use super::{ease, place, vec3, Quat, Result, SceneManager, Vec3};
use webgpu_wasm::{cutting::CutMesh, scene::RenderOptions};
const HIDE: Vec3 = vec3(0., -1000., 0.);
fn glint(scene: &mut SceneManager, color: Vec3) -> Result<u32> {
    let points = vec![
        Vec3::ZERO,
        vec3(1., 0., 0.78),
        vec3(0., 1., 0.78),
        vec3(-1., 0., 0.78),
        vec3(0., -1., 0.78),
        Vec3::Z,
    ];
    let mut ids = Vec::new();
    for a in 1..=4 {
        let b = a % 4 + 1;
        ids.extend([0, b, a, 5, a, b]);
    }
    let id = scene.add_triangle_mesh(CutMesh::new(points, &ids, color)?)?;
    scene.set_render_options(
        id,
        RenderOptions {
            casts_shadow: false,
            receives_shadow: false,
            ..Default::default()
        },
    );
    scene.set_emission(id, 2.1);
    scene.set_object_position(id, HIDE);
    Ok(id)
}
fn stroke(scene: &mut SceneManager, id: u32, a: Vec3, b: Vec3, r: f32) {
    let delta = b - a;
    if r < 0.0007 || delta.length() < 0.004 {
        scene.set_object_position(id, HIDE);
        return;
    }
    place(
        scene,
        id,
        a,
        Quat::from_rotation_arc(Vec3::Z, delta.normalize()),
        vec3(r, r, delta.length()),
    );
}
pub struct Accents {
    tips_in_flight: [u32; 2],
    sparks: Vec<u32>,
    edge: Vec<u32>,
    tips: std::collections::VecDeque<Vec3>,
    contact: Option<Vec3>,
}
impl Accents {
    pub fn new(scene: &mut SceneManager) -> Result<Self> {
        let mut sparks = vec![];
        for k in 0..32 {
            sparks.push(glint(
                scene,
                if k % 3 == 0 {
                    vec3(1., 0.78, 0.22)
                } else {
                    vec3(1., 0.22, 0.028)
                },
            )?);
        }
        let edge = (0..10)
            .map(|_| glint(scene, vec3(0.26, 0.84, 1.)))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            tips_in_flight: [
                glint(scene, vec3(0.28, 0.87, 1.))?,
                glint(scene, vec3(1., 0.59, 0.13))?,
            ],
            sparks,
            edge,
            tips: Default::default(),
            contact: None,
        })
    }
    pub fn return_tip(&self, scene: &mut SceneManager, h: usize, tip: Option<Vec3>) {
        let id = self.tips_in_flight[h];
        if let Some(at) = tip {
            place(scene, id, at, Quat::IDENTITY, Vec3::splat(0.09));
        } else {
            scene.set_object_position(id, HIDE);
        }
    }
    pub fn frame(&mut self, scene: &mut SceneManager, tip: Vec3, t: f32) {
        self.tips.push_front(tip);
        self.tips.truncate(self.edge.len() + 1);
        let width = (ease(t, -25., -9.) * (1. - ease(t, 10., 35.)) * 0.006
            + ease(t, 113., 151.) * (1. - ease(t, 184., 209.)) * 0.008
            + ease(t, 224., 241.) * (1. - ease(t, 263., 277.)) * 0.029)
            .max(0.);
        for (k, &id) in self.edge.iter().take(self.tips.len() - 1).enumerate() {
            let w = width * (1. - k as f32 / self.edge.len() as f32);
            stroke(scene, id, self.tips[k + 1], self.tips[k], w);
        }
        if t < 246. {
            return;
        }
        let hit = *self.contact.get_or_insert(tip);
        for (index, &id) in self.sparks.iter().enumerate() {
            let n = index as f32;
            let u = ((t - 246.) / (21. + (n * 8.342).rem_euclid(28.))).min(1.);
            let a = 2.4 * n;
            let v = vec3((n * 3.86).sin() * 0.83, a.sin(), a.cos() + 0.57)
                * (0.48 + (n * 4.67).rem_euclid(1.1));
            let trajectory = |d: f32| hit + v * (d * (1.9 - d)) - Vec3::Y * d * d * 0.49;
            stroke(
                scene,
                id,
                trajectory((u - 0.18).max(0.)),
                trajectory(u + 0.07),
                0.021 * (1. - u),
            );
        }
    }
}
