use crate::{gltf_model::ModelVertex, spatial::Bounds, visibility::Frustum};
use glam::Vec3;
use std::ops::Range;

const BLOCK_INDICES: usize = 64 * 3;
const MIN_INDICES: usize = 1024 * 3;

/// Bounds over consecutive triangles of an immutable local index buffer.
pub(super) struct Blocks {
    bounds: Vec<Bounds>,
    index_count: u32,
}

impl Blocks {
    pub(super) fn new(vertices: &[ModelVertex], indices: &[u32]) -> Option<Self> {
        if indices.len() < MIN_INDICES || indices.len() % 3 != 0 {
            return None;
        }
        let index_count = u32::try_from(indices.len()).ok()?;
        if vertices
            .iter()
            .any(|v| !Vec3::from_array(v.position).is_finite())
        {
            return None;
        }

        let mut bounds = Vec::with_capacity(indices.len().div_ceil(BLOCK_INDICES));
        for block in indices.chunks(BLOCK_INDICES) {
            let mut min = Vec3::splat(f32::INFINITY);
            let mut max = Vec3::splat(f32::NEG_INFINITY);
            for &index in block {
                let position = Vec3::from_array(vertices.get(index as usize)?.position);
                min = min.min(position);
                max = max.max(position);
            }
            let center = min * 0.5 + max * 0.5;
            // Pad for center/extent reconstruction and rounding in the frustum dot products.
            let padding = min.abs().max(max.abs()) * (8.0 * f32::EPSILON);
            let half_extent = (max - center).max(center - min) + padding;
            if !half_extent.is_finite() {
                return None;
            }
            bounds.push(Bounds {
                center,
                half_extent,
            });
        }
        Some(Self {
            bounds,
            index_count,
        })
    }

    /// Keep visible blocks in original order and skip at most one large interior gap.
    pub(super) fn visible(&self, frustum: &Frustum) -> [Range<u32>; 2] {
        let mut first = None;
        let mut last_end = 0;
        let mut largest_gap = 0..0;
        for (index, bounds) in self.bounds.iter().enumerate() {
            if !frustum.intersects_aabb(bounds.center, bounds.half_extent) {
                continue;
            }
            let start = (index * BLOCK_INDICES) as u32;
            if first.is_none() {
                first = Some(start);
            } else if start - last_end > largest_gap.end - largest_gap.start {
                largest_gap = last_end..start;
            }
            last_end = start
                .saturating_add(BLOCK_INDICES as u32)
                .min(self.index_count);
        }
        let Some(first) = first else {
            return [0..0, 0..0];
        };
        if largest_gap.end - largest_gap.start >= MIN_INDICES as u32 {
            [first..largest_gap.start, largest_gap.end..last_end]
        } else {
            [first..last_end, 0..0]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    fn vertex(x: f32) -> ModelVertex {
        ModelVertex {
            position: [x, 0.0, 0.5],
            normal: [0.0, 1.0, 0.0],
            tangent: [1.0, 0.0, 0.0, 1.0],
            uv0: [0.0; 2],
            uv1: [0.0; 2],
            color: [1.0; 4],
            joints: [0; 4],
            weights: [0.0; 4],
            influences: vec![],
            tex_coords: vec![],
        }
    }

    fn count(blocks: u32) -> u32 {
        blocks * BLOCK_INDICES as u32
    }

    #[test]
    fn trims_edges_and_skips_only_the_largest_interior_gap() {
        let mut indices = Vec::new();
        for (vertex, blocks) in [(1, 2), (0, 2), (1, 16), (0, 1), (1, 18), (0, 2), (1, 1)] {
            indices.resize(indices.len() + count(blocks) as usize, vertex);
        }
        let blocks = Blocks::new(&[vertex(0.0), vertex(2.0)], &indices).unwrap();
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY);
        assert_eq!(
            blocks.visible(&frustum),
            [count(2)..count(21), count(39)..count(41)]
        );
    }

    #[test]
    fn retains_small_gaps_and_keeps_boundary_triangles_in_a_partial_block() {
        let mut indices = vec![1; count(17) as usize];
        indices[count(1) as usize..count(2) as usize].fill(0);
        indices.extend([1, 1, 2]);
        let blocks = Blocks::new(&[vertex(0.0), vertex(2.0), vertex(1.0)], &indices).unwrap();
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY);
        assert_eq!(blocks.visible(&frustum), [count(1)..count(17) + 3, 0..0]);
    }

    #[test]
    fn splits_at_the_minimum_gap_and_returns_empty_when_all_blocks_are_rejected() {
        let mut indices = vec![1; count(18) as usize];
        let vertices = [vertex(0.0), vertex(2.0)];
        let frustum = Frustum::from_view_projection(Mat4::IDENTITY);
        let rejected = Blocks::new(&vertices, &indices).unwrap();
        assert_eq!(rejected.visible(&frustum), [0..0, 0..0]);
        indices[..count(1) as usize].fill(0);
        indices[count(17) as usize..].fill(0);
        let split = Blocks::new(&vertices, &indices).unwrap();
        assert_eq!(split.visible(&frustum), [0..count(1), count(17)..count(18)]);
    }

    #[test]
    fn rejects_invalid_triangle_lists() {
        let mut indices = vec![0; MIN_INDICES];
        let vertices = [vertex(0.0)];
        assert!(Blocks::new(&vertices, &indices[..MIN_INDICES - 3]).is_none());
        assert!(Blocks::new(&[vertex(f32::NAN)], &indices).is_none());
        indices[MIN_INDICES - 1] = 1;
        assert!(Blocks::new(&vertices, &indices).is_none());
        indices[MIN_INDICES - 1] = 0;
        indices.push(0);
        assert!(Blocks::new(&vertices, &indices).is_none());
    }
}
