// Offline smoke texture and the animated cloud vaults.
import {PNG} from 'pngjs';
import {writeFileSync} from 'node:fs';

const tau=2*Math.PI,{sin,cos}=Math;
const clamp=t=>Math.max(0,Math.min(1,t));
const ease=t=>t*t*(3-2*t);
const mix=(a,b,t)=>a+(b-a)*t;
let seed=1171;
const noise=Float32Array.from({length:256*256},()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/2**32)-.5);
function field(x,y,n,m){
    x*=n;y*=m;
    const i=Math.floor(x),j=Math.floor(y),u=ease(x-i),v=ease(y-j);
    const a=((i%n)+n)%n,b=(a+1)%n,row=((j%m)+m)%m;
    const r=row*256,s=((row+1)%m)*256;
    return mix(mix(noise[r+a],noise[r+b],u),mix(noise[s+a],noise[s+b],u),v);
}
function turbulence(u,v){
    let n=0;
    for(let i=1;i<=32;i*=2)n+=field(u,v,8*i,4*i)/i**.81;
    return n;
}
function texture(name,width,height,sample){
    const pic=new PNG({width,height});
    for(let j=0;j<height;j++)for(let i=0;i<width;i++){
        const color=sample((i+.5)/width,(j+.5)/height);
        for(let k=0;k<4;k++)pic.data[4*(j*width+i)+k]=Math.round(255*clamp(color[k]));
    }
    writeFileSync(new URL(name+'.png',import.meta.url),PNG.sync.write(pic));
}
export function thermalTextures(){
    texture('smoke',768,384,(u,v)=>{
        // Accumulated billows with a warm underside. Lighting comes from
        // the slope of a density field, avoiding bright contour lines.
        const x=u+.135*field(u,v,5,4)+.036*field(u,v,13,9);
        const y=v+.19*field(u,v,6,3)+.043*field(x,v,16,6);
        const density=(x,y)=>.39+turbulence(x,y)+.4*field(x,y,4,2);
        const n=density(x,y);
        const slope=density(x-.003,y-.019)-n;
        const light=clamp(.12+.37*(1-n)+1.55*slope);
        const fire=light**3;
        return [.105+.86*light,.025+.31*fire,.052+.062*fire,
            ease(clamp((n-.035)*1.48))*.88];
    });
}

// Two separate vaults curve down towards the horizon. Each has a different
// drift speed and a fixed fade at the horizon, independent of head tracking.
export function vault(g,layer){
    g.blend=true;g.uv=[];
    const segments=48,rows=8;
    for(let j=0;j<=rows;j++){
        const v=j/rows;
        for(let i=0;i<=segments;i++){
            const t=i/segments,a=tau*t;
            const r=(layer?117:140)*cos(v*1.56);
            const y=15+(layer?94:126)*sin(v*1.56)+sin(5*a+v*3)*3*(1-v);
            g.positions.push(r*sin(a),y,-r*cos(a));
            g.normals.push(0,-1,0);
            // Project both sheets onto a disc so the cloud detail stays
            // isotropic near the crown. The texture is twice as wide as tall.
            const d=(1-v)*(layer?1.26:.96),angle=a+.72*v;
            g.uv.push(.55+d*sin(angle)+.28*layer,.47+2*d*cos(angle));
            const fade=ease(clamp(v*6));
            g.colors.push(1,1,1,fade*(layer?.27:.4));
            if(i<segments&&j<rows){
                const k=j*(segments+1)+i,l=k+segments+1;
                g.indices.push(k,l,k+1,k+1,l,l+1);
            }
        }
    }
    const pole=rows*(segments+1);
    for(let i=1;i<segments-1;i++)g.indices.push(pole,pole+i,pole+i+1);
}
export function stormAnimation(doc,accessor){
    const duration=360;
    const times=Array.from({length:17},(_,i)=>duration*i/16);
    const input=accessor(times,'SCALAR',1);
    doc.accessors[input].min=[0];doc.accessors[input].max=[duration];
    const clip={name:'Ashstorm',samplers:[],channels:[]};
    const primitives=doc.meshes[0].primitives;
    doc.meshes=primitives.map(p=>({primitives:[p]}));
    doc.nodes=primitives.map((_,node)=>{
        const turns=node?-2:1;
        const output=accessor(times.flatMap(t=>{
            const angle=turns*Math.PI*t/duration;
            return [0,sin(angle),0,cos(angle)];
        }),'VEC4',4);
        clip.samplers.push({input,output,interpolation:'LINEAR'});
        clip.channels.push({sampler:node,target:{node,path:'rotation'}});
        return {mesh:node,translation:[0,0,-8]};
    });
    doc.scenes[0].nodes=[0,1];
    doc.animations=[clip];
    doc.images=[{uri:'smoke.png'}];doc.textures=[{source:0}];
    doc.materials.push({doubleSided:true,alphaMode:'BLEND',pbrMetallicRoughness:{baseColorTexture:{index:0}},extensions:{KHR_materials_unlit:{}}});
}
