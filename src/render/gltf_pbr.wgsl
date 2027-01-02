struct SpriteAtlasBand { frames:vec4<u32>, rect:vec4<f32>, tiles:vec4<u32> };
struct Light {
    position: vec3<f32>,
    _pad_p: f32,
    color: vec3<f32>,
    _pad_c: f32,
};

const LIGHT_COUNT: u32 = 4u;

struct SceneUniforms {
    view_projection: mat4x4<f32>,
    camera_pos: vec3<f32>,
    _pad0: f32,
    lights: array<Light, LIGHT_COUNT>,
    guide_padding: array<vec4<f32>,3>,
    appearance_sky: vec4<f32>,
    appearance_ground: vec4<f32>,
    appearance_sun: vec4<f32>,
    appearance_fog: vec4<f32>,
    appearance_params: vec4<f32>,
    appearance_shadow: vec4<f32>,
};

@group(0) @binding(0) var<uniform> scene: SceneUniforms;

struct EffectsUniforms {
    shadow_matrices:array<mat4x4<f32>,4>, reflection_matrix:mat4x4<f32>,
    clip_plane:vec4<f32>, params:vec4<f32>, shadow_layers:vec4<u32>,
};
@group(1) @binding(0) var<uniform> effects:EffectsUniforms;
@group(1) @binding(1) var static_shadow:texture_depth_2d;
@group(1) @binding(2) var dynamic_shadow:texture_depth_2d;
@group(1) @binding(3) var shadow_sampler:sampler_comparison;
@group(1) @binding(4) var reflection_texture:texture_2d<f32>;
@group(1) @binding(5) var reflection_sampler:sampler;
@group(1) @binding(6) var static_shadow_1:texture_depth_2d;
@group(1) @binding(7) var dynamic_shadow_1:texture_depth_2d;
@group(1) @binding(8) var static_shadow_2:texture_depth_2d;
@group(1) @binding(9) var dynamic_shadow_2:texture_depth_2d;
@group(1) @binding(10) var static_shadow_3:texture_depth_2d;
@group(1) @binding(11) var dynamic_shadow_3:texture_depth_2d;
// Select resources and occupied layers once; preserve all nine ordered PCF taps.
fn filter_shadow_0(uv:vec2<f32>,depth:f32,texel:vec2<f32>,layers:u32)->f32 {
    if(layers==1u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=textureSampleCompareLevel(static_shadow,shadow_sampler,sample_uv,depth);
        }}
        return visibility/9.0;
    }
    if(layers==2u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(1.0,textureSampleCompareLevel(dynamic_shadow,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    if(layers==3u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(textureSampleCompareLevel(static_shadow,shadow_sampler,sample_uv,depth),textureSampleCompareLevel(dynamic_shadow,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    return 1.0;
}

// Select resources and occupied layers once; preserve all nine ordered PCF taps.
fn filter_shadow_1(uv:vec2<f32>,depth:f32,texel:vec2<f32>,layers:u32)->f32 {
    if(layers==1u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=textureSampleCompareLevel(static_shadow_1,shadow_sampler,sample_uv,depth);
        }}
        return visibility/9.0;
    }
    if(layers==2u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(1.0,textureSampleCompareLevel(dynamic_shadow_1,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    if(layers==3u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(textureSampleCompareLevel(static_shadow_1,shadow_sampler,sample_uv,depth),textureSampleCompareLevel(dynamic_shadow_1,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    return 1.0;
}

// Select resources and occupied layers once; preserve all nine ordered PCF taps.
fn filter_shadow_2(uv:vec2<f32>,depth:f32,texel:vec2<f32>,layers:u32)->f32 {
    if(layers==1u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=textureSampleCompareLevel(static_shadow_2,shadow_sampler,sample_uv,depth);
        }}
        return visibility/9.0;
    }
    if(layers==2u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(1.0,textureSampleCompareLevel(dynamic_shadow_2,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    if(layers==3u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(textureSampleCompareLevel(static_shadow_2,shadow_sampler,sample_uv,depth),textureSampleCompareLevel(dynamic_shadow_2,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    return 1.0;
}

// Select resources and occupied layers once; preserve all nine ordered PCF taps.
fn filter_shadow_3(uv:vec2<f32>,depth:f32,texel:vec2<f32>,layers:u32)->f32 {
    if(layers==1u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=textureSampleCompareLevel(static_shadow_3,shadow_sampler,sample_uv,depth);
        }}
        return visibility/9.0;
    }
    if(layers==2u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(1.0,textureSampleCompareLevel(dynamic_shadow_3,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    if(layers==3u) {
        var visibility=0.0;
        for(var y=-1;y<=1;y++) {for(var x=-1;x<=1;x++) {
            let sample_uv=uv+vec2<f32>(f32(x),f32(y))*texel;
            visibility+=min(textureSampleCompareLevel(static_shadow_3,shadow_sampler,sample_uv,depth),textureSampleCompareLevel(dynamic_shadow_3,shadow_sampler,sample_uv,depth));
        }}
        return visibility/9.0;
    }
    return 1.0;
}
fn shadow_visibility(index:u32,world:vec3<f32>,normal:vec3<f32>,light_direction:vec3<f32>)->f32 {
    if(effects.shadow_layers[index]==0u) { return 1.0; }
    // Receiver normal offset follows the authored shadow profile; zero for legacy scenes.
    let shadow_world=world+normal*scene.appearance_ground.w;
    let clip=effects.shadow_matrices[index]*vec4(shadow_world,1.0);
    let ndc=clip.xyz/clip.w;
    if (clip.w<=0.0 || ndc.z<=0.0 || ndc.z>=1.0 || any(abs(ndc.xy)>vec2(1.0))) {return 1.0;}
    let uv=ndc.xy*vec2(0.5,-0.5)+vec2(0.5);
    let bias=effects.params.w*(1.0+2.0*(1.0-max(dot(normal,light_direction),0.0)));
    let depth=ndc.z-bias;
    let texel=1.0/vec2<f32>(textureDimensions(static_shadow));
    let layers=effects.shadow_layers[index];
    switch index {
        case 0u: { return filter_shadow_0(uv,depth,texel,layers); }
        case 1u: { return filter_shadow_1(uv,depth,texel,layers); }
        case 2u: { return filter_shadow_2(uv,depth,texel,layers); }
        case 3u: { return filter_shadow_3(uv,depth,texel,layers); }
        default: { return 1.0; }
    }
}


struct Material { base:vec4<f32>, emissive:vec4<f32>, factors:vec4<f32>, uv:vec4<u32>, extra:vec4<f32>, options:vec4<f32>, model:mat4x4<f32>, normal:mat4x4<f32>, transform:vec4<f32>, sprite:vec4<f32>, billboard_camera:vec4<f32>, sprite_view:vec4<f32>, sprite_direction0:vec4<f32>, sprite_direction1:vec4<f32>, sprite_atlas:array<SpriteAtlasBand,8> };
@group(3) @binding(0) var<uniform> material:Material;
@group(2) @binding(0) var base_map:texture_2d<f32>;
@group(2) @binding(1) var base_sampler:sampler;
@group(2) @binding(2) var mr_map:texture_2d<f32>;
@group(2) @binding(3) var mr_sampler:sampler;
@group(2) @binding(4) var normal_map:texture_2d<f32>;
@group(2) @binding(5) var normal_sampler:sampler;
@group(2) @binding(6) var ao_map:texture_2d<f32>;
@group(2) @binding(7) var ao_sampler:sampler;
@group(2) @binding(8) var emissive_map:texture_2d<f32>;
@group(2) @binding(9) var emissive_sampler:sampler;
struct Input { @location(0) position:vec3<f32>, @location(1) normal:vec3<f32>, @location(2) tangent:vec4<f32>, @location(3) uv0:vec2<f32>, @location(4) uv1:vec2<f32>, @location(5) uv2:vec2<f32>, @location(6) uv3:vec2<f32>, @location(7) uv4:vec2<f32>, @location(8) color:vec4<f32> };
struct Output { @builtin(position) pos:vec4<f32>, @location(0) world:vec3<f32>, @location(1) normal:vec3<f32>, @location(2) tangent:vec4<f32>, @location(3) uv0:vec2<f32>, @location(4) uv1:vec2<f32>, @location(5) uv2:vec2<f32>, @location(6) uv3:vec2<f32>, @location(7) uv4:vec2<f32>, @location(8) color:vec4<f32>, @location(9) @interpolate(flat) sprite_frame:f32, @location(10) @interpolate(flat) sprite_mirror:f32, @location(11) @interpolate(flat) sprite_region:vec4<f32> };
// CPU-deformed draws retain the existing world-space path.
fn transform_unit(v:vec3<f32>)->vec3<f32> {
    let length_squared=dot(v,v);
    if(length_squared>0.0) {
        let inverse_length=1.0/sqrt(length_squared);
        // Match normalize_or_zero for overflow/underflow as well as zero.
        if(inverse_length>0.0 && inverse_length<=3.402823466e38) { return v*inverse_length; }
    }
    return vec3(0.0);
}
@vertex fn vs_main(v:Input)->Output {
    var o:Output;
    o.sprite_frame=material.sprite.z;
    o.sprite_mirror=material.transform.x;
    o.sprite_region=vec4(0.0,0.0,1.0,1.0);
    var local_position=v.position; var local_normal=v.normal; var local_tangent=v.tangent;
    // GPU_SKIN_VERTEX
    o.world=local_position; o.normal=local_normal; o.tangent=local_tangent;
    if(material.transform.y>0.5) {
        o.world=(material.model*vec4(local_position,1.0)).xyz;
        o.normal=transform_unit((material.normal*vec4(local_normal,0.0)).xyz);
        o.tangent=vec4(transform_unit((material.model*vec4(local_tangent.xyz,0.0)).xyz),local_tangent.w*material.transform.x);
    }
    if(material.sprite.x>0.0) {
        let center=material.model[3].xyz;
        let camera=select(scene.camera_pos,material.billboard_camera.xyz,material.billboard_camera.w>0.5);
        // The shared XR head position keeps one world-space plane for both eyes.
        // Rotate about the authored foot anchor (local y=0), including pitch.
        let delta=camera-center;
        let distance=length(delta);
        let facing=select(vec3(0.0,0.0,1.0),delta/max(distance,0.00001),distance>0.00001);
        let directional=material.sprite_direction0.x>0.0 && material.sprite.z<material.sprite_direction0.x;
        let heading_raw=vec3(material.model[2].x,0.0,material.model[2].z);
        let heading=select(vec3(0.0,0.0,1.0),heading_raw/max(length(heading_raw),0.00001),length(heading_raw)>0.00001);
        let heading_right=vec3(heading.z,0.0,-heading.x);
        let pole_right=select(vec3(1.0,0.0,0.0),-heading_right,directional);
        let horizontal=vec3(facing.z,0.0,-facing.x);
        let horizontal_length=length(horizontal);
        // At the vertical pole world-up cannot define a right vector. A fixed
        // world-X fallback is finite and identical for both eyes, even overhead.
        var right=select(pole_right,horizontal/max(horizontal_length,0.00001),horizontal_length>0.00001);
        var basis_facing=facing;
        let elevation=asin(clamp(facing.y,-1.0,1.0));
        let below=material.sprite_view.x>0.0 && material.sprite_view.y<0.0 && elevation<=material.sprite_view.y;
        if(below) {
            // Underside overrides azimuth; retain the authoritative wing phase.
            o.sprite_frame=material.sprite.z+material.sprite_view.x;
            o.sprite_mirror=1.0;
            // Continue towards vertical under the bird; a fixed pitch would
            // flip its horizontal normal as the viewer crosses the flight path.
            let pitch=min(elevation,material.sprite_view.w);
            basis_facing=cross(right,vec3(0.0,1.0,0.0))*cos(pitch)+vec3(0.0,1.0,0.0)*sin(pitch);
            // Belly artwork points up along flight, including directly below.
            // Selected negative elevations keep heading away from this normal.
            let flight_up=normalize(heading-basis_facing*dot(heading,basis_facing));
            right=normalize(cross(flight_up,basis_facing));
        } else if(directional) {
            // Select a camera-relative walking band once per vertex. Exact
            // overhead has no azimuth: use finite heading-based rear fallback.
            let to_camera_raw=vec3(delta.x,0.0,delta.z);
            let to_camera=select(-heading,to_camera_raw/max(length(to_camera_raw),0.00001),length(to_camera_raw)>0.00001);
            let azimuth=atan2(dot(to_camera,heading_right),dot(to_camera,heading));
            let sector=u32(floor(abs(azimuth)/0.78539816339+0.5));
            var start=material.sprite_direction0.y;
            if(sector==1u) { start=material.sprite_direction0.z; }
            if(sector==2u) { start=material.sprite_direction0.w; }
            if(sector==3u) { start=material.sprite_direction1.x; }
            if(sector>=4u) { start=material.sprite_direction1.y; }
            o.sprite_frame=material.sprite.z+start;
            o.sprite_mirror=select(1.0,-1.0,azimuth>0.0 && sector>0u && sector<4u);
            let pitch=clamp(asin(clamp(facing.y,-1.0,1.0)),-1.1344640138,1.1344640138);
            basis_facing=cross(right,vec3(0.0,1.0,0.0))*cos(pitch)+vec3(0.0,1.0,0.0)*sin(pitch);
        } else if(material.sprite_view.x>0.0) {
            let elevated=material.sprite_view.y>0.0 && elevation>=material.sprite_view.y;
            // Top-down idle art stays aligned with the incoming walking direction.
            // Moving the viewer across the foot anchor must not spin the resting pose.
            if(elevated && material.sprite_direction0.x>0.0) { right=heading_right; }
            o.sprite_frame+=select(0.0,material.sprite_view.x,elevated);
            let pitch=select(clamp(elevation,-material.sprite_view.z,material.sprite_view.z),material.sprite_view.w,elevated);
            basis_facing=cross(right,vec3(0.0,1.0,0.0))*cos(pitch)+vec3(0.0,1.0,0.0)*sin(pitch);
        }
        if((material.sprite_atlas[0].tiles.w&0xfe000000u)==0xba000000u) {
            // Fragments retain the authoritative hit plane for every observer.
            right=normalize(material.model[0].xyz)*material.transform.x;
            basis_facing=normalize(material.model[2].xyz);
        }
        let up=cross(basis_facing,right);
        o.world=center+right*(local_position.x*length(material.model[0].xyz))+up*(local_position.y*length(material.model[1].xyz))+basis_facing*(local_position.z*length(material.model[2].xyz));
        o.normal=basis_facing;
        if((material.sprite_atlas[0].tiles.w & 0x00400000u)!=0u) {
            let selected=u32(o.sprite_frame);
            if(selected<8u) { o.sprite_frame=f32(64u+selected%2u); }
            else if(selected<16u) { o.sprite_frame=70.0; }
            else if(selected<32u) { o.sprite_frame=71.0; }
            else if(selected<40u) { o.sprite_frame=f32(66u+selected%2u); }
            else if(selected<48u) { o.sprite_frame=f32(68u+selected%2u); }
        }
        let grid=material.sprite.xy;
        o.sprite_region=vec4(vec2(o.sprite_frame%grid.x,floor(o.sprite_frame/grid.x))/grid,vec2(1.0)/grid);
        if(material.sprite_atlas[0].frames.y>0u) {
            let frame=u32(o.sprite_frame);
            for(var i=0u;i<8u;i++) {
                let band=material.sprite_atlas[i];
                if(band.frames.y>0u && frame>=band.frames.x && frame-band.frames.x<band.frames.y) {
                    let index=(frame-band.frames.x)%max(band.frames.z,1u);
                    var tile_offset=index;
                    if(band.tiles.y>0u) { tile_offset=(band.tiles.z>>(index*4u))&15u; }
                    let tile=band.frames.w+tile_offset;
                    o.sprite_region=vec4(band.rect.xy+vec2<f32>(f32(tile%max(band.tiles.x,1u)),f32(tile/max(band.tiles.x,1u)))*band.rect.zw,band.rect.zw);
                    break;
                }
            }
        }
    }
    o.pos=scene.view_projection*vec4(o.world,1.0);
    o.uv0=v.uv0; o.uv1=v.uv1; o.uv2=v.uv2; o.uv3=v.uv3; o.uv4=v.uv4; o.color=v.color;
    return o;
}
fn uv(v:Output,index:u32)->vec2<f32> { return select(v.uv0,v.uv1,index==1u); }
fn linear_color(c:vec3<f32>)->vec3<f32> { return select(c/12.92,pow((c+vec3(0.055))/1.055,vec3(2.4)),c>vec3(0.04045)); }
// Rust specializes these sample expressions by actual map presence. Keep the
// fallback normal decoder and complete derivative/TBN path in surface unchanged.
fn sample_base(uv:vec2<f32>,frame:f32,mirror:f32,region:vec4<f32>)->vec4<f32> {
    var atlas_uv=uv;
    if(material.sprite.x>0.0) {
        let inset=vec2(0.5)/(vec2<f32>(textureDimensions(base_map))*region.zw);
        // Billboard geometry deliberately uses absolute scale; preserve root mirroring in UVs.
        let sprite_uv=vec2(select(uv.x,1.0-uv.x,mirror<0.0),uv.y);
        atlas_uv=region.xy+clamp(sprite_uv,inset,vec2(1.0)-inset)*region.zw;
    }
    let texel=textureSample(base_map,base_sampler,atlas_uv);
    let clip=material.sprite_atlas[0].tiles.w;
    if(material.sprite.x>0.0 && (clip&0xfe000000u)==0xba000000u) {
        // Clip geometry UVs, independently of the frozen artwork's mirror flag.
        let angle=f32(clip&4095u)*(6.28318530718/4096.0);
        let offset=(f32((clip>>12u)&4095u)-2048.0)/2047.0;
        let distance=dot(vec2(cos(angle),sin(angle)),uv-vec2(0.5))-offset;
        let positive=(clip&0x01000000u)!=0u;
        if(select(distance>0.0,distance<=0.0,positive)) { discard; }
    }
    return texel;
}
fn sample_mr(uv:vec2<f32>)->vec4<f32> { return textureSample(mr_map,mr_sampler,uv); }
fn sample_normal(uv:vec2<f32>)->vec4<f32> { return textureSample(normal_map,normal_sampler,uv); }
fn sample_ao(uv:vec2<f32>)->vec4<f32> { return textureSample(ao_map,ao_sampler,uv); }
fn sample_emissive(uv:vec2<f32>)->vec4<f32> { return textureSample(emissive_map,emissive_sampler,uv); }
// Replace red textile pigment in linear space. Keep dark folds, neutral
// edging and warm metal from the same mip-filtered base sample.
fn dye_red(t:vec4<f32>)->vec4<f32> {
    let chroma=t.r-max(t.g*2.35,t.b*1.12);
    let coverage=smoothstep(0.04,0.44,chroma/max(t.r,0.002));
    let dyed=material.emissive.rgb*(t.r*1.65+sqrt(t.r)*0.46)+vec3(min(t.g,t.b));
    return vec4(mix(t.rgb,dyed,coverage),t.a);
}
fn base_color(v:Output)->vec4<f32> { let t=sample_base(v.uv0,v.sprite_frame,v.sprite_mirror,v.sprite_region); return t*material.base*v.color; }
fn alpha_test(alpha:f32) { if(material.extra.y==1.0 && alpha<material.extra.x) { discard; } }
// Only the opaque, unclipped color variant omits this call. Shadow alpha tests
// remain separate so their material coverage is never specialized away.
fn surface_alpha_clip(v:Output,alpha:f32) {
    alpha_test(alpha);
    if(effects.params.z>0.5 && dot(effects.clip_plane,vec4(v.world,1.0)) < -0.001) { discard; }
}
fn unit(v:vec3<f32>)->vec3<f32> { return v*inverseSqrt(max(dot(v,v),0.000000000001)); }
fn surface(v:Output,front:bool)->vec4<f32> {
    let base=base_color(v);
    // Standard unlit uses base color only. Its uniform branch skips PBR work;
    // line/point mode 1 retains the existing base-plus-emission behavior below.
    // Opt-in bounded source glare: depth-tested geometry, no screen-space pass.
    if(material.extra.w==3.0) {
        let facing=max(0.0,dot(unit(v.normal),unit(scene.camera_pos-v.world)));
        let alignment=smoothstep(0.80,0.985,facing);
        let r=length(v.uv0*2.0-vec2(1.0));
        let halo=pow(max(0.0,1.0-r),2.0);
        let core=1.0-smoothstep(0.04,0.30,r);
        let alpha=clamp(base.a*alignment*(halo*0.85+core*0.65),0.0,0.96);
        surface_alpha_clip(v,alpha);
        return vec4(appearance_color(base.rgb*2.5,1.0/v.pos.w),alpha);
    }
    if(material.extra.w==2.0) {
        surface_alpha_clip(v,base.a);
        return vec4(appearance_color(base.rgb,1.0/v.pos.w),base.a);
    }
    let normal_variation=max(abs(dpdx(unit(v.normal))),abs(dpdy(unit(v.normal))));
    let p1=dpdx(v.world); let p2=dpdy(v.world); let u1=dpdx(v.uv2); let u2=dpdy(v.uv2);
    let emission=sample_emissive(v.uv4).rgb*material.emissive.rgb;
    surface_alpha_clip(v,base.a);
    if(material.extra.w>0.5) { return vec4(appearance_color(base.rgb+emission,1.0/v.pos.w),base.a); }
    var n=unit(v.normal); let view=unit(scene.camera_pos-v.world);
    if(material.options.w>0.5) {
        let geometric=cross(p1,p2);
        if(dot(geometric,geometric)>0.0000000001) {
            n=unit(geometric);
            if(dot(n,view)<0.0) { n=-n; }
        }
    }
    // Screen-space handedness differs between LH main and reflected passes.
    if(material.extra.z>0.5 && dot(n,view)<0.0) { n=-n; }
    let mapped=sample_normal(v.uv2).xyz*2.0-vec3(1.0);
    let scaled=vec3(mapped.xy*material.factors.z,mapped.z);
    var t=unit(v.tangent.xyz-n*dot(n,v.tangent.xyz));
    var b=cross(n,t)*v.tangent.w;
    if(dot(v.tangent.xyz,v.tangent.xyz)<0.01) {
        let det=u1.x*u2.y-u1.y*u2.x;
        if(abs(det)>0.0000001) { t=unit((p1*u2.y-p2*u1.y)/det); b=unit((-p1*u2.x+p2*u1.x)/det); }
        else { t=unit(cross(select(vec3(0.0,1.0,0.0),vec3(1.0,0.0,0.0),abs(n.y)>0.9),n)); b=cross(n,t); }
    }
    n=unit(t*scaled.x+b*scaled.y+n*scaled.z);
    let mr=sample_mr(v.uv1);
    let metallic=clamp(material.factors.x*mr.b,0.0,1.0); let rough=clamp(max(0.045,material.factors.y*mr.g)+select(0.0,max(max(normal_variation.x,normal_variation.y),normal_variation.z),scene.appearance_sky.w>0.5 && scene.appearance_params.y>0.5),0.045,1.0);
    let ao=mix(1.0,sample_ao(v.uv3).r,material.factors.w);
    let f0=mix(vec3(0.04),base.rgb,metallic); let nv=max(dot(n,view),0.0001); let a=rough*rough; let a2=a*a;
    var color=base.rgb*(1.0-metallic)*select(vec3(0.1),appearance_ambient(n),scene.appearance_sky.w>0.5)*ao;
    for(var i=0u;i<LIGHT_COUNT;i++) {
        if(all(scene.lights[i].color==vec3(0.0))) {continue;}
        let delta=scene.lights[i].position-v.world; let l=select(unit(delta),scene.appearance_sun.xyz,scene.appearance_sky.w>0.5 && i==0u); let h=unit(l+view); let nl=max(dot(n,l),0.0); let nh=max(dot(n,h),0.0); let vh=max(dot(view,h),0.0);
        let d=a2/(3.14159265*pow(nh*nh*(a2-1.0)+1.0,2.0));
        let gv=2.0*nv/(nv+sqrt(a2+(1.0-a2)*nv*nv)); let gl=2.0*nl/max(nl+sqrt(a2+(1.0-a2)*nl*nl),0.0001);
        let f=f0+(vec3(1.0)-f0)*pow(1.0-vh,5.0); let spec=d*gv*gl*f/max(4.0*nv*nl,0.0001);
        var visibility=1.0; if(nl>0.0 && i<u32(effects.params.x) && material.options.y>0.5) { visibility=shadow_visibility(i,v.world,n,l); }
        color+=((vec3(1.0)-f)*(1.0-metallic)*base.rgb/3.14159265+spec)*scene.lights[i].color*nl*visibility;
    }
    color+=emission;
    if(effects.params.y>0.5 && material.options.z>0.5 && material.options.x>0.0) {
        let r=effects.reflection_matrix*vec4(v.world,1.0); let u=r.xy/r.w*vec2(0.5,-0.5)+vec2(0.5);
        if(r.w>0.0 && all(u>=vec2(0.0)) && all(u<=vec2(1.0))) { color=mix(color,textureSampleLevel(reflection_texture,reflection_sampler,u,0.0).rgb,material.options.x); }
    }
    return vec4(appearance_color(color,1.0/v.pos.w),base.a);
}
@fragment fn fs_main(v:Output,@builtin(front_facing) front:bool)->@location(0) vec4<f32> { let c=surface(v,front); return vec4(c.rgb,select(1.0,c.a,material.extra.y==2.0)); }
@fragment fn fs_material_mask(v:Output,@builtin(front_facing) front:bool)->@location(0) vec4<f32> { let c=surface(v,front); return vec4(c.rgb,material.options.x); }
struct PostSurface { @location(0) color:vec4<f32>, @location(1) depth:vec4<f32> };
@fragment fn fs_postprocess(v:Output,@builtin(front_facing) front:bool)->PostSurface { var o:PostSurface; let c=surface(v,front); o.color=vec4(c.rgb,material.options.x); var e=fract(min(v.pos.z,0.9999999)*vec3(1.0,255.0,65025.0)); e-=e.yzz*vec3(1.0/255.0,1.0/255.0,0.0); o.depth=vec4(e,1.0); return o; }
@fragment fn fs_shadow(v:Output) { alpha_test(base_color(v).a); if(material.extra.y==2.0 && base_color(v).a<0.5) { discard; } }

// GPU_SKIN_BEGIN
@group(3) @binding(1) var<uniform> skin_palette:array<mat4x4<f32>,128>;
struct DeformedVertex { position:vec3<f32>, normal:vec3<f32>, tangent:vec4<f32> };
fn finite_vector(v:vec3<f32>)->bool { return all(abs(v)<=vec3(3.402823466e38)); }
fn skin_vertex(v:Input)->DeformedVertex {
    var skin=mat4x4<f32>(vec4(0.0),vec4(0.0),vec4(0.0),vec4(0.0));
    var influenced=false;
    for(var i=0u;i<4u;i=i+1u) {
        if(v.weights0[i]!=0.0) { skin=skin+skin_palette[v.joints0[i]]*v.weights0[i]; influenced=true; }
    }
    for(var i=0u;i<4u;i=i+1u) {
        if(v.weights1[i]!=0.0) { skin=skin+skin_palette[v.joints1[i]]*v.weights1[i]; influenced=true; }
    }
    if(!influenced) { skin=mat4x4<f32>(vec4(1.0,0.0,0.0,0.0),vec4(0.0,1.0,0.0,0.0),vec4(0.0,0.0,1.0,0.0),vec4(0.0,0.0,0.0,1.0)); }
    let linear=mat3x3<f32>(skin[0].xyz,skin[1].xyz,skin[2].xyz);
    let cofactors=mat3x3<f32>(cross(linear[1],linear[2]),cross(linear[2],linear[0]),cross(linear[0],linear[1]));
    let determinant=dot(linear[0],cofactors[0]);
    var n=linear*v.normal;
    if(determinant!=0.0) {
        let inverse_transpose=cofactors*(1.0/determinant);
        if(finite_vector(inverse_transpose[0]) && finite_vector(inverse_transpose[1]) && finite_vector(inverse_transpose[2])) { n=inverse_transpose*v.normal; }
    }
    n=transform_unit(n);
    if(dot(n,n)==0.0) { n=vec3(0.0,1.0,0.0); }
    let transformed_tangent=linear*v.tangent.xyz;
    let t=transform_unit(transformed_tangent-n*dot(n,transformed_tangent));
    return DeformedVertex((skin*vec4(v.position,1.0)).xyz,n,vec4(t,v.tangent.w*select(1.0,-1.0,determinant<0.0)));
}
// GPU_SKIN_END
