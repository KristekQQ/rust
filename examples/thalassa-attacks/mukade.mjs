// node examples/thalassa-attacks/mukade.mjs [directory of the three source sheets]
// The baked GLB embeds the atlas and can also be used for a source-free rebuild.
import {PNG} from 'pngjs';
import {join} from 'node:path';
import {buildBody} from './mukade-body.mjs';
import {readFileSync, writeFileSync} from 'node:fs';
const path=name=>new URL(name,import.meta.url);
function unpack(name){
    const b=readFileSync(path(name)), start=20+b.readUInt32LE(12);
    const j=JSON.parse(b.subarray(20,start).toString());
    const view=i=>{const a=j.bufferViews[i],p=start+8+(a.byteOffset||0);return b.subarray(p,p+a.byteLength);};
    return {j,view};
}
const {j:donor}=unpack('hunter-staff.glb');
const file='mukade.glb';
function emboss(directory){
    if (!directory) {
        const {j,view}=unpack(file);
        return view(j.images[0].bufferView);
    }
    const atlas=new PNG({width:1792,height:1408});
    const stamp=(name,x,y,w,h,u,v)=>{
        const source=PNG.sync.read(readFileSync(join(directory,name+'.png')));
        PNG.bitblt(source,atlas,x,y,w,h,u,v);
    };
    stamp('01-postava',0,0,1774,887,0,0);
    stamp('03-pohyb',0,512,512,512,0,896);
    stamp('02-stonozka',144,0,1050,200,544,896);
    return PNG.sync.write(atlas,{colorType:2});
}
const atlas=emboss(process.argv[2]);
const {PI,sin,cos,hypot,exp,abs,max,min}=Math;
const add=(a,b)=>a.map((v,k)=>v+b[k]),sub=(a,b)=>a.map((v,k)=>v-b[k]);
const mul=(a,t)=>a.map(v=>v*t),dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
const norm=a=>mul(a,1/(hypot(...a)||1)), mix=(a,b,t)=>add(a,mul(sub(b,a),t));
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const at=(p,...args)=>{for(let i=0;i<args.length;i+=2)p=add(p,mul(args[i],args[i+1]));return p};
const X=[1,0,0], Y=[0,1,0], Z=[0,0,1];
const bones=[[0,0,0]], nodes=structuredClone(donor.nodes);
nodes[0].name='Mukade';
for(const [i,n] of nodes.entries())for(const k of n.children||[])bones[k]=add(bones[i],nodes[k].translation);
function extra(kind,parent,position){
    const i=nodes.length;
    nodes.push({name:'Mukade.'+kind+i,translation:sub(position,bones[parent])});
    (nodes[parent].children??=[]).push(i);
    bones.push(position);
}
const head=bones[3],mm=(x,y,z)=>add(head,[x*.001,y*.001,z*.001]);
for(let i=0;i<8;i++)extra('Hem',1,[0,1.108,.008]);
for(const kind of ['Jaw','Lip','Lip'])extra(kind,3,head);
for(let i=0;i<24;i++)extra('Ring',3,head);
for(const s of [-1,1])extra('Pin',3,mm(s*140,70,95));
for(let i=0;i<24;i++)extra('Feet',27+i,head);

