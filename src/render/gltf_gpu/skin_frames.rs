//! Some animated sheets store every atlas frame as triangles collapsed along
//! an edge. Append a compact index range per joint, keeping the original
//! interleaved draw for cross-fades, unsupported poses and CPU deformation.
use super::{Mat4, ModelPrimitive, ModelVertex, PrimitiveMode, MAX_GPU_JOINTS};
use std::ops::Range;

pub(super) struct Frames {
    ranges: Vec<(usize, Range<u32>)>,
}

fn frame_joint(v: &ModelVertex) -> Option<usize> {
    let mut joint = None;
    let mut mass = 0.;
    let mut terms = 0;
    for &(j, w) in &v.influences {
        if w == 0. {
            continue;
        }
        terms += 1;
        if !(0.0..=1.0).contains(&w) || terms > 2 || j as usize >= MAX_GPU_JOINTS {
            return None;
        }
        mass += w;
        if j != 0 && joint.replace(j as usize).is_some() {
            return None;
        }
    }
    (mass == 1.).then_some(joint.unwrap_or(0))
}

impl Frames {
    pub(super) fn group(p: &ModelPrimitive, vertices: &[ModelVertex]) -> Option<(Self, Vec<u32>)> {
        if p.mode != PrimitiveMode::Triangles
            || !p.morph_targets.is_empty()
            || p.indices.len() < 6
            || p.indices.len() % 3 != 0
            || p.indices.len() > u32::MAX as usize / 2
        {
            return None;
        }
        let mut groups = vec![Vec::new(); MAX_GPU_JOINTS];
        for tri in p.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| &vertices[i as usize]);
            // When all participating joints are identity, these two equal
            // positions produce identical clip coordinates and no fragments.
            if a.position != b.position && b.position != c.position && c.position != a.position {
                return None;
            }
            let mut selected = 0;
            for v in [a, b, c] {
                let j = frame_joint(v)?;
                if j != 0 {
                    if selected != 0 && selected != j {
                        return None;
                    }
                    selected = j;
                }
            }
            if selected == 0 {
                return None;
            }
            groups[selected].extend_from_slice(tri);
        }
        let mut ranges = Vec::new();
        let mut combined = p.indices.clone();
        combined.reserve(p.indices.len());
        for (j, group) in groups
            .into_iter()
            .enumerate()
            .filter(|(_, g)| !g.is_empty())
        {
            let start = combined.len() as u32;
            combined.extend(group);
            ranges.push((j, start..combined.len() as u32));
        }
        (ranges.len() > 1).then_some((Self { ranges }, combined))
    }

    pub(super) fn select(&self, palette: &[Mat4]) -> Option<Range<u32>> {
        if *palette.first()? != Mat4::IDENTITY {
            return None;
        }
        let mut active = None;
        for (joint, range) in &self.ranges {
            if *palette.get(*joint)? != Mat4::IDENTITY {
                if active.is_some() {
                    return None;
                }
                active = Some(range.clone());
            }
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skin_frames_cover_complete_furnace_loop_in_original_blend_order() {
        use crate::{
            gltf_animation::{apply_clip, rest_pose},
            gltf_loader::parse_model,
        };
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/thalassa");
        let asset = parse_model(
            &std::fs::read(root.join("fire.glb")).unwrap(),
            &[],
            &[std::fs::read(root.join("flare.png")).unwrap()],
        )
        .unwrap();
        let p = &asset.primitives[0];
        let vertices = &asset.vertices[p.vertices.clone()];
        let (frames, indices) = Frames::group(p, vertices).unwrap();
        assert_eq!(&indices[..p.indices.len()], p.indices);
        assert_eq!(frames.ranges.len(), 96);
        let mut pose = rest_pose(&asset).unwrap();
        for f in 0..=192 {
            apply_clip(&asset, &mut pose, 0, f as f32 / 36.).unwrap();
            let range = frames.select(&pose.skin_matrices[0]).unwrap();
            let start = range.start as usize;
            let end = range.end as usize;
            assert_eq!(end - start, 384 * 3);
            // Original draw order is sheet-major, then animation frame.
            let expected: Vec<_> = p
                .indices
                .chunks_exact(96 * 12)
                .flat_map(|sheet| &sheet[(f % 96) * 12..(f % 96 + 1) * 12])
                .copied()
                .collect();
            assert_eq!(&indices[start..end], expected, "frame {f}");
        }
        let mut bad = vertices.to_vec();
        bad[1].position[0] += 1.;
        assert!(Frames::group(p, &bad).is_none());
    }

    #[test]
    fn skin_frames_fall_back_on_crossfade() {
        let frames = Frames {
            ranges: vec![(1, 12..18), (2, 18..24)],
        };
        let off = Mat4::IDENTITY;
        let on = Mat4::from_translation(glam::Vec3::Y);
        assert_eq!(frames.select(&[off, on, off]), Some(12..18));
        assert_eq!(frames.select(&[off, off, on]), Some(18..24));
        for pose in [[on, on, off], [off, on, on], [off, off, off]] {
            assert_eq!(frames.select(&pose), None);
        }
        assert_eq!(frames.select(&[off, on]), None);
    }
}
