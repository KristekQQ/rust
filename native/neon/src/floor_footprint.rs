//! World-space floor outline owned by the same scene that feeds XR and the observer.
use glam::Vec3;
use webgpu_wasm::{
    cutting::CutMesh,
    scene::{RenderOptions, SceneManager},
};

pub(crate) type FloorCorners = [[f32; 3]; 4];

const WIDTH: f32 = 0.024;
const THICKNESS: f32 = 0.003;
const FLOOR_OFFSET: f32 = 0.009;
const FRONT_COLOR: Vec3 = Vec3::new(1., 0.48, 0.06);
const SIDE_COLOR: Vec3 = Vec3::new(0.06, 0.85, 1.);
const BOX_INDICES: [u32; 36] = [
    0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3, 3, 7,
    4, 3, 4, 0,
];

fn strips(edges: &[(Vec3, Vec3)], front: bool) -> Result<CutMesh, String> {
    let mut positions = Vec::with_capacity(edges.len() * 8);
    let mut indices = Vec::with_capacity(edges.len() * BOX_INDICES.len());
    let lift = Vec3::Y * (FLOOR_OFFSET + if front { THICKNESS } else { 0. });
    for &(a, b) in edges {
        let axis = Vec3::new(b.x - a.x, 0., b.z - a.z)
            .try_normalize()
            .ok_or("Degenerate floor edge")?;
        let lateral = axis.cross(Vec3::Y) * (WIDTH * 0.5);
        // Slight overlap closes the corner joins. The raised front strip stays
        // above the side strips where they meet.
        let overlap = axis * (WIDTH * 0.5);
        let a = a - overlap + lift;
        let b = b + overlap + lift;
        let base = positions.len() as u32;
        let bottom = [a - lateral, b - lateral, b + lateral, a + lateral];
        positions.extend(bottom);
        positions.extend(bottom.map(|point| point + Vec3::Y * THICKNESS));
        indices.extend(BOX_INDICES.map(|index| base + index));
    }
    CutMesh::new(
        positions,
        &indices,
        if front { FRONT_COLOR } else { SIDE_COLOR },
    )
}

#[derive(Default)]
pub(crate) struct FloorFootprint(Option<[u32; 2]>);

impl FloorFootprint {
    pub(crate) fn set(
        &mut self,
        scene: &mut SceneManager,
        corners: Option<FloorCorners>,
    ) -> Result<(), String> {
        if let Some(ids) = self.0.take() {
            for id in ids {
                scene.remove_object(id);
            }
        }
        let Some(corners) = corners else {
            return Ok(());
        };
        let [a, b, c, d] = corners.map(Vec3::from_array);
        let front = strips(&[(a, b)], true)?;
        let sides = strips(&[(b, c), (c, d), (d, a)], false)?;
        let front = scene.add_triangle_mesh(front)?;
        let sides = scene.add_triangle_mesh(sides).inspect_err(|_| {
            scene.remove_object(front);
        })?;
        for id in [front, sides] {
            scene.set_render_options(
                id,
                RenderOptions {
                    is_static: true,
                    casts_shadow: false,
                    receives_shadow: false,
                    reflectivity: 0.,
                    opaque_reorderable: true,
                },
            );
            scene.set_emission(id, 0.7);
        }
        self.0 = Some([front, sides]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webgpu_wasm::scene::{publication::RenderPublisher, wire::WirePublisher};

    #[test]
    fn floor_footprint_appears_in_render_and_observer_and_hides_when_unaligned() {
        let corners = [
            [-0.4, 0., -0.5],
            [0.4, 0., -0.5],
            [0.5, 0., 0.6],
            [-0.5, 0., 0.5],
        ];
        let mut scene = SceneManager::default();
        let mut footprint = FloorFootprint::default();
        let mut renderer = RenderPublisher::default();
        let mut wire = WirePublisher::default();
        let mut mirror = SceneManager::default();
        let mut observer = SceneManager::default();
        footprint.set(&mut scene, Some(corners)).unwrap();
        let [front, sides] = footprint.0.unwrap();
        let static_revision = scene.static_revision();
        for _ in 0..2 {
            let frame = renderer.capture(&mut scene);
            observer
                .apply_wire_publication(&wire.capture_publication(&frame).unwrap(), &[])
                .unwrap();
            mirror.apply_render_publication(frame, &[]);
            for target in [&mirror, &observer] {
                assert!(target.objects()[&front].render_options.is_static);
                assert!(!target.objects()[&front].render_options.casts_shadow);
                let front_mesh = &target.triangle_meshes()[&front].mesh;
                let side_mesh = &target.triangle_meshes()[&sides].mesh;
                assert_eq!(front_mesh.triangle_count(), 12);
                assert_eq!(side_mesh.triangle_count(), 36);
                let (min, max) = front_mesh.bounds();
                assert!((min.z + 0.5 + WIDTH * 0.5).abs() < 1e-6);
                assert!((max.y - FLOOR_OFFSET - THICKNESS * 2.).abs() < 1e-6);
            }
            assert_eq!(scene.static_revision(), static_revision);
        }
        footprint.set(&mut scene, None).unwrap();
        let frame = renderer.capture(&mut scene);
        observer
            .apply_wire_publication(&wire.capture_publication(&frame).unwrap(), &[])
            .unwrap();
        mirror.apply_render_publication(frame, &[]);
        for target in [&mirror, &observer] {
            assert!(target.objects().is_empty());
        }
    }
}
