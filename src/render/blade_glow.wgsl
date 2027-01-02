struct Frame {
    vp: mat4x4f,
    model: array<mat4x4f,2>,
    eye_time: vec4f,
    impact: vec4f,
    skills: vec4f,
    panel: vec4f,
    stroke: vec4f,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var flow: texture_2d<f32>;
@group(0) @binding(2) var linear_wrap: sampler;

struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) tint: vec3f,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) profile: vec2f,
}
fn side(axis:vec3f,to_eye:vec3f)->vec3f {
    let v=cross(axis,to_eye);
    return v*inverseSqrt(max(0.0000001,dot(v,v)));
}
fn glow(x:f32)->f32 {return exp2(-x*x);}
@vertex
fn vs(@location(0) base:vec4f, @location(1) props:vec4f)->Vertex {
    let kind=u32(base.w);
    let u=props.x;
    let v=props.y;
    let t=frame.eye_time.w;
    let eye=frame.eye_time.xyz;
    let heat=frame.skills.x;
    if(kind==0u){
        // Sparks fly out of the hit in world space, independently of the hand.
        let age=frame.impact.w;
        let life=1.-age;
        // The small spectator duelist wields 20% scale steel. Narrow
        // these sparks to glancing streaks so a close shot still reads
        // the cutting hand. Keep the full-size first-person burst below.
        let steel=max(length(frame.model[0][0].xyz),length(frame.model[1][0].xyz));
        if(steel>0. && steel<0.45){
            let seed=props.z;
            let stretch=(0.036+seed*0.105)*(0.55+life*0.45);
            let radius=(0.10+seed*0.36)*(1.-life*life);
            let center=frame.impact.xyz+base.xyz*(radius+u*stretch)-vec3f(0.,age*age*0.18,0.);
            let width=(0.0015+0.0038*seed)*life;
            let p=center+side(base.xyz,eye-center)*v*width;
            let color=mix(vec3f(0.06,0.66,1.9),vec3f(1.38,1.8,2.4),seed*seed);
            return Vertex(frame.vp*vec4f(p,1.),props.xy,color*life*life,kind,vec2f(0.));
        }
        let offset=base.xyz*((0.22+props.z*0.52)*(1.-life*life)+0.085*u*life);
        let center=frame.impact.xyz+offset-vec3f(0.,age*age*0.23,0.);
        let width=(0.008+props.z*0.013)*life;
        let p=center+side(base.xyz,eye-center)*v*width;
        return Vertex(frame.vp*vec4f(p,1.),props.xy,life*vec3f(0.28,1.35,3.8),kind,vec2f(0.));
    }
    let m=frame.model[u32(props.w)];
    if(m[3].w==0. || (kind<=2u && heat<0.5)){
        return Vertex(vec4f(2.,2.,2.,1.),vec2f(0.),vec3f(0.),kind,vec2f(0.));
    }
    let center=(m*vec4f(base.xyz,1.)).xyz;
    let axis=-m[2].xyz;
    let to_eye=eye-center;
    let scale=length(m[0].xyz);
    let pulse=0.5+0.5*cos(4.85*t);
    let beat=pulse*pulse*pulse;
    let envelope=max(0.,sin(3.141593*u));
    let outer=mix(vec3f(0.006,0.084,1.4),vec3f(0.475,0.003,1.15),heat);
    var point=center;
    var tint=outer;
    var profile=vec2f(0.,beat);
    if(kind==1u){
        // White fuller, scarlet steel and white-hot bevels follow the actual mesh.
        tint=vec3f(1.,0.07,0.023)*(0.86+0.28*glow((u-fract(0.51*t)*1.5+0.25)*9.));
    }else if(kind==2u || kind==3u){
        let dir=side(axis,to_eye);
        // Keep the corona on the silhouette when the blade turns edge-on.
        let face=abs(dot(dir,m[0].xyz))/max(scale,0.0001);
        let projected=props.z*max(0.31,face);
        let fringe=select(0.066,0.106+0.021*beat,kind==3u);
        let width=projected+fringe*(0.63+0.37*envelope);
        point+=dir*(v*width*scale);
        profile=vec2f(projected,width);
        if(kind==3u){
            tint*=0.86+0.34*beat+0.55*glow((u-0.77)*9.);
        }
    }else if(kind==4u){
        // The entire path is in model space. Only the strip thickness faces the eye.
        let broad=frame.skills[2u+u32(props.w)];
        let turns=mix(8.15,13.85,broad);
        let phase=u*turns-3.4*t+0.115*sin(32.*u+4.4*t)+0.042*sin(63.*u-6.*t);
        let c=cos(phase);
        let s=sin(phase);
        let radius=props.z+(0.009+mix(0.019,0.066,broad)*envelope)*(0.94+0.09*sin(20.*u-3.2*t));
        let radial=m[0].xyz*c+m[1].xyz*s;
        let along=axis+(-m[0].xyz*s+m[1].xyz*c)*(radius*turns*(1.-0.81*broad));
        let path=center+radial*radius;
        let width=(0.022+0.029*envelope)*(1.+0.10*sin(23.*u-9.*t));
        point=path+side(along,eye-path)*width*scale*v;
        let facing=dot(radial,normalize(eye-path))/max(scale,0.0001);
        let light=(0.67+0.33*facing)*(0.84+0.30*beat);
        profile=vec2f(light,beat);
    }else{
        // Fine embers move along short spans, anchored to each curved blade.
        let id=props.z;
        let seed=fract(id*0.618+0.37);
        let k=fract(t*(0.53+0.52*seed)+id*0.443);
        let azimuth=id*2.4+0.75*t;
        let radial=m[0].xyz*cos(azimuth)+m[1].xyz*sin(azimuth);
        let distance=0.044+0.058*seed+k*(0.017+seed*0.041);
        let dir=axis+radial*(0.07+seed*0.17);
        point+=axis*(k*0.219)+radial*distance+dir*(u*(0.009+0.027*seed))
            +side(dir,to_eye)*scale*v*(0.0014+0.0019*seed);
        let spark=select(vec3f(1.7,0.052,0.016),outer+vec3f(0.32,0.88,1.17),frame.skills.y>0.5);
        tint=spark*(k*(1.-k)*4.7);
    }
    return Vertex(frame.vp*vec4f(point,1.),props.xy,tint,kind,profile);
}

