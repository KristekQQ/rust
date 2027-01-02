//! Conservative coverage of the directional dynamic shadow map's PCF footprint.
use glam::{DMat4, DVec4, Mat4, Vec3};

const TILES: u32 = 32;
pub(in crate::render) type ShadowRows = [[u32; 4]; 8];
pub(in crate::render) const FULL_SHADOW_MASK: ShadowRows = [[u32::MAX; 4]; 8];

pub(in crate::render) struct ShadowMask {
    projection: DMat4,
    padding: f64,
    rows: ShadowRows,
}

fn affine(matrix: Mat4) -> Option<DMat4> {
    (matrix.is_finite() && matrix.row(3).to_array() == [0.0, 0.0, 0.0, 1.0])
        .then(|| matrix.as_dmat4())
}

fn abs(matrix: DMat4) -> DMat4 {
    DMat4::from_cols(
        matrix.x_axis.abs(),
        matrix.y_axis.abs(),
        matrix.z_axis.abs(),
        matrix.w_axis.abs(),
    )
}

impl ShadowMask {
    pub(in crate::render) fn new(projection: Mat4, size: u32) -> Option<Self> {
        Some(Self {
            projection: affine(projection)?,
            // One PCF step plus the bilinear footprint and rasterization margin.
            padding: 3.0 / f64::from(size.max(1)),
            rows: [[0; 4]; 8],
        })
    }

    pub(in crate::render) fn include(
        &mut self,
        bounds: Option<(Vec3, Vec3)>,
        model: Mat4,
    ) -> Option<()> {
        let (min, max) = bounds?;
        if !min.is_finite() || !max.is_finite() || !min.cmple(max).all() {
            return None;
        }
        let model = affine(model)?;
        let min = min.as_dvec3().extend(1.0);
        let max = max.as_dvec3().extend(1.0);
        let absolute_model = abs(model);
        let absolute_clip = abs(self.projection) * absolute_model;
        let magnitude = min.abs().max(max.abs());
        let world_magnitude = absolute_model * magnitude;
        let clip_magnitude = absolute_clip * magnitude;
        // Fail open if even conservative intermediate magnitudes could overflow
        // f32. Include both shader matrix association orders in the error bound.
        let safe_limit = f64::from(f32::MAX) * 0.5;
        if world_magnitude
            .max_element()
            .max(clip_magnitude.max_element())
            > safe_limit
            || absolute_clip
                .to_cols_array()
                .iter()
                .any(|&v| v > safe_limit)
        {
            return None;
        }
        let clip = self.projection * model;
        let uv_range = |row: DVec4, flip: f64, magnitude: f64| {
            let coefficients = row * (0.5 * flip);
            let a = coefficients * min;
            let b = coefficients * max;
            let padding = self.padding + magnitude * (32.0 * f64::from(f32::EPSILON));
            let low = 0.5 + a.min(b).element_sum() - padding;
            let high = 0.5 + a.max(b).element_sum() + padding;
            (tile(low), tile(high))
        };
        let (left, right) = uv_range(clip.row(0), 1.0, clip_magnitude.x);
        let (top, bottom) = uv_range(clip.row(1), -1.0, clip_magnitude.y);
        let bits = (u32::MAX << left) & (u32::MAX >> (TILES - 1 - right));
        for row in top..=bottom {
            self.rows[(row / 4) as usize][(row % 4) as usize] |= bits;
        }
        Some(())
    }

    pub(in crate::render) fn rows(self) -> ShadowRows {
        self.rows
    }
}

fn tile(uv: f64) -> u32 {
    ((uv * f64::from(TILES)) as u32).min(TILES - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn occupied(mask: ShadowRows, u: f64, v: f64) -> bool {
        let y = tile(v);
        mask[(y / 4) as usize][(y % 4) as usize] & (1 << tile(u)) != 0
    }

    #[test]
    fn expansion_crosses_tile_edges_and_accounts_for_y_flip() {
        let mut mask = ShadowMask::new(Mat4::IDENTITY, 1024).unwrap();
        let point = Vec3::new(0.001, 0.499, 0.5);
        mask.include(Some((point, point)), Mat4::IDENTITY).unwrap();
        let rows = mask.rows();
        for u in [0.499, 0.501] {
            for v in [0.249, 0.251] {
                assert!(occupied(rows, u, v));
            }
        }
        assert!(!occupied(rows, 0.5, 0.75));
        assert!(!occupied(rows, 0.45, 0.25));
    }

    #[test]
    fn transforms_bounds_and_clamps_the_last_tile() {
        let mut mask = ShadowMask::new(Mat4::IDENTITY, 2048).unwrap();
        mask.include(
            Some((Vec3::splat(-0.02), Vec3::splat(0.02))),
            Mat4::from_translation(Vec3::new(1.0, -1.0, 0.5)),
        )
        .unwrap();
        let rows = mask.rows();
        assert!(occupied(rows, 1.0, 1.0));
        assert!(occupied(rows, 0.999, 0.999));
        assert!(!occupied(rows, 0.0, 0.0));
    }

    #[test]
    fn invalid_projection_or_bounds_require_full_shadow_sampling() {
        let mut perspective = Mat4::IDENTITY;
        perspective.z_axis.w = -1.;
        perspective.w_axis.w = 0.;
        assert!(ShadowMask::new(perspective, 1024).is_none());
        let mut mask = ShadowMask::new(Mat4::IDENTITY, 1024).unwrap();
        assert!(mask.include(None, Mat4::IDENTITY).is_none());
        assert!(mask
            .include(Some((Vec3::ONE, Vec3::ZERO)), Mat4::IDENTITY)
            .is_none());
        assert!(mask
            .include(Some((Vec3::ZERO, Vec3::splat(f32::NAN))), Mat4::IDENTITY)
            .is_none());
        assert!(occupied(FULL_SHADOW_MASK, 1.0, 1.0));
    }
}
