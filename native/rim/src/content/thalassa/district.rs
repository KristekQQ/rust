//! Shared native recipe for the authored city and cathedral maps.
use serde::Deserialize;
use serde_json::{json, Value};
use webgpu_wasm::rim_movement::Shape;

#[derive(Deserialize)]
pub(super) struct MapFile {
    pub(super) radius: f32,
    pub(super) shapes: Vec<Shape>,
    pub(super) models: Vec<MapModel>,
    pub(super) anchors: Vec<[f32; 3]>,
}

#[derive(Deserialize)]
pub(super) struct MapModel {
    pub(super) name: String,
    pub(super) places: Vec<[f32; 6]>,
    #[serde(default)]
    pub(super) hulls: Vec<[usize; 2]>,
}

pub(super) fn scale_collisions(shapes: &mut [Shape], scale: f32) {
    for Shape { bounds, planes } in shapes {
        bounds.min_x *= scale;
        bounds.max_x *= scale;
        bounds.min_y *= scale;
        bounds.max_y *= scale;
        bounds.min_z *= scale;
        bounds.max_z *= scale;
        for plane in planes {
            plane.d *= scale;
        }
    }
}

pub(super) fn serialize_collisions(shapes: &[Shape]) -> Value {
    json!(shapes
        .iter()
        .map(|Shape { bounds, planes }| {
            let planes: Vec<_> = planes
                .iter()
                .map(|p| json!({"x":p.x,"y":p.y,"z":p.z,"d":p.d}))
                .collect();
            json!({
                "bounds": {
                    "minX": bounds.min_x, "maxX": bounds.max_x,
                    "minY": bounds.min_y, "maxY": bounds.max_y,
                    "minZ": bounds.min_z, "maxZ": bounds.max_z,
                },
                "planes": planes,
            })
        })
        .collect::<Vec<_>>())
}
