//! Offline-traced lettering. Only transforms change during flight and breakup.
use webgpu_wasm::{
    gltf_loader::{ImportedMesh, ImportedVertex},
    scene::SceneManager,
};

pub(super) const PET: &[u8] = include_bytes!("art/pinky-prompts/pet.ink");
pub(super) const BOOST: &[u8] = include_bytes!("art/pinky-prompts/boost.ink");
pub(super) const PRAISE: &[u8] = include_bytes!("art/pinky-prompts/praise.ink");
const WIDTH: f32 = 0.46;
const COLORS: [[f32; 3]; 2] = [[1.; 3], [1., 0.26, 0.43]];

fn u16_at(bytes: &[u8], offset: usize) -> usize {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]]) as usize
}

fn meshes(bytes: &[u8]) -> Result<[ImportedMesh; 4], String> {
    if bytes.len() < 8 {
        return Err("Missing ink header".into());
    }
    let vertices = u16_at(bytes, 0);
    let triangles = u16_at(bytes, 2);
    let width_px = u16_at(bytes, 4);
    let height_px = u16_at(bytes, 6);
    if width_px == 0 || height_px == 0 || bytes.len() != 8 + 4 * vertices + 7 * triangles {
        return Err("Invalid ink dimensions or length".into());
    }
    let height = WIDTH * height_px as f32 / width_px as f32;
    let (coords, faces) = bytes[8..].split_at(4 * vertices);
    let positions: Vec<_> = coords
        .chunks_exact(4)
        .map(|xy| {
            [
                (u16_at(xy, 0) as f32 / 65535. - 0.5) * WIDTH,
                (u16_at(xy, 2) as f32 / 65535. - 0.5) * height,
                0.,
            ]
        })
        .collect();
    let mut meshes: [ImportedMesh; 4] = std::array::from_fn(|_| ImportedMesh {
        vertices: vec![],
        indices: vec![],
        warnings: vec![],
        bounds_min: [-WIDTH * 0.5, -height * 0.5, 0.],
        bounds_max: [WIDTH * 0.5, height * 0.5, 0.],
    });
    let mut remaps: [_; 4] = std::array::from_fn(|_| vec![[u32::MAX; 2]; vertices]);
    for face in faces.chunks_exact(7) {
        let corners = [u16_at(face, 0), u16_at(face, 2), u16_at(face, 4)];
        let palette = face[6] as usize;
        if palette >= COLORS.len() || corners.iter().any(|&i| i >= vertices) {
            return Err("Invalid ink triangle".into());
        }
        let x = corners.iter().map(|&i| positions[i][0]).sum::<f32>() / 3.;
        let piece = if x < -WIDTH * 0.12 {
            1
        } else if x < WIDTH * 0.12 {
            2
        } else {
            3
        };
        for part in [0, piece] {
            let mesh = &mut meshes[part];
            for i in corners {
                let index = &mut remaps[part][i][palette];
                if *index == u32::MAX {
                    *index = mesh.vertices.len() as u32;
                    mesh.vertices.push(ImportedVertex {
                        position: positions[i],
                        color: COLORS[palette],
                        normal: [0., 0., 1.],
                    });
                }
                mesh.indices.push(*index);
            }
        }
    }
    Ok(meshes)
}

pub(super) fn load(scene: &mut SceneManager, bytes: &[u8]) -> Result<[u32; 4], String> {
    let mut ids = [0; 4];
    for (id, mesh) in ids.iter_mut().zip(meshes(bytes)?) {
        *id = scene.add_illustration_panel(mesh)?;
        scene.set_object_position(*id, super::game::HIDDEN);
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_ink_keeps_both_colors_and_disjoint_breakup() {
        for bytes in [PET, BOOST, PRAISE] {
            let [whole, left, center, right] = meshes(bytes).unwrap();
            let faces = |m: &ImportedMesh| {
                m.indices
                    .chunks_exact(3)
                    .map(|f| {
                        let v = [f[0], f[1], f[2]].map(|i| m.vertices[i as usize]);
                        let [a, b, c] = v.map(|v| v.position);
                        assert!((b[0] - a[0]) * (c[1] - a[1]) > (b[1] - a[1]) * (c[0] - a[0]));
                        v.map(|v| (v.position.map(f32::to_bits), v.color.map(f32::to_bits)))
                    })
                    .collect::<Vec<_>>()
            };
            let mut expected = faces(&whole);
            expected.sort_unstable();
            let mut parts = Vec::new();
            for m in [left, center, right] {
                assert!(!m.indices.is_empty());
                parts.extend(faces(&m));
            }
            parts.sort_unstable();
            assert_eq!(parts, expected);
            for color in COLORS {
                assert!(whole.vertices.iter().any(|v| v.color == color));
            }
        }
    }
}
