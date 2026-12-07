struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@group(0) @binding(0) var<uniform> layer: vec4<f32>;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var frame_sampler: sampler;

@vertex fn vs_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    let points = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    let p = points[index];
    let depth = layer.x + dot(p, layer.zw);
    return VertexOutput(vec4(p, depth, 1.0), vec2(p.x + 1.0, 1.0 - p.y) * 0.5);
}

@fragment fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let rgba = textureSample(frame, frame_sampler, input.uv);
    return vec4(rgba.rgb, rgba.a * layer.y);
}
