// Offline authoring only. Run "node examples/thalassa/bake.mjs" to rebuild both
// the indexed, spatially grouped GLB and the matching convex collision world.
import {writeFileSync} from 'node:fs';
import {Buffer} from 'node:buffer';
import {PNG} from 'pngjs';
import {prisoner,animatePrisoner} from './skyhand.mjs';
import {jigoku} from './jigoku.mjs';
import {masonry} from './masonry.mjs';
import {bakePaving,paving,inlays,windfall} from './paving.mjs';
import {seal} from './seal.mjs';
import {thermalTextures,vault,stormAnimation} from './weather.mjs';
import {fireMesh,fireAnimation} from './fire.mjs';
import {bakeMagma,bakeCharcoal} from './hell.mjs';

const tau=2*Math.PI, {sin,cos}=Math;
let seed=731;
function rand(){seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/2**32;}
const sand='54434a', white='976654', shade='352937', gold='e29b41', brass='955828',
    navy='191424', teal='41242a', dark='171421';
const groups=[], shapes=[];
const landing=[0,0,-5];
// Collect bright details for a single unlit pass with the lanterns.
const coals=[],bowls=[],floors=[],walls=[];
let fireTracks,handRig;
const glow=(...polygon)=>coals.push(polygon);
const {torii,pagoda,cauldron}=jigoku({box,ring,beam,face,glow});
let batch;
function group(name,unlit=false){
    batch={name,unlit,positions:[],colors:[],normals:[],indices:[]};
    groups.push(batch);
}
function face(c,...vertices){
    const [a,b,d]=vertices, u=b.map((v,i)=>v-a[i]), v=d.map((x,i)=>x-a[i]);
    const n=[u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
    const length=Math.hypot(...n), normal=n.map(x=>x/length);
    if(!(length>1e-8))throw Error('Degenerate face in '+batch.name);
    const start=batch.positions.length/3;
    for(const [i,p] of vertices.entries()){
        batch.positions.push(...p);
        if(!batch.unlit){
            const [x,y,z]=p;
            const [nx,ny,nz]=normal.map(Math.abs);
            const [a,b]=ny>nx&&ny>nz?[x,z]:nx>nz?[z,y]:[x,y];
            (batch.uv??=[]).push(a/3.2,b/3.2);
        }
        batch.normals.push(...normal);
        const color=Array.isArray(c)?c[i]:c;
        for(const x of color.match(/../g))batch.colors.push((parseInt(x,16)/255)**2.2);
        if(i>=2)batch.indices.push(start,start+i-1,start+i);
    }
}
function solid(x,y,z,w,h,d){
    const minX=x-w/2,maxX=x+w/2,minY=y,maxY=y+h,minZ=z-d/2,maxZ=z+d/2;
    shapes.push({bounds:{minX,maxX,minY,maxY,minZ,maxZ},planes:[
        {x:1,y:0,z:0,d:maxX},{x:-1,y:0,z:0,d:-minX},{x:0,y:1,z:0,d:maxY},
        {x:0,y:-1,z:0,d:-minY},{x:0,y:0,z:1,d:maxZ},{x:0,y:0,z:-1,d:-minZ}]});
}
function box(x,y,z,w,h,d,c,collide=false){
    if(collide)solid(x,y,z,w,h,d);
    const p=[[-1,1],[1,1],[1,-1],[-1,-1]].map(([i,j])=>[x+i*w/2,y,z+j*d/2]);
    const q=p.map(([a,b,c])=>[a,b+h,c]);
    face(c,...q);face(c,...p.toReversed());
    for(let i=0;i<4;i++){const j=(i+1)%4;face(c,p[i],p[j],q[j],q[i]);}
}
function ring(x,y,z,r,s,h,c,n=12,cap=true){
    const at=(i,r,h)=>[x+r*sin(tau*i/n),y+h,z+r*cos(tau*i/n)];
    for(let i=0;i<n;i++){
        const a=at(i,r,0),b=at(i+1,r,0),p=at(i,s,h),q=at(i+1,s,h);
        if(s===0)face(c,a,b,p);
        else {face(c,a,b,q,p);if(cap)face(c,[x,y+h,z],p,q);}
    }
}
function disc(x,y,z,r,c,n=24){
    for(let i=0;i<n;i++)face(c,[x,y,z],[x+r*sin(i*tau/n),y,z+r*cos(i*tau/n)],[x+r*sin((i+1)*tau/n),y,z+r*cos((i+1)*tau/n)]);
}
function banner(x,y,z,w,h){
    // Torn shrouds hanging from the bronze reliquaries.
    const p=(u,v)=>[x+w*(u-.5),y-h*v,z+.17*w*sin(8*u+2*v)];
    for(let i=0;i<9;i++){
        const a=i/9,b=(i+1)/9;
        face(['4b1018','6b1019','1e101a','2c0f13'],p(a,0),p(b,0),p(b,.63+.35*cos(i*4)**2),p(a,.84+.15*sin(i*7)));
    }
    box(x,y,z,1.25*w,.07,.07,brass);
}
function beam(a,b,r,c,n=6){
    const sub=(p,q)=>p.map((v,i)=>v-q[i]);
    const unit=p=>p.map(v=>v/Math.hypot(...p));
    const cross=([x,y,z],[u,v,w])=>[y*w-z*v,z*u-x*w,x*v-y*u];
    const axis=unit(sub(b,a)),u=unit(cross(axis,Math.abs(axis[1])<.94?[0,1,0]:[1,0,0])),v=cross(axis,u);
    const p=(a,i)=>a.map((x,j)=>x+r*(u[j]*cos(i*tau/n)+v[j]*sin(i*tau/n)));
    for(let i=0;i<n;i++)face(c,p(a,i),p(a,i+1),p(b,i+1),p(b,i));
}
function cliff(x,y,z,r,h,c){
    const n=8,points=Array.from({length:n},(_,i)=>{
        const w=r*(.75+rand()*.45);
        return [x+w*cos(i*tau/n),y-rand()*h*.12,z+w*sin(i*tau/n)];
    });
    const apex=[x+r*.2,y+Math.min(.83,r*.25),z];
    for(let i=0;i<n;i++){
        const a=points[i],b=points[(i+1)%n];
        face(c,b,a,apex);
        face([c,c,'7a2421','7a2421'],a,b,[b[0]+r*.25,y-h,b[2]],[a[0]+r*.25,y-h,a[2]]);
    }
}
// Carbonised, forked trunks. Keep the original grapple hulls.
function snag(x,y,z,h){
    const base=[x,y,z],top=[x-.045*h,y+.52*h,z];
    beam(base,top,.061*h,'291522',7);
    solid(x,y,z,h*.116,h*.74,h*.116);
    for(let i=0;i<7;i++){
        const a=i*2.39,dx=cos(a),dz=sin(a);
        const at=(r,t,w=0)=>[top[0]+h*(dx*r-dz*w),y+t*h,z+h*(dz*r+dx*w)];
        const elbow=at(.12,.55+rand()*.21);
        const claw=at(.28,.65+rand()*.24,.046);
        const tip=at(.24+rand()*.125,.91+rand()*.27,-.054);
        beam(top,elbow,h*.031,'281323',5);
        beam(elbow,claw,h*.018,'371723',4);
        for(const [p,end,r] of [[claw,tip,.021],[elbow,at(.15,.83+rand()*.17,.08),.016]]){
            const q=k=>[p[0]+r*h*cos(k*tau/5),p[1],p[2]+r*h*sin(k*tau/5)];
            for(let j=0;j<5;j++)face(['2d1320','260e19','a43716'],q(j),q(j+1),end);
        }
        glow(['ff3105','ff9b0a','ac0d04'],at(.126,.56),at(.126,.60),claw);
    }
}
function brazier(x,y,z){
    box(x,y,z,.75,.19,.75,shade);
    box(x,y+.19,z,.51,.73,.51,sand);
    box(x,y+.92,z,.71,.12,.71,white);
    solid(x,y,z,.74,1.3,.74);
    ring(x,y+1.04,z,.23,.57,.3,'443033',12,false);
    ring(x,y+1.34,z,.57,.57,.115,'211823',12,false);
    // The dull outer lip reflects a thin line of fire on its inner bevel.
    // The bed is visible between the charred pieces, not above their tops.
    const rim=(i,r,h)=>[x+r*sin(tau*i/12),y+h,z+r*cos(tau*i/12)];
    for(let i=0;i<12;i++){
        const c=i%4===0?'fbaa45':'cf6320';
        glow(['402725','402725',c,c],rim(i,.57,1.455),rim(i+1,.57,1.455),
            rim(i+1,.538,1.46),rim(i,.538,1.46));
        glow([c,c,'5a190f','5a190f'],rim(i,.538,1.46),rim(i+1,.538,1.46),
            rim(i+1,.51,1.39),rim(i,.51,1.39));
    }
    // Low iron teeth stay outside the hot centre.
    for(let k=0;k<6;k++){
        const a=k*tau/6,X=x+.528*sin(a),Z=z+.528*cos(a);
        ring(X,y+1.39,Z,.047,0,.24+.074*cos(2*a),'261920',4);
    }
    bowls.push({x,y:y+1.405,z,heights:Array.from({length:9},rand)});
}
// Short embers at damaged edges only. Continue the old fracture walk
// even on intact slabs so scenery and spawn variation keep the same seed.
function fracture(x,y,z,dx,dz,width,n,emit){
    let a=[x,y+.012,z],w=width;
    for(let j=0;j<n;j++){
        const b=[a[0]+dx+(rand()-.5)*.49,a[1],a[2]+dz+(rand()-.5)*.55];
        const t=width*(1-(j+1)/n)*(.6+rand()*.9);
        const edge=(p,r)=>[p[0]-dz*r,p[1],p[2]+dx*r];
        if(emit)for(const side of [-1,1]){
            const c=j%3?'b6320c':'ed721a';
            if(t)emit([c,c,'4d1f18','4d1f18'],a,b,edge(b,side*t),edge(a,side*w));
            else emit([c,c,'4d1f18'],a,b,edge(a,side*w));
        }
        if(j===2&&n>5)fracture(b[0],y,b[2],dx*.45,-dz*.77,width*.51,4,emit);
        a=b;w=t;
    }
}
function bridge(x,y,z,w,d,visibleWidth=w){
    // Crossing decks share their collision union. Only one supplies the
    // visible top and edge stones in the intersection.
    solid(x,y-1.11,z,w,1.11,d);
    x-=Math.sign(x)*(w-visibleWidth)/2;
    w=visibleWidth;
    box(x,y-1.11,z,w,1.092,d,'39323a');
    floors.push([x,y,z,w,d]);
    const cols=Math.round(w/1.26),rows=Math.round(d/1.12);
    // Keep the landscape seed independent of the replacement paving.
    for(let i=0;i<cols*rows;i++)rand();
    for(const s of [-1,1]){
        for(let i=0;i<rows;i++){
            const Z=z-d/2+d*(i+.5)/rows;
            const r=.18+.085*sin(i*5+x+s);
            box(x+s*(w/2-r),y-.43,Z,r*2,.48+.045*cos(i*23),d/rows-.03,i%3?'2d2026':'482932');
        }
        const X=x+s*(w/2-.15);
        if(d>6)for(let i=0;i<Math.floor(d/5);i++){
            const Z=z-d/2+1.2+i*5;
            const chipped=(i+Math.round(z)+s)%3===0 && (x!==0||z===35||z===-6);
            const ember=(color,...points)=>glow(color,...points.map(([a,b,c])=>[X+.25*(a-X),b,Z+.39*(c-Z)]));
            fracture(X,y,Z,-s*.39,.27,.15,Math.min(9,Math.floor(w*.88)),chipped?ember:null);
        }
    }
}
function spire(x,y,z,h,w){
    // Keep the basalt exposed between the corner ribs. Reserve the hot
    // carved panels for the throne and its stairs.
    box(x,y,z,w,h,w,shade,true);
    for(let i=0;i<4;i++){
        const a=i%2?1:-1,b=i<2?1:-1;
        box(x+a*w*.43,y,z+b*w*.43,w*.19,h,w*.19,sand);
    }
    for(let i=1;i<h-.93;i+=2){
        box(x,y+i,z,w*1.013,.051,w*1.013,dark);
        for(const s of [-1,1])box(x+s*w*.43,y+i,z+s*w*.43,w*.2,.04,w*.2,brass);
    }
    for(const h1 of [0,h*.23,h-.91,h-.34])box(x,y+h1,z,w*1.13,.3,w*1.13,white);
    box(x,y+h-.61,z,w*1.07,.23,w*1.07,brass);
    box(x,y+h,z,w*.69,.51,w*.69,sand,true);
    ring(x,y+h+.51,z,w*.38,0,w*1.43,navy,6);
    ring(x,y+h+.51+w*1.43,z,.155,0,.93,gold,6);
    solid(x,y+h+.51,z,w*.42,w*1.43,w*.42);
    if(z===33){
        // Scorch the lower lacquer behind the entrance fires. Keep the
        // pole taper continuous and recover the vermilion above the smoke.
        const post=(i,h)=>{
            const r=w*(.76-.08*(h+4.99)/15.14);
            return [x+r*sin(tau*i/16),h,z+r*cos(tau*i/16)];
        };
        for(const [lo,hi,base,top] of [[-4.99,1.9,'61171a','41131b'],[1.9,3.8,'41131b','59131a'],
            [3.8,5.3,'59131a','a82014'],[5.3,10.15,'a82014','a82014']]){
            for(let i=0;i<16;i++)face([base,base,top,top],post(i,lo),post(i+1,lo),post(i+1,hi),post(i,hi));
        }
        disc(x,10.15,z,w*.68,'a82014',16);
        for(const t of [0,1.9,5.3,8.47])ring(x,t,z,w*.765,w*.765,.19,dark,16);
        for(const t of [.2,2.1,5.23])ring(x,t,z,w*.76,w*.76,.062,t===2.1?'854424':gold,16);
    }
}
function arch(x,y,z,r){
    for(let i=0;i<14;i++){
        const p=(k,d,f)=>[x+(r+d)*cos(k*Math.PI/14),y+(r+d)*sin(k*Math.PI/14),z+f];
        for(const f of [-.67,.67])face(i%2?sand:shade,p(i,0,f),p(i,.8,f),p(i+1,.8,f),p(i+1,0,f));
        face(shade,p(i,0,-.67),p(i,0,.67),p(i+1,0,.67),p(i+1,0,-.67));
    }
}
// A separate authoring target shares the geometry helpers, but never
// regenerates the normal game's models, textures or collision map.
if(process.argv.includes('--highlands')){
    const {highlands}=await import('./highlands.mjs');
    highlands({group:(...args)=>{group(...args);return batch;},face,box,ring});
    store('highlands');
    process.exit(0);
}
if(process.argv.includes('--belfry')){
    const {belfry,belfryArcade}=await import('./belfry.mjs');
    const geometry={group:(...args)=>{group(...args);return batch;},box,solid,shapes,face,beam,ring,rand};
    const classic=process.argv.includes('--classic');
    let level;
    if(classic){
        belfryArcade(geometry);
        store('arcade');
        level=belfry(geometry,shapes.splice(0));
    }else{
        const {cityBlocks,city}=await import('./city.mjs');
        const blocks=cityBlocks(geometry,store);
        level=belfry(geometry,[],tools=>city(geometry,blocks,tools));
    }
    store('belfry',{trainingSpawn:[0,5,28],approachSpawn:[0,9,88],...level});
    process.exit(0);
}
// Far panorama is separate and never enters a shadow pass or the collision tree.
group('Inferno',true);
batch.uv=[];
for(let i=0;i<96;i++){
    const a=k=>-Math.PI/2+k*tau/96;
    const p=(k,h)=>[150*sin(a(k)),h,-8-150*cos(a(k))];
    // Frame a single eclipse above the throne. At the back of the court,
    // fade into the lower cloud bank before the panorama folds back.
    const u=k=>1-Math.abs(1-k/48)+.019*sin(2*a(k));
    const v=(k,t)=>t+.37*Math.max(0,-cos(a(k)))**4*(1-t);
    for(const [lo,hi,t,b] of [[-176,0,1,.69],[0,48,.69,.44],[48,136,.44,.073],[136,162,.073,.052],[162,185,.052,.13]]){
        const tint=h=>h>=162?'000000':h>=136?'e2d4d7':h>=48?'fffefa':'ffd3b4';
        face([tint(lo),tint(lo),tint(hi),tint(hi)],p(i,lo),p(i+1,lo),p(i+1,hi),p(i,hi));
        batch.uv.push(u(i),v(i,t),u(i+1),v(i+1,t),u(i+1),v(i+1,b),u(i),v(i,b));
    }
    // A dark apex closes the panorama above the player's head.
    face('000000',p(i,185),p(i+1,185),[0,205,-8]);
    batch.uv.push(u(i),.11,u(i+1),.11,.5,0);
    face('ffffff',p(i,-176),p(i+1,-176),[0,-176,-8]);
    batch.uv.push(u(i),1,u(i+1),1,.5,1);
}
// Only the lake below the walkways uses the lava texture.
bakeMagma();
group('River of the damned',true);
batch.uv=[];
face('ffffff',[-125,-6.8,117],[125,-6.8,117],[125,-6.8,-133],[-125,-6.8,-133]);
batch.uv.push(0,0,23,0,23,23,0,23);
store('sky');
thermalTextures();
for(let i=0;i<2;i++){
    group(i?'Drifting cinders':'Ash vault',true);
    vault(batch,i);
}
store('storm');
group('The prisoner',true);
handRig=prisoner(batch);
store('skyhand');
const ribTips=[];
group('Ravine');
for(let i=0;i<82;i++){
    const a=i*tau/82,r=84+rand()*19;
    cliff(sin(a)*r,-13+rand()*32,-8+cos(a)*r,5+rand()*9,71,['301826','411e2c','441a21'][i%3]);
}
// Tapered ivory spines, swept along a path with a stable XY cross section.
function tooth(path,stain='62182b'){
    const n=8;
    const point=(i,j)=>{
        const [x,y,z,r]=path[i],a=path[Math.max(0,i-1)],b=path[Math.min(i+1,path.length-1)];
        const t=Math.atan2(b[1]-a[1],b[0]-a[0]);
        return [x-r*sin(t)*cos(j*tau/n),y+r*cos(t)*cos(j*tau/n),z+r*.74*sin(j*tau/n)];
    };
    for(let i=1;i<path.length;i++)for(let j=0;j<n;j++){
        const bone=['c0825b','8e423a','712a2a','99523a'][j%4];
        const shade=k=>k===0?stain:k===1?'562839':k===path.length-1?'fff1ce':bone;
        face([shade(i-1),shade(i-1),shade(i),shade(i)],point(i-1,j),point(i-1,j+1),point(i,j+1),point(i,j));
    }
}
for(const s of [-1,1]){
    for(let i=0;i<10;i++){
        const z=42-i*10,h=12+rand()*18,w=16+rand()*5;
        if([1,2,4,6].includes(i))ribTips.push([s*(w-5),h*.84,z-3,Math.max(1.7,h*.84-(i===1?6:9)),s]);
        tooth([[s*(w+6),-34,z,5],[s*(w+8),-5,z,3.8],[s*w,h*.5,z-2,2.4],[s*(w-5),h*.84,z-3,1.31],[s*(w-8.8),h,z-5,.04]]);
    }
    for(let i=0;i<9;i++){
        const x=s*(i*8+4);
        box(x,-42,-73,1.6,58,2,shade);arch(x+4,16,-73,3.2);
        box(x+4,19,-73,8,1.22,2.1,sand);
    }
}
// Paired iron chains anchored between the gate and the throne spires.
// Broad links alternate with edge-on links; all belong to one static region.
function chain(side){
    const path=t=>[side*(6.4+9.6*t),6.6+24.4*t-23*t*(1-t),33-92*t];
    const count=64;
    for(let i=0;i<count;i++){
        const point=(j,r,offset=0)=>{
            const a=j*tau/10,twist=i%2?.13:1.45;
            const [x,y,z]=path((i+.5+(.47+.25*r)*cos(a))/count);
            return [x+cos(twist)*sin(a)*r-sin(twist)*offset,y+sin(twist)*sin(a)*r+cos(twist)*offset,z];
        };
        for(let j=0;j<10;j++){
            const light=j>4?'492329':'170f19';
            face([light,light,'130e1a','130e1a'],point(j,.48),point(j+1,.48),point(j+1,.26),point(j,.26));
            face(light,point(j,.38,-.095),point(j+1,.38,-.095),point(j+1,.38,.095),point(j,.38,.095));
        }
    }
}
group('Reliquaries');
for(const s of [-1,1])chain(s);
    for(const [x,y,z,h,s] of ribTips){
        const p=[x,y,z],q=[x-3.2*s,y-1.6,z-1.3];
        beam(p,q,.07,brass);
        beam(q,[q[0],q[1]-h,q[2]],.036,dark);
        for(let i=0;i<h;i+=.77)ring(q[0],q[1]-i,q[2],.067,.085,.089,gold,5);
        const [a,b,c]=q;
        ring(a,b-h-.59,c,.43,.21,.56,teal);
        ring(a,b-h-.61,c,.46,.44,.07,gold);
        ring(a,b-h-.75,c,.093,.092,.17,brass);
        banner(a,b-h-.74,c,.39,Math.min(3,h*.55));
    }
group('Path');
torii(33,6.4,9.98,1);
bridge(0,0,35,8,22);
bridge(0,0,17,20,14);
for(const s of [-1,1]){
    for(const z of [38.5,44.5,26.5])brazier(s*3.47,0,z);
    for(const z of [22,12])brazier(s*9,0,z);
    spire(s*6.4,-5,33,s<0?12:14,1.86);
    cliff(s*6.4,-3,33,3,44,shade);
    cliff(s*1.6,-1,44,3.7,45,'4f4751');
    for(let i=0;i<7;i++){
        const z=35.1+1.5*i;
        if(i===2||i===6)continue;
        box(s*3.76,0,z,.42,.42,1.45,shade,true);
        box(s*3.76,.42,z,.54,.12,1.49,sand);
    }
}
group('Ossuary');
const cauldrons=[-1,1].flatMap(side=>[[side*7.32,27.7,2.02],[side*21.05,-1,2.35]]);
for(const [x,z,r] of cauldrons)cauldron(x,z,r);
bridge(0,0,-6,36,32);

for(const s of [-1,1]){
    cliff(s*7,-1,-5,12,52,shade);
    bridge(s*19,0,16,18,8);
    bridge(s*29,0,-1,10,26);
    bridge(s*21,0,-8,6,8);
    bridge(s*31,0,16,6,8);
    spire(s*14,0,-16,21,3.6);
    spire(s*14,0,5,11,3.4);
    snag(s*8,0,20,7);
    snag(s*15,0,-1,6);
    for(const z of [-19,8])brazier(s*10,0,z);
}
for(const s of [-1,1]){
    group(s===1?'House of the bell':'Hanging gardens');
    pagoda(s*59,-9,-41,12,5);
    pagoda(s*69,-11,32,8,4);
    pagoda(s*37,-7,-75,8,5);
    bridge(s*29,0,26,10,12);
    bridge(s*29,0,-23,10,18);
    bridge(s*24,0,-27,14,9,7);
    bridge(s*46,6,-6,8,56);
    for(const [x,z,y,w] of [[15,29,2.5,9],[18,39,5,9],[38,27,3,11],[53,15,7,10],[55,-4,11,13],[37,-17,3,10],[33,-40,4,14],[26,-51,7,9]]){
        cliff(s*x,y-1,z,w*.63,53,shade);
        bridge(x*s,y,z,w,w);
        if(z===29||z===27||z===-40||z===-4)snag((x+1)*s,y,z,8);
        else spire((x+1.4)*s,y,z,z===39?10:15,2.7);
        brazier((x-w/2+.64)*s,y,z+w/2-.74);
    }
    for(const z of [-26,-7,14,28]){
        cliff(s*30,-1,z,7,49,shade);
        if(z===14||z===-7)snag(s*32,0,z,7);
        else spire(s*31,0,z,13,2.3);
    }
    for(const x of [25,35])spire(s*x,0,3,18,2.6);
    arch(s*30,15,3,4);
    solid(s*30,17,3,9,2,1.38);
    beam([s*25,17,3],[s*35,17,3],.21,brass);
    for(const [y,r,t,h,c] of [[10,2.74,2.7,.28,brass],[10.28,2.7,2.18,.52,gold],[10.8,2.18,1.64,4,teal],[11,2.19,2.13,.18,brass],[14.8,1.77,1.72,.23,gold],[15,1.64,.42,1,brass],[16,.46,.3,1,gold],[9,.38,.38,1,brass]])ring(s*30,y,3,r,t,h,c,24);
    solid(s*30,10,3,4.5,7,4.5);
}
group('Court of judgement');
torii(-59,16,32,2.48);
bridge(0,0,-27,34,10);
bridge(0,0,-36,10,8);
for(let i=0;i<4;i++)bridge(0,(i+1)*2,-41.5-i*3,14+i*2,3);
bridge(0,8,-59,36,14);
// Rock buttress under the throne.
cliff(0,6,-55,11,69,shade);
box(0,8,-54,14,6.6,8,navy,true);
box(0,14,-54,14.4,.51,8.4,brass);
box(0,14.5,-58.5,14,11,2,navy,true);
for(const s of [-1,1]){
    box(s*6.5,14.6,-54,1.7,3.3,9,shade,true);
    box(s*6.5,17.9,-54,2,.56,9.5,gold);
    spire(s*16,8,-59,24,3.1);
    for(let j=0;j<5;j++){
        const a=6+j*1.75,h=10+j*3.7;
        tooth([[s*a,6,-55,2],[s*(a+1),10,-52,1.7],[s*(a+1),h+1,-51,1.14],[s*(a-.5),h+4,-50,.025]]);
    }
}
// The lower faces of the throne and its stairs are masses of the damned.
walls.push([0,11.3,-49.97,14,6.6,0,3,12,.49]);
for(let i=0;i<4;i++)walls.push([0,(i+1)*2-.55,-39.98-i*3,14+i*2,1.1,0,1]);
group('Gate of the lost');
const stonework=masonry(batch,face);
for(const w of walls)stonework.wall(...w);
group('Temple paving');
bakePaving();
paving(batch,face,floors);
inlays(glow);windfall(glow);
seal((color,...points)=>glow(color,...points.map(p=>p.map((v,i)=>v+landing[i]))),false);
group('Lights of Jigoku',true);
bakeCharcoal();
batch.material=1;
batch.uv=[];
for(const polygon of coals){
    face(...polygon);
    for(let i=1;i<polygon.length;i++)batch.uv.push(.025,.025);
}
// Project one continuous fracture pattern over the sloping fuel. Rotate
// per bowl without splitting it into separate materials or runtime draws.
function coalBed(x,y,z,radius,depth,segments){
    const sample=(i,j)=>{
        const a=tau*i/segments,r=[0,.18,.351,.51][j];
        const rise=[.118,.103,.056,-.015][j]+(j===1||j===2 ? .042*sin(4*a+x+.82*j)*cos(a+z):0);
        const u=a+3*x+.72*z;
        return [[x+radius*r*sin(a),y+depth*rise,z+radius*r*cos(a)],[.5+.96*r*sin(u),.5+.96*r*cos(u)]];
    };
    for(let i=0;i<segments;i++)for(let j=0;j<3;j++){
        const quad=[sample(i,j),sample(i,j+1),sample(i+1,j+1)];
        if(j)quad.push(sample(i+1,j));
        face('ffffff',...quad.map(p=>p[0]));
        for(const [,uv] of quad)batch.uv.push(...uv);
    }
}
for(const {x,y,z} of bowls)coalBed(x,y,z,1,1,12);
for(const [x,z,r] of cauldrons)coalBed(x,.415,z,.96*r/.51,1.66,16);
store('ravine');
group('Judgement seal',true);
seal(face,true);
store('seal');
group('Living fire',true);
const fireCore=batch;
group('Firelight',true);
fireTracks=fireMesh(fireCore,batch,bowls,cauldrons);
store('fire');
// The ends of this repeating column sit below the lake and high above
// the court. One rigid node moves the entire field without per-spark updates.
group('Cinders',true);
for(let i=0;i<530;i++){
    const x=(rand()-.5)*88,z=rand()*110-65,y=rand()*12-14;
    const r=.009+rand()**3*.047;
    const c=['ff5310','ffad29','ff6d0b','ff4217'][i%4];
    for(let j=0;j<6;j++){
        const h=y+12*j;
        face([c,'ffdf74','da2104'],[x-r,h,z+r],[x+r,h,z-r],[x+r*1.6,h+r*3.5,z]);
    }
}
store('embers');
// Reusable mesh aligned with local +Z; one draw per taut tether.
group('Chain',true);
{
    const links=48, overhang=.62, pitch=1/(links-1+2*overhang);
    const loop=[[0,1],[.96,.68],[1,0],[.96,-.68],[0,-1],[-.96,-.68],[-1,0],[-.96,.68]];
    // Outer ridge, raised shoulder, recessed inner ridge and underside.
    const profile=[[.026,overhang,0],[.023,.585,.005],
        [.018,.55,0],[.022,.585,-.005]];
    const iron=['bc9b7a','887463','352d30','584840'];
    const bronze=['ffd388','df8a42','663831','99522e'];
    for(let i=0;i<links;i++){
        const angle=(i%2===0?1:-1)*Math.PI/4;
        const at=(k,j)=>{
            const [x,z]=loop[k%loop.length];
            const [width,radius,depth]=profile[j%profile.length];
            // Spend more links near the wrist, where their silhouette
            // covers the most pixels. The remap preserves both endpoints.
            const t=(i+overhang+z*radius)*pitch;
            return [x*width*cos(angle)-depth*sin(angle),
                x*width*sin(angle)+depth*cos(angle),t*(.38+.62*t)];
        };
        for(let k=0;k<loop.length;k++)for(let j=0;j<profile.length;j++){
            const tint=point=>((point+2*(i%2))%loop.length<3?bronze:iron)[j];
            face([tint(k),tint(k+1),tint(k+1),tint(k)],at(k,j),at(k+1,j),at(k+1,j+1),at(k,j+1));
        }
    }
}
store('tether');
group('Shock wave',true);
for(let i=0;i<64;i++){
    const p=(k,r,y)=>[sin(k*tau/64)*r,y,cos(k*tau/64)*r];
    face('ff4822',p(i,1,.05),p(i+1,1,.05),p(i+1,1,.41),p(i,1,.41));
    face('ffbe42',p(i,1,.41),p(i+1,1,.41),p(i+1,.95,.03),p(i,.95,.03));
}
store('pulse');
// One opaque primitive per region. No material switches for individual stones.
function store(name,course){
const binary=[],bufferViews=[],accessors=[];
let bytes=0;
function accessor(data,type,components,index=false){
    const array=index?new Uint16Array(data):new Float32Array(data);
    if(index&&data.some(i=>i>65535))throw Error('Split oversized region');
    const view=bufferViews.push({buffer:0,byteOffset:bytes,byteLength:array.byteLength})-1;
    const padded=Buffer.alloc((array.byteLength+3)&~3);
    Buffer.from(array.buffer).copy(padded);binary.push(padded);bytes+=padded.length;
    const entry={bufferView:view,componentType:index?5123:5126,count:data.length/components,type};
    if(components===3){
        entry.min=[Infinity,Infinity,Infinity];entry.max=[-Infinity,-Infinity,-Infinity];
        array.forEach((v,i)=>{entry.min[i%3]=Math.min(entry.min[i%3],v);entry.max[i%3]=Math.max(entry.max[i%3],v);});
    }
    return accessors.push(entry)-1;
}
const primitives=groups.map((g,index)=>({
    attributes:{POSITION:accessor(g.positions,'VEC3',3),NORMAL:accessor(g.normals,'VEC3',3),COLOR_0:g.blend?accessor(g.colors,'VEC4',4):accessor(g.colors,'VEC3',3),
        ...(g.joints?{JOINTS_0:accessor(g.joints,'VEC4',4,true),WEIGHTS_0:accessor(g.weights,'VEC4',4)}:{}),
        ...(g.uv?{TEXCOORD_0:accessor(g.uv,'VEC2',2)}:{})},
    indices:accessor(g.indices,'SCALAR',1,true),material:g.material??(g.blend?2:g.unlit?(g.uv?2+index:1):0)
}));
const doc={asset:{version:'2.0',generator:'Thalassa'},scene:0,scenes:[{nodes:[0]}],nodes:[{mesh:0}],
    extensionsUsed:['KHR_materials_unlit'],meshes:[{primitives}],
    materials:[{doubleSided:true,pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:.94}},
        {doubleSided:true,extensions:{KHR_materials_unlit:{}}}],
    accessors,bufferViews,buffers:[{byteLength:bytes}]};
if(name==='skyhand'){
    animatePrisoner(doc,accessor,handRig);
    doc.buffers[0].byteLength=bytes;
}
if(name==='storm'){
    stormAnimation(doc,accessor);
    doc.buffers[0].byteLength=bytes;
}
if(name==='fire'){
    fireAnimation(doc,accessor,fireTracks);
    doc.buffers[0].byteLength=bytes;
}
if(name==='embers'){
    const input=accessor([0,2,4,6,8,10,12],'SCALAR',1);
    accessors[input].min=[0];accessors[input].max=[12];
    const output=accessor([0,0,0, .51,2,-.12, .68,4,.23, .42,6,.45, -.21,8,.28, -.39,10,.12, 0,12,0],'VEC3',3);
    doc.animations=[{name:'Updraft',samplers:[{input,output,interpolation:'LINEAR'}],
        channels:[{sampler:0,target:{node:0,path:'translation'}}]}];
    doc.buffers[0].byteLength=bytes;
}
if(name==='highlands'){
    doc.images=[{uri:'altitude.png'},{uri:'stratus.png'}];
    doc.samplers=[{wrapS:33071,wrapT:33071}];
    doc.textures=doc.images.map((_,source)=>({source,sampler:0}));
    for(const index of [0,1])doc.materials.push({doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index}},extensions:{KHR_materials_unlit:{}}});
}
if(name==='belfry'||name==='arcade'||name.startsWith('city-block-')){
    doc.images=[{uri:name.startsWith('city-block-')?'city-masonry.png':'limestone.png'}];
    doc.textures=[{source:0}];
    doc.materials[0].pbrMetallicRoughness.baseColorTexture={index:0};
}
if(name==='ravine'){
    doc.images=[{uri:'basalt.png'},{uri:'damnation.png'},{uri:'charcoal.png'},{uri:'paving.png'}];
    doc.textures=doc.images.map((_,source)=>({source}));
    doc.materials[1].pbrMetallicRoughness={baseColorTexture:{index:2}};
    doc.materials.push({doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index:1},metallicFactor:0,roughnessFactor:.91}});
    doc.materials.push({doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index:3},metallicFactor:0,roughnessFactor:.82}});
    doc.materials[0].pbrMetallicRoughness.baseColorTexture={index:0};
}
if(name==='sky'){
    doc.images=[{uri:'horizon.png'},{uri:'lava.png'}];
    doc.textures=[{source:0,sampler:0},{source:1}];
    doc.samplers=[{wrapS:33071,wrapT:33071}];
    for(const index of [0,1])doc.materials.push({doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index}},extensions:{KHR_materials_unlit:{}}});
}
const json=Buffer.from(JSON.stringify(doc)),chunk=Buffer.alloc((json.length+3)&~3,32);
json.copy(chunk);
const u32=(...values)=>Buffer.from(new Uint32Array(values).buffer);
const glb=Buffer.concat([u32(0x46546c67,2,28+chunk.length+bytes,chunk.length,0x4e4f534a),chunk,u32(bytes,0x004e4942),...binary]);
const triangles=groups.reduce((n,g)=>n+g.indices.length/3,0);
writeFileSync(new URL(name+'.glb',import.meta.url),glb);
if(name==='ravine'||course)writeFileSync(new URL(name+'.json',import.meta.url),JSON.stringify({triangles,landing,shapes,...course},(_,v)=>typeof v==='number'?Number(v.toFixed(5)):v)+'\n');
console.log({name,triangles,regions:groups.length,bytes:glb.length,colliders:shapes.length});

    groups.length=0;
}

// Shared seamless stone grain. Project the same texture along each face's
// dominant axis so walls and paving retain a consistent world-space scale.
const size=512,stone=new PNG({width:size,height:size}),noise=new Float32Array(size*size);
for(let f=4;f<=512;f*=2){
    const grid=Float32Array.from({length:f*f},()=>rand()-.5);
    const get=(x,y)=>grid[(x%f)+(y%f)*f],mix=(a,b,t)=>a+(b-a)*t;
    for(let y=0;y<size;y++)for(let x=0;x<size;x++){
        const px=x*f/size,py=y*f/size,i=Math.floor(px),j=Math.floor(py);
        noise[x+y*size]+=mix(mix(get(i,j),get(i+1,j),px-i),mix(get(i,j+1),get(i+1,j+1),px-i),py-j)*(.87+f/450);
    }
}
for(let i=0;i<noise.length;i++){
    const grain=225+noise[i]*23-42*(Math.abs(noise[i])<.033);
    const v=Math.max(0,Math.min(255,grain));
    stone.data.set([v,v,v,255],i*4);
}
writeFileSync(new URL('basalt.png',import.meta.url),PNG.sync.write(stone,{colorType:0}));