const batches=[0,1,2].map(()=>({p:[],n:[],uv:[],rgb:[],b:[],w:[],ix:[]}));
const brass=[.6,.295,.088], trim=[.94,.681,.335], iron=[.031,.014,.017], glaze=[1,1,1];
let joint=1,material=0;
function vertex(g,p,n,c,uv,skin=joint){
    const idx=g.p.length/3;g.p.push(...p);g.n.push(...n);g.rgb.push(...c);
    const [a,b,t]=typeof skin==='number'?[skin,1,0]:skin;
    if(!bones[a]||!bones[b]||!(t>=0&&t<=1))throw Error('Unknown weights '+[a,b,t]);
    const q=Math.round(t*255);
    g.b.push(a-1,q?b-1:0,0,0);g.w.push(255-q,q,0,0);
    if(uv)g.uv.push(uv[0]/1792,uv[1]/1408);
    return idx;
}
function loft(rows,segments,point,color=glaze,texture=null,breaks=[0,1],caps=true,skin=null){
    const g=batches[texture?material:1];
    const v=rows.map(row=>Array.from({length:segments},(_,i)=>point(row,(i/segments-.5)*2*PI)));
    const n=v.map((ring,j)=>ring.map((p,i)=>{
        const across=sub(ring[(i+1)%segments],ring[(i+segments-1)%segments]);
        const down=sub(v[min(j+1,v.length-1)][i],v[max(0,j-1)][i]);
        return norm(cross(down,across));
    }));
    for(let b=1;b<breaks.length;b++){
        const start=Math.round(segments*breaks[b-1]),end=Math.round(segments*breaks[b]);
        for(let j=0;j<rows.length;j++)for(let k=start;k<=end;k++){
            const i=k%segments,a=(k/segments-.5)*2*PI;
            const uv=texture?.(rows[j],a,b-1);
            const id=vertex(g,v[j][i],n[j][i],typeof color==='function'?color(rows[j],a):color,uv,skin?.(rows[j],a));
            if(j&&k>start){
                const s=end-start+1;
                g.ix.push(id-s-1,id-1,id-s,id-s,id-1,id);
            }
        }
    }
    if(!caps)return;
    for(const j of (caps==='end'?[v.length-1]:[0,v.length-1])){
        const ring=v[j],g=batches[1],idx=g.p.length/3;
        const axis=norm(cross(sub(ring[1],ring[0]),sub(ring[2],ring[1])));
        const c=texture?iron:typeof color==='function'?color(rows[j],0):color;
        // The finger caps have to follow the same joints as the last ring.
        for(const [i,p] of ring.entries())vertex(g,p,mul(axis,j?-1:1),c,
            null,skin?.(rows[j],(i/segments-.5)*2*PI));
        for(let k=1;k+1<segments;k++)g.ix.push(idx,idx+(j?k+1:k),idx+(j?k:k+1));
    }
}
function axes(down,front=Z){
    const r=norm(cross(abs(dot(down,front))>.995?Y:front,down));
    return [r,cross(down,r)];
}
function rod(a,b,r,e,c=brass,k=10,caps=true){
    const down=norm(sub(b,a)),[u,v]=axes(down);
    loft([[a,r],[b,e]],k,([p,w],t)=>at(p,u,w*sin(t),v,w*cos(t)),c,null,[0,1],caps);
}
function ball(p,s,c,seg=10,rings=6,basis=[X,Y,Z]){
    const [u,v,w]=basis;
    loft(Array.from({length:rings+1},(_,i)=>PI*(.005+.99*i/rings)),seg,
        (a,t)=>at(p,u,s[0]*sin(a)*sin(t),v,s[1]*cos(a),w,s[2]*sin(a)*cos(t)),c,null,[0,1],false);
}
buildBody({bones,extra,loft,rod,ball,axes,at,norm,add,mul,mix,sub,cross,dot,joint:i=>{joint=i}});
joint=3;
material=2;
// Frame 04 supplies the neutral skin. Each horizontal ring is sculpted in
// profile; the two lip boundaries are independent and enclose a recessed mouth.
const sq=x=>x*x,gauss=(x,w)=>exp(-sq(x/w));
const clamp=x=>max(0,min(1,x)),ease=x=>clamp(x)**2*(3-2*clamp(x));
const rows=[
 [35,18,26,-2],[50,66,79,-4],[74,87,102,-7],[91,95,108,-6],
 [114,99,110,-6],[132,102,112,-6],[145,104,111,-6],[156,106,108,-6],
 [166,106,106,-6],[174,106,104,-5],[181,107,104,-5],[189,107,105,-5],
 [198,106,106,-5],[210,105,106,-4],[220,103,105,-3],[226,101,103,-2],
 [232,100,102,-2],[237,99,101,-1],[243,98,100,-1],[251,95,99,-1],[259,93,97,0],
 [265,91,96,0],[270,90,95,0],[273,89,95,0],[276,88,95,0],[282,86,94,0],
 [287,83,92,0],[294,78,88,1],[303,71,81,6],[314,62,70,13],[323,48,57,20],
 [332,34,41,31],[337,22,25,42],[339,8,11,45]
];
function facePoint([v,w,d,o],t){
    if(v===273.35)v=273;
    const c=cos(t),x=sin(t)*w,dx=abs(x),f=ease(c*2);
    const socket=gauss(dx-50,26),nose=gauss(x,14),cheek=gauss(dx-56,32);
    let z=o+c*d;
    z+=f*(socket*(5*gauss(v-151,12)-6*gauss(v-179,13))+cheek*6*gauss(v-210,24)
        +nose*(14*gauss(v-197,40)+19*gauss(v-223,11))
        +11*gauss(dx-14,6)*gauss(v-229,7)-3*gauss(dx-9,3)*gauss(v-231,3)
        +4*gauss(x,34)*gauss(v-259,27)+(6*gauss(v-267,5)+7*gauss(v-280,5))*gauss(x,23)
        +6*gauss(x,34)*gauss(v-313,15));
    return mm(x*.915,(232-v)*.915,z);
}
function faceUV([v,w],t,side){
    return side===1?[266+sin(t)*w,896+v]:[222+sin(t)*28,896+40+21*cos(t)];
}
function skinLip([v,w],t){
    if(cos(t)<0||v<242)return 3;
    const dx=w*sin(t),x=abs(dx),corner=dx<0?25:26;
    const corners=gauss(x-26,15)*gauss(v-274,22);
    if(v<=273||v<287&&x>=30)return [3,corner,corners*ease((287-v)/10)];
    const mouth=ease((34-x)/15);
    const chin=ease((v-277)/42)*ease((cos(t)+.03)*2);
    if(x<33&&v<293)return [corner,24,max(chin,mouth)];
    return [3,24,max(chin,mouth)];
}
const seam=rows.findIndex(([v])=>v===273);
const upper=rows.slice(0,seam+1),lower=[[273.35,89,95,0],...rows.slice(seam+1)];
const skinTint=([v,w],t)=>{
    const x=abs(w*sin(t)),lip=gauss(x,30)*gauss(v-273,14);
    return [1,.99-.42*lip,.935-.37*lip];
};
for(const patch of [upper,lower])loft(patch,72,facePoint,skinTint,faceUV,[0,.25,.75,1],false,skinLip);
// The cheeks share a seam. Only the eight central intervals separate.
// A dark lining follows the lip borders, recessed toward the pharynx.
for(let k=-4;k<=4;k++){
    const t=k*PI/36,g=batches[1];
    for(let i=0;i<4;i++){
        const row=i<2?upper.at(-1):lower[0],p=facePoint(row,t);
        if(i===1||i===2)p[2]-=.008;
        const id=vertex(g,p,Z,[.012,.0009,.0013],null,skinLip(row,t));
        if(k> -4&&i)g.ix.push(id-5,id-4,id-1,id-1,id-4,id);
    }
}
// Curved, individually oriented locks. Atlas islands stay within the hair
// region, so there is no rectangular edge at the temples on a profile view.
function lock(p,s,turn=0,tilt=0,back=false){
    const x=[cos(turn),sin(turn),0],y=[-sin(turn)*cos(tilt),cos(turn)*cos(tilt),sin(tilt)];
    const z=cross(x,y);
    loft([.03,.31,.65,1.04,1.36,1.66,2.01,2.45,2.83,3.11],18,(a,t)=>
        at(p,x,s[0]*sin(a)*sin(t),y,s[1]*cos(a),z,s[2]*sin(a)*cos(t)),
        [1,1,1],(a,t)=>[back?1549+sin(t)*sin(a)*42:264+sin(t)*sin(a)*56,
            back?66-30*cos(a):896+47-28*cos(a)],[0,.25,.75,1],false);
}
function taper(points,color,k=6){
    loft(points,k,([p,w],t)=>{
        const i=points.findIndex(pair=>pair[0]===p);
        const dir=norm(sub(points[min(i+1,points.length-1)][0],points[max(0,i-1)][0]));
        const [u,v]=axes(dir);
        return at(p,u,w*sin(t),v,w*cos(t));
    },color,null,[0,1],false);
}
lock(mm(0,89,-76),[.151,.139,.109],0,-.2,true);
lock(mm(0,176,-89),[.103,.079,.102],0,-.2,true);
lock(mm(0,171,38),[.082,.054,.084],0,.42);
for(const s of [-1,1]){
    lock(mm(82*s,146,29),[.065,.104,.083],s*.81,.38);
    lock(mm(s*123,74,-17),[.063,.093,.10],s*.29,.16,true);
    lock(mm(s*104,24,-29),[.047,.063,.071],0,.28,true);
    lock(mm(s*81,137,-99),[.083,.095,.082],s*.41,-.49,true);
    ball(mm(s*98,-4,4),[.019,.038,.017],[.41,.233,.166]);
    for(let i=0;i<6;i++) {
        const d=i*2.15;
        taper([[mm(s*(26+d),156,109),.0014],[mm(s*(63+d),124,100-d),.0012],
            [mm(s*(89+d),67,82-d),.0010],[mm(s*(84+d),21,70-d),.00082],
            [mm(s*(79+d*1.6),-27-i*6,59-d),.00013]],i%2?[.026,.018,.02]:[.012,.011,.014],4);
    }
    const bar=x=>mm(s*(105+x),75-x*.405,109-x*.39);
    rod(bar(0),bar(62),.004,.0059,brass);
    rod(add(bar(0),[0,.0036,0]),add(bar(62),[0,.0036,0]),.0011,.0013,trim,6);
    ball(bar(62),[.006,.006,.006],trim);
    joint=s<0?51:52;
    for(let i=0;i<7;i++){
        const p=bar(9+i*7.7),d=i===6?.066:.044-i*.0019;
        const tip=add(p,[s*.0019,-d,.001]);
        rod(p,tip,.00098,.00081,trim,5,false);
        ball(add(p,[0,-.009,0]),[.002,.003,.002],brass,6,3);
        ball(tip,i===6?[.006,.007,.006]:[.00185,.0028,.0018],i===6?[.92,.75,.49]:trim,8,4);
    }
    joint=3;
}
// Layered waves wrap the hairline, and a second colony is woven around
// the upper bun. Keep the ear pendants in front of the side locks.
for(const s of [-1,1]){
    for(let j=0;j<7;j++){
        const r=j/6;
        const pts=[
            [mm(s*(3+18*r),139+r*31,108-r*11),.0025],
            [mm(s*(26+20*r),143+r*41,117-r*8),.0025],
            [mm(s*(54+23*r),131+r*56,110-r*4),.0024],
            [mm(s*(81+17*r),109+r*56,95-r*4),.0023],
            [mm(s*(112+14*r),97+r*42,87-r*9),.0024],
            [mm(s*(141+12*r),81+r*40,65-r*16),.002],
            [mm(s*(154+19*r),50+r*37,47-r*12),.0008],
        ];
        taper(pts,j%3===0?[.017,.015,.021]:[.009,.008,.013],5);
        // Stray wisps beyond the outline.
        const x=s*(155+r*12);
        taper([[mm(x*.82,91+26*r,25),.0014],[mm(x,82+24*r,43),.0012],
            [mm(x*1.09,33+30*r,46),.001],[mm(x*1.05,-6+28*r,28),.0007],
            [mm(x*.93,-42+23*r,17),.00035]],iron,4);
    }
    const route=t=>mm(s*(7+163*t),222-119*t*t+10*sin(t*8+s),39+54*sin(t*PI));
    for(let i=0;i<15;i++){
        const t=i/14,p=route(t);
        const axis=norm(sub(route(t+.015),route(t-.015)));
        const across=norm(cross(axis,Z)),up=cross(across,axis);
        ball(p,[.011,.010,.008],i===14?[.24,.034,.01]:[.043,.031,.033],8,4,[across,axis,up]);
        for(const sign of [-1,1]){
            taper([[at(p,across,sign*.007),.0021],[at(p,across,sign*.016,up,.003),.0017],
                [at(p,across,sign*.021,up,-.005,axis,-.007),.00027]],[.78,.174,.017],4);
        }
    }
}
// Mobile creature. +Y follows the curved guide, +Z is the dorsal surface.
// Each leg pair sweeps with its own travelling phase, independent of the plate.
const ember=[.95,.216,.019],blood=[.45,.019,.008];
for(let i=0;i<24;i++){
    joint=27+i;
    const h=i===0,w=h?.016:.014,d=h?.012:.0085,l=h?.011:.0087;
    const rings=[.045,.50,.92,1.27,1.72,2.15,2.63,3.095];
    const cx=h?279:350+49*(i%9);
    loft(rings,h?16:10,(a,t)=>{
        const r=sin(a)**.75;
        return at(head,X,w*r*sin(t),Y,l*cos(a),Z,d*r*cos(t));
    },glaze,(a,t)=>[400+cx-cos(a)*(h?36:20),896+102+sin(a)*sin(t)*(h?29:24)],[0,.5,1],false);
    for(const s of [-1,1]){
        if(h){
            ball(mm(s*9,4,9),[.0034,.0033,.0036],[.012,.005,.006],8,5);
            ball(mm(s*8,5,12),[.0009,.0009,.0008],glaze,6,3);
            taper([[mm(s*5,7,3),.0023],[mm(s*6,14,4),.0017],[mm(s*2,19,3),.00024]],blood);
            taper([[mm(s*9,5,1),.0020],[mm(s*16,12,4),.0014],[mm(s*26,24,7),.0011],
                [mm(s*38,36,3),.00078],[mm(s*47,43,-5),.00023]],blood);
        }else if(i===23){
            taper([[mm(s*7,-4,0),.0027],[mm(s*13,-20,1),.0018],[mm(s*15,-38,3),.0003]],ember);
        }
        joint=53+i;
        taper([[mm(s*9,2,-1),.0027],[mm(s*16,0,1),.0026],[mm(s*21,-4,0),.0018],
            [mm(s*24,-9,-5),.00039]],ember,5);
        joint=27+i;
    }
}
const parts=[],bufferViews=[],accessors=[];
let size=0;
function pack(array){
    const data=Buffer.from(array.buffer,array.byteOffset,array.byteLength);
    const id=bufferViews.push({buffer:0,byteOffset:size,byteLength:data.length})-1;
    const padded=Buffer.alloc((data.length+3)&~3);data.copy(padded);
    parts.push(padded);size+=padded.length;
    return id;
}
function acc(array,type,componentType,count,extra={}){
    return accessors.push({bufferView:pack(array),componentType,type,count,...extra})-1;
}
const skin=structuredClone(donor.skins[0]);
skin.joints=bones.slice(1).map((_,i)=>i+1);
const inverse=bones.slice(1).flatMap(([x,y,z])=>[1,0,0,0,0,1,0,0,0,0,1,0,-x,-y,-z,1]);
skin.inverseBindMatrices=acc(new Float32Array(inverse),'MAT4',5126,skin.joints.length);
const primitives=batches.map(({p,n,uv,rgb,b,w,ix},material)=>{
    const count=p.length/3,low=[Infinity,Infinity,Infinity],high=low.map(v=>-v);
    if(count>65535||n.length!==p.length||!p.every(Number.isFinite)||!n.every(Number.isFinite)
        ||!uv.every(x=>x>=0&&x<=1)||ix.some(i=>i<0||i>=count))throw Error('Invalid primitive');
    p.forEach((v,i)=>{low[i%3]=min(low[i%3],v);high[i%3]=max(high[i%3],v);});
    const attributes={
        POSITION:acc(new Float32Array(p),'VEC3',5126,count,{min:low,max:high}),
        NORMAL:acc(new Float32Array(n),'VEC3',5126,count),
        JOINTS_0:acc(new Uint8Array(b),'VEC4',5121,count),
        WEIGHTS_0:acc(new Uint8Array(w),'VEC4',5121,count,{normalized:true}),
    };
    if(uv.length)attributes.TEXCOORD_0=acc(new Float32Array(uv),'VEC2',5126,count);
    attributes.COLOR_0=acc(Uint8Array.from({length:count*4},(_,i)=>i%4===3?255:Math.round(rgb[Math.floor(i/4)*3+i%4]*255)),'VEC4',5121,count,{normalized:true});
    console.log(material,ix.length/3,'triangles',count,'vertices, bounds',low,high);
    return {attributes,indices:acc(new Uint16Array(ix),'SCALAR',5123,ix.length),material};
});
const image=pack(atlas);
const doc={asset:{version:'2.0',generator:'Thalassa · Mukade'},scene:0,scenes:[{nodes:[0]}],nodes,skins:[skin],
    meshes:[{name:'Lady Mukade',primitives}],accessors,bufferViews,buffers:[{byteLength:size}],
    images:[{bufferView:image,mimeType:'image/png'}],samplers:[{wrapS:33071,wrapT:33071,minFilter:9987,magFilter:9729}],
    textures:[{sampler:0,source:0}],materials:[
        {name:'Weathered silk · seal script',doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index:0},metallicFactor:0,roughnessFactor:.83}},
        {name:'Gilt bronze · lacquer',pbrMetallicRoughness:{metallicFactor:.35,roughnessFactor:.36}},
        {name:'Pearl · carapace',pbrMetallicRoughness:{baseColorTexture:{index:0},metallicFactor:0,roughnessFactor:.79}}
    ]};
const bytes=Buffer.from(JSON.stringify(doc)),json=Buffer.alloc((bytes.length+3)&~3,32);bytes.copy(json);
const u32=(...v)=>Buffer.from(new Uint32Array(v).buffer);
const glb=Buffer.concat([u32(0x46546c67,2,28+json.length+size,json.length,0x4e4f534a),json,u32(size,0x004e4942),...parts]);
writeFileSync(path(file),glb);
console.log(file,glb.length,'bytes');
