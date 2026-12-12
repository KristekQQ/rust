// Fixed world-space slices integrate direct sunlight scattered by suspended dust.
struct View {
    vp: mat4x4<f32>,
    eye: vec4<f32>, // xyz: eye in world coordinates, w: sail plane z
    sun: vec4<f32>, // xyz: direction to the sun, w: equivalent solar blur slope
    rotor: vec4<f32>, // cos/sin rotation, center xy
    shadow_rect: vec4<f32>, // minimum xy, width and height
    solar_slopes: array<vec4<f32>, 5>,
};
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var shadows: texture_2d_array<u32>;
@group(0) @binding(2) var sails: texture_2d<f32>;
@group(0) @binding(3) var filtered: sampler;
@group(0) @binding(4) var dust_light: texture_2d_array<f32>;

// These bands match the layer centers in bake_sun_shadows.py. More samples
// immediately downstream of the canvas keep thin openings legible in motion.
const FAR_COUNT = 12u;
const MILL_COUNT = 24u;
const NEAR_COUNT = 12u;
const EYE_LAYER = FAR_COUNT + MILL_COUNT + NEAR_COUNT;
const SAIL_EXTENT = 7.2;
const GLARE_BOUNDS = vec2(.11, .11);

struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) plane: vec2<f32>,
    @location(2) @interpolate(flat) layer: u32,
    @location(3) @interpolate(flat) light_parameters: vec2<f32>,
};

fn sail_coverage(q: vec2<f32>, filter_width: f32) -> f32 {
    let p = q - view.rotor.zw;
    let local = vec2(dot(p, view.rotor.xy), dot(p, vec2(-view.rotor.y, view.rotor.x)));
    let uv = local / SAIL_EXTENT + .5;
    let lod = log2(max(1., filter_width * (512. / SAIL_EXTENT)));
    // The mask has clear guard texels and the sampler clamps at the edge.
    return textureSampleLevel(sails, filtered, uv, lod).r;
}

fn static_visibility(q: vec2<f32>, z: f32, direction: u32) -> f32 {
    let uv = (q - view.shadow_rect.xy) / view.shadow_rect.zw;
    if any(uv < vec2(0.)) || any(uv >= vec2(1.)) {
        return 1.;
    }
    let texel = vec2<i32>(uv * vec2<f32>(textureDimensions(shadows)));
    let depth = vec2<f32>(textureLoad(shadows, texel, i32(direction), 0).rg) * (62. / 65534.) - 56.;
    let clear = smoothstep(vec2(z - .07), vec2(z + .07), depth);
    return clear.r * clear.g;
}

fn eye_visibility() -> f32 {
    // All vertices of the glare quad use the same eye and solar disc.
    let distance = view.eye.z - view.eye.w;
    var visible = 0.;
    for (var direction = 0u; direction < 5u; direction++) {
        let q = view.eye.xy - distance * view.solar_slopes[direction].xy;
        var clear = static_visibility(q, view.eye.z, direction);
        if distance > 0. {
            // The five directions integrate the disc explicitly here.
            clear *= 1. - sail_coverage(q, 0.);
        }
        visible += clear;
    }
    return visible / 5.;
}

@vertex
fn vs(@builtin(vertex_index) i: u32, @location(0) bounds_uv: vec4<f32>,
      @location(1) layer: u32, @location(2) weight: f32) -> Vertex {
    let corners = array(
        vec2(0., 0.), vec2(1., 0.), vec2(1., 1.),
        vec2(0., 0.), vec2(1., 1.), vec2(0., 1.)
    );
    let solar_slope = view.solar_slopes[0].xy;
    if layer == EYE_LAYER {
        let offset = (corners[i] * 2. - 1.) * GLARE_BOUNDS;
        let world = vec3(view.eye.xy - (solar_slope + offset) * .42, view.eye.z - .42);
        return Vertex(view.vp * vec4(world, 1.), world, offset, layer,
            vec2(eye_visibility(), 0.));
    }

    var start: f32;
    var path: f32;
    var index: u32;
    if layer < FAR_COUNT {
        start = -39.;
        path = 19. / f32(FAR_COUNT);
        index = layer;
    } else if layer < FAR_COUNT + MILL_COUNT {
        start = -20.;
        path = 9. / f32(MILL_COUNT);
        index = layer - FAR_COUNT;
    } else {
        start = -11.;
        path = 10.5 / f32(NEAR_COUNT);
        index = layer - FAR_COUNT - MILL_COUNT;
    }

    let z = start + (f32(index) + .5) * path;
    let q = view.shadow_rect.xy + mix(bounds_uv.xy, bounds_uv.zw, corners[i]) * view.shadow_rect.zw;
    let from_sail = z - view.eye.w;
    let world = vec3(q + from_sail * solar_slope, z);
    let solar_blur = max(0., from_sail) * view.sun.w;
    return Vertex(view.vp * vec4(world, 1.), world, q, layer, vec2(path * weight, solar_blur));
}

fn eye_scatter(in: Vertex) -> vec4<f32> {
    let angle = abs(in.plane);
    let edge = 1. - smoothstep(.72, 1., max(angle.x / GLARE_BOUNDS.x, angle.y / GLARE_BOUNDS.y));
    let radius_sq = dot(angle, angle);
    let core = .17 * exp(-radius_sq * 2500.);
    let halo = .035 * exp(-radius_sq * 260.);
    return vec4(vec3(1., .94, .79) * (edge * (core + halo) * in.light_parameters.x), 1.);
}

@fragment
fn fs(in: Vertex) -> @location(0) vec4<f32> {
    if in.layer == EYE_LAYER {
        return eye_scatter(in);
    }
    let uv = (in.plane - view.shadow_rect.xy) / view.shadow_rect.zw;
    let margin = min(min(uv.x, 1. - uv.x), min(uv.y, 1. - uv.y));
    let edge = smoothstep(0., .13, margin);
    let delta = in.world - view.eye.xyz;
    let sight = delta * inverseSqrt(max(.0001, dot(delta, delta)));
    let path = in.light_parameters.x / max(.4, abs(sight.z));
    let footprint = abs(sight.xy - sight.z * view.solar_slopes[0].xy) * path;

    // Filter the baked irradiance across the ray segment represented by this slice.
    let texels = vec2<f32>(textureDimensions(dust_light));
    let span = footprint * texels / view.shadow_rect.zw;
    let lod = min(3., log2(max(1., max(span.x, span.y))));
    let light = textureSampleLevel(dust_light, filtered, uv, i32(in.layer), lod).r;
    if light == 0. {
        return vec4(0.);
    }

    var sunlight = light;
    if in.world.z > view.eye.w {
        let z_blur = max(footprint.x, footprint.y);
        let sun_blur = in.light_parameters.y;
        let filter_width = sqrt(sun_blur * sun_blur + z_blur * z_blur);
        sunlight *= 1. - sail_coverage(in.plane, filter_width);
    }
    // Henyey-Greenstein phase function, normalized to one at forward scatter
    // (g = 0.65). Low optical depth makes single scatter linear in path length.
    let cosine = clamp(dot(sight, view.sun.xyz), -1., 1.);
    let phase_base = .1225 + 1.3 * (1. - cosine);
    let phase = .042875 * inverseSqrt(phase_base * phase_base * phase_base);
    let radiance = .065 * edge * sunlight * phase * path;
    return vec4(vec3(1., .86, .60) * radiance, 1.);
}