fn shade(i:Vertex,front:bool)->vec4f {
    let q=i.uv.x;
    let v=i.uv.y;
    let edge=abs(v);
    let t=frame.eye_time.w;
    if(i.kind==1u){
        if(!front){discard;}
        let ridge=glow(v*6.8);
        let bevel=smoothstep(0.64,1.,edge);
        let glint=glow((edge-0.44)*24.);
        let metal=i.tint+vec3f(0.33,0.84,0.48)*ridge+vec3f(0.15,0.70,0.52)*bevel
            +vec3f(0.06,0.14,0.08)*glint;
        return vec4f(metal,0.93);
    }
    if(i.kind==0u || i.kind==5u){
        let spark=max(0.,1.-edge-abs(q));
        return vec4f(i.tint*(spark*2.7),spark*0.59);
    }
    let ends=smoothstep(0.,0.058,q)*(1.-smoothstep(0.949,1.,q));
    let trim=ends*(1.-smoothstep(0.72,1.,edge));
    if(i.kind==2u){
        let d=max(0.,edge*i.profile.y-i.profile.x);
        let red=glow(d*39.);
        let hot=glow(d*74.);
        return vec4f(vec3f(1.24*red,0.037*hot,0.015*hot)*trim,0.84*red*trim);
    }
    let heat=frame.skills.x;
    let inner=mix(vec3f(0.03,0.66,1.36),vec3f(1.,0.12,0.84),heat);
    let uv=vec2f(0.99*q-0.32*t,v*0.68+0.074*t-0.12*q);
    let n=textureSampleLevel(flow,linear_wrap,uv,0.).rg;
    let plasma=dot(n,vec2f(0.45,0.55));
    if(i.kind==4u){
        let r=v-(plasma-0.5)*0.47;
        let power=i.profile.x*(0.18+0.82*ends)*(1.-smoothstep(0.71,1.,edge));
        let fog=glow(r*2.05);
        let lobe=glow(r*4.32);
        let vein=glow((r+0.08*(n.y-0.5))*10.);
        let hair=glow((r-0.31-0.25*(n.x-0.5))*21.);
        let ribbon=i.tint*fog*0.79+inner*(0.42+1.4*plasma)*lobe
            +vec3f(0.86,1.,1.)*(vein*1.52+hair*0.78);
        return vec4f(ribbon*power,min(0.96,(fog*0.72+lobe*0.46)*power));
    }
    // A soft field, turbulent filaments and a pulse just below the point.
    let d=max(0.,edge*i.profile.y-i.profile.x);
    let gas=glow(d/(0.021+0.062*plasma));
    let shiver=glow((d-0.008-0.044*n.x-0.029*(n.y-0.5))*221.);
    let lace=smoothstep(0.23,0.77,n.y)*shiver;
    let peak=glow((q-0.77)*11.);
    let glint=glow((q-0.77)*128.)*glow(v*1.85);
    let wisp=glow((d-0.018-0.056*n.y)*133.)*smoothstep(0.42,0.8,n.x);
    let haze=gas*(0.10+0.74*plasma)+glow(edge*1.85)*0.18;
    let field=i.tint*haze+inner*(0.96*lace+0.78*wisp+0.26*glow(d*148.))
        +vec3f(0.56,0.81,1.)*(0.71*glint+0.21*peak*gas);
    return vec4f(field*trim,min(0.87,haze*0.94+lace*0.46)*trim);
}

@fragment
fn fs(i:Vertex,@builtin(front_facing) front:bool)->@location(0) vec4f {
    let c=shade(i,front);
    // The energy is drawn after the opaque image. Follow the same ink
    // boundary, including the sparks, without changing weapon activation.
    let t=frame.panel.z;
    if(t<=0. || t>=2.){return c;}
    let uv=i.clip.xy*frame.panel.xy;
    if(t>1.) {
        if(page_cut(uv,frame.panel.y/frame.panel.x,t-1.,frame.stroke)<0.){return c;}
    } else {
        let row=uv.y*97.;
        let grain=fract(floor(row)*0.618034+floor(row*0.25)*0.314159);
        let fibre=1.-abs(2.*fract(row)-1.);
        let x=uv.x+0.16*(uv.y-0.5)+0.22+0.19*(uv.y-0.46)*(uv.y-0.46);
        let tip=x-1.49*min(t,1.)-(0.008+0.064*grain*grain*grain)*fibre;
        if(tip>0.){return c;}
    }
    // The energy bundle uses premultiplied blending after the main draw.
    // Leave the page intact outside the silhouette and replace covered
    // pixels with opaque ink. A black keyline preserves the white blade.
    let ink=max(c.r,max(c.g,c.b));
    if(ink<0.128){discard;}
    let key=select(0.32,0.53,i.kind==0u || i.kind==5u);
    return vec4f(vec3f(step(key,ink)),1.);
}
