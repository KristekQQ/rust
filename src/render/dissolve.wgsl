// Shared by cut surfaces, their edge glow and articulated glTF pieces. Mesh-local cells stay
// attached during motion; two scales make connected angular clusters, with
// slanted fronts inside the small cells rather than whole-face popping.
fn dissolve_hash(cell: vec3<f32>) -> f32 {
    let seed = fract(cell * vec3<f32>(0.1031, 0.1030, 0.0973));
    let mixed = seed + dot(seed, seed.yzx + vec3<f32>(33.33));
    return fract((mixed.x + mixed.y) * mixed.z);
}
fn dissolve_field(local_pos: vec3<f32>) -> f32 {
    let grid = local_pos * 5.0;
    let coarse = dissolve_hash(floor(grid * 0.5));
    let fine = dissolve_hash(floor(grid));
    let slope = dot(fract(grid), vec3<f32>(0.43, 0.35, 0.22));
    return 0.02 + 0.96 * (coarse * 0.58 + fine * 0.27 + slope * 0.15);
}

fn dissolve_radiance(pigment: vec3<f32>, rim: f32) -> vec3<f32> {
    let peak = max(max(pigment.r, pigment.g), pigment.b);
    let hue = max(pigment, vec3<f32>(0.0)) / max(peak, 0.001);
    let rim_color = mix(vec3<f32>(0.015, 0.75, 1.0), hue, 0.12);
    let radiance = rim_color * rim * 3.5 + vec3<f32>(1.0) * pow(rim, 4.0) * 2.8;
    return radiance;
}
