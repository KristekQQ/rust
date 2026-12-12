// A moving pressure crest rolls up into a pair of shearing eddies.
// Coordinates follow the travelled path so adjacent sections join across ticks.
struct Eye { vp: mat4x4<f32>, position: vec4<f32> };
@group(0) @binding(0) var<uniform> eye: Eye;
struct Vertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) field: vec4<f32>,  // angular coordinates, distance, local age
    @location(1) projected: vec4<f32>, // radial and tangential offsets in UV space
    @location(2) optical: vec2<f32>, // view incidence, directional highlight
};
@vertex
fn vs(@location(0) origin: vec4<f32>, @location(1) path: vec4<f32>,
      @location(2) timing: vec2<f32>, @location(3) param: vec3<f32>) -> Vertex {
    let d = origin.w + path.w*param.z;
    let age = clamp(timing.x-timing.y*param.z, 0., 1.);
    let dir = path.xyz;
    let helper = select(vec3(0.,1.,0.),vec3(1.,0.,0.),abs(dir.y)>.92);
    let u = normalize(cross(dir,helper));
    let v = cross(dir,u);
    let radial = param.x*u + param.y*v;
    let tangent = param.x*v - param.y*u;
    let phase = dot(origin.xyz - dir*origin.w,vec3(.61,.79,.93));
    let flow = 2.7*d - 5.3*age + phase;
    let twist = vec2(cos(flow),sin(flow));
    let curl = dot(param.xy,twist);
    let radius = (.0325 + .17*age*(2.-age)) * smoothstep(.58,.98,d);
    let spine = origin.xyz + dir*(path.w*param.z) +
        radius*age*(.55*(u*twist.x+v*twist.y) + .8*age*vec3(0.,1.,0.));
    let r = radius * (1. + (.11+.18*age)*curl + .09*sin(4.8*d-3.*age));
    let pos = spine + radial*r;
    let clip = eye.vp*vec4(pos,1.);
    let center = eye.vp*vec4(spine,1.);
    let lateral = eye.vp*vec4(spine+tangent*r,1.);
    let mid = center.xy / max(.08,center.w);
    let uvscale = vec2(.5,-.5);
    let offset = (clip.xy / max(.08,clip.w) - mid)*uvscale;
    let tangent_offset = (lateral.xy/max(.08,lateral.w)-mid)*uvscale;
    return Vertex(clip,vec4(param.xy,d,age),vec4(offset,tangent_offset),
        vec2(dot(radial,normalize(eye.position.xyz-pos)), dot(radial,normalize(vec3(-.42,.76,.51)))));
}
@group(1) @binding(0) var background: texture_2d<f32>;
@group(1) @binding(1) var linear_filter: sampler;
@fragment
fn fs(v: Vertex) -> @location(0) vec4<f32> {
    let uv = v.clip.xy / vec2<f32>(textureDimensions(background));
    let a = normalize(v.field.xy);
    let d = v.field.z;
    let t = v.field.w;
    let decay = (1.-smoothstep(.38,1.,t))*smoothstep(.62,1.25,d);
    // Two counter-rotating gradients break up the refracting sheet; the
    // density crests drift down the shot and shear out as the air relaxes.
    let f = 2.7*d - 5.3*t + .62*sin(1.4*d+4.*t);
    let g = -4.6*d + 7.2*t + .47*sin(2.2*d-3.*t);
    let eddy = dot(a,vec2(cos(f),sin(f)));
    let fold = dot(a,vec2(cos(g),sin(g)));
    let streak = smoothstep(.22,.98,eddy);
    let secondary = smoothstep(.48,.99,fold);
    let compression = sin(6.4*d-7.*t+1.2*eddy);
    let surface = .22 + .78*smoothstep(.0,.22,abs(v.optical.x));
    let opacity = decay * surface * (.34+.48*streak+.18*secondary);
    let deflection = v.projected.xy*(.42*compression + .92*eddy - .32*fold)
                   + v.projected.zw*(.47*fold-.29*eddy);
    // Bound the bend for a near-eye puff; the background should briefly flex
    // without pulling distant scenery or the HUD into the middle of the wake.
    let shift = deflection * decay / sqrt(1. + dot(deflection,deflection) / (.033*.033));
    let bent = textureSampleLevel(background,linear_filter,uv+shift,0.).rgb;
    // A small colour split follows strong gradients, never the whole eye image.
    let dispersion = shift * min(.045, .85 / max(1.,length(shift*vec2<f32>(textureDimensions(background)))));
    let fringe = textureSampleLevel(background,linear_filter,uv+shift+dispersion,0.).r;
    let roll = .60*eddy + .40*fold;
    let ridge = 1.-smoothstep(.05,.31+min(.25,fwidth(roll)),abs(roll-.32));
    let glint = ridge * (.38+.62*streak) * (.58+.42*v.optical.y);
    let shadow = (1.-smoothstep(.05,.31,abs(roll+.07))) * (.35+.65*secondary);
    let light = mix(vec3(fringe,bent.gb)*(.98+.09*compression-.30*shadow),vec3(.76,.98,1.),.64*glint);
    return vec4(light,opacity);
}
