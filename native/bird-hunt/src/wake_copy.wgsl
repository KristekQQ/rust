@vertex
fn screen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = array(vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
    return vec4(p[i],0.,1.);
}
@group(0) @binding(0) var scene: texture_2d<f32>;
@fragment
fn copy_eye(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(scene,vec2<i32>(p.xy),0);
}
