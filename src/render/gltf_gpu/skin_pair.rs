//! Two nonzero weights cover many authored rigs. The input is already packed
//! in source order by prepare_skin; keep the full format if any vertex needs it.
use super::SkinInfluences;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Pair {
    joints: [u16; 2],
    weights: [f32; 2],
}

impl Pair {
    pub(super) fn pack(source: &[SkinInfluences]) -> Option<Vec<Self>> {
        if source
            .iter()
            .any(|v| v.weights0[2..] != [0.; 2] || v.weights1 != [0.; 4])
        {
            return None;
        }
        Some(
            source
                .iter()
                .map(|v| Self {
                    joints: [v.joints0[0], v.joints0[1]],
                    weights: [v.weights0[0], v.weights0[1]],
                })
                .collect(),
        )
    }

    pub(super) fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![9=>Uint16x2,11=>Float32x2];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }

    pub(super) fn specialize(source: &mut String) {
        let start = source
            .find("    for(var i=0u;i<4u;i=i+1u) {\n        if(v.weights0")
            .expect("first skin loop");
        let end = start
            + source[start..]
                .find("    if(!influenced)")
                .expect("skin fallback");
        source.replace_range(start..end, r#"    if(v.weights0.x!=0.0) { skin=skin+skin_palette[v.joints0.x]*v.weights0.x; influenced=true; }
    if(v.weights0.y!=0.0) { skin=skin+skin_palette[v.joints0.y]*v.weights0.y; influenced=true; }
"#);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn skin_pair_order_precision_and_fallback() {
        let mut v = SkinInfluences::zeroed();
        v.joints0 = [72, 1, 0, 0];
        v.weights0 = [0.12345679, 0.8765432, 0., 0.];
        let packed = Pair::pack(&[SkinInfluences::zeroed(), v]).unwrap();
        assert_eq!(packed[0].weights, [0., 0.]);
        assert_eq!(packed[1].joints, [72, 1]);
        assert_eq!(
            packed[1].weights.map(f32::to_bits),
            [v.weights0[0].to_bits(), v.weights0[1].to_bits()]
        );
        assert_eq!(Pair::layout().array_stride, 12);
        assert_eq!(Pair::layout().attributes[1].offset, 4);
        let mut extra = v;
        extra.weights0[2] = f32::MIN_POSITIVE;
        assert!(Pair::pack(&[v, extra]).is_none());
        extra = v;
        extra.weights1[3] = 0.1;
        assert!(Pair::pack(&[extra, v]).is_none());
    }
}
