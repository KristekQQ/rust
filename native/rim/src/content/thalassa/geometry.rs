use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use webgpu_wasm::gltf_model::{ModelAsset, ModelVertex, PrimitiveMode};

/// Weld exact duplicates within each static primitive, keeping its index stream in draw order.
pub(super) fn compact(asset: &mut ModelAsset) -> usize {
    if asset.primitives.is_empty()
        || !asset.animations.is_empty()
        || !asset.skins.is_empty()
        || asset.nodes.iter().any(|node| node.skin.is_some())
    {
        return 0;
    }

    // Validate every original range before changing indices. Keep vertices outside the ranges.
    let mut order: Vec<_> = (0..asset.primitives.len()).collect();
    order.sort_unstable_by_key(|&index| asset.primitives[index].vertices.start);
    let mut end = 0;
    for &index in &order {
        let primitive = &asset.primitives[index];
        let range = &primitive.vertices;
        if primitive.mode != PrimitiveMode::Triangles
            || !primitive.morph_targets.is_empty()
            || range.start < end
            || range.is_empty()
            || range.end > asset.vertices.len()
            || u32::try_from(range.len()).is_err()
            || primitive.indices.is_empty()
            || primitive.indices.len() % 3 != 0
            || primitive.indices.iter().any(|&i| i as usize >= range.len())
        {
            return 0;
        }
        end = range.end;
    }

    let mut keep = vec![true; asset.vertices.len()];
    let mut remap = Vec::new();
    let mut eliminated = 0;
    for index in order {
        let primitive = &mut asset.primitives[index];
        let original = primitive.vertices.clone();
        let mut seen = HashMap::with_capacity(original.len());
        let mut unique = 0;
        remap.clear();
        remap.reserve(original.len());
        for (local, vertex) in asset.vertices[original.clone()].iter().enumerate() {
            let mapped = *seen.entry(VertexKey(vertex)).or_insert(unique);
            let first = mapped == unique;
            keep[original.start + local] = first;
            unique += u32::from(first);
            remap.push(mapped);
        }
        for vertex in &mut primitive.indices {
            *vertex = remap[*vertex as usize];
        }
        let start = original.start - eliminated;
        primitive.vertices = start..start + unique as usize;
        eliminated += original.len() - unique as usize;
    }
    let mut index = 0;
    asset.vertices.retain(|_| {
        let retained = keep[index];
        index += 1;
        retained
    });
    eliminated
}

#[derive(PartialEq, Eq, Hash)]
struct FixedAttributes {
    position: [u32; 3],
    normal: [u32; 3],
    tangent: [u32; 4],
    uv0: [u32; 2],
    uv1: [u32; 2],
    color: [u32; 4],
    joints: [u16; 4],
    weights: [u32; 4],
}

struct VertexKey<'a>(&'a ModelVertex);

impl VertexKey<'_> {
    fn attributes(&self) -> FixedAttributes {
        FixedAttributes {
            position: self.0.position.map(f32::to_bits),
            normal: self.0.normal.map(f32::to_bits),
            tangent: self.0.tangent.map(f32::to_bits),
            uv0: self.0.uv0.map(f32::to_bits),
            uv1: self.0.uv1.map(f32::to_bits),
            color: self.0.color.map(f32::to_bits),
            joints: self.0.joints,
            weights: self.0.weights.map(f32::to_bits),
        }
    }

    fn influences(&self) -> impl Iterator<Item = (u16, u32)> + '_ {
        self.0
            .influences
            .iter()
            .map(|&(joint, weight)| (joint, weight.to_bits()))
    }

    fn tex_coords(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        self.0.tex_coords.iter().map(|uv| uv.map(f32::to_bits))
    }
}

impl PartialEq for VertexKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.attributes() == other.attributes()
            && self.influences().eq(other.influences())
            && self.tex_coords().eq(other.tex_coords())
    }
}

impl Eq for VertexKey<'_> {}

impl Hash for VertexKey<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.attributes().hash(state);
        self.0.influences.len().hash(state);
        for influence in self.influences() {
            influence.hash(state);
        }
        self.0.tex_coords.len().hash(state);
        for tex_coord in self.tex_coords() {
            tex_coord.hash(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use webgpu_wasm::gltf_model::ModelPrimitive;

    fn fixture() -> ModelAsset {
        let vertex = ModelVertex {
            position: [0.; 3],
            normal: [0., 1., 0.],
            tangent: [1., 0., 0., 1.],
            uv0: [0.; 2],
            uv1: [0.; 2],
            color: [1.; 4],
            joints: [0; 4],
            weights: [0.; 4],
            influences: vec![(0, 0.)],
            tex_coords: vec![[0.; 2]],
        };
        let mut vertices = vec![vertex; 9];
        vertices[2].position[0] = -0.;
        vertices[3].tex_coords[0][0] = 1.;
        vertices[4].influences[0].1 = 1.;
        vertices[5].position[0] = 7.; // Gap outside both primitive slices.
        let primitive = |vertices, material, indices| ModelPrimitive {
            flat_normals: false,
            vertices,
            indices,
            mode: PrimitiveMode::Triangles,
            material: Some(material),
            morph_targets: vec![],
        };
        ModelAsset {
            vertices,
            primitives: vec![
                primitive(6..9, 1, vec![2, 1, 0]),
                primitive(0..5, 0, vec![4, 3, 1, 2, 0, 3]),
            ],
            meshes: vec![],
            materials: vec![],
            images: vec![],
            textures: vec![],
            samplers: vec![],
            nodes: vec![],
            skins: vec![],
            animations: vec![],
            scenes: vec![],
            default_scene: None,
            cameras: vec![],
            warnings: vec![],
        }
    }

    #[test]
    fn keeps_primitive_order_and_bitwise_vertex_data() {
        let original = fixture();
        let mut compacted = original.clone();
        assert_eq!(compact(&mut compacted), 3);
        assert_eq!(compacted.primitives[0].vertices, 5..6);
        assert_eq!(compacted.primitives[1].vertices, 0..4);
        assert_eq!(compacted.vertices[4].position[0], 7.);
        for (before, after) in original.primitives.iter().zip(&compacted.primitives) {
            assert_eq!(before.material, after.material);
            assert_eq!(before.indices.len(), after.indices.len());
            for (&old, &new) in before.indices.iter().zip(&after.indices) {
                let old = &original.vertices[before.vertices.start + old as usize];
                let new = &compacted.vertices[after.vertices.start + new as usize];
                assert!(VertexKey(old) == VertexKey(new));
            }
        }
    }

    #[test]
    fn leaves_asset_intact_if_original_ranges_overlap() {
        let mut asset = fixture();
        asset.primitives[0].vertices = 4..9;
        assert_eq!(compact(&mut asset), 0);
        assert_eq!(asset.primitives[1].vertices, 0..5);
        assert_eq!(asset.primitives[1].indices, [4, 3, 1, 2, 0, 3]);
        assert_eq!(asset.vertices.len(), 9);
    }
}
