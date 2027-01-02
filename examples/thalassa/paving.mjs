// Offline only. A 6.4 m repeat of staggered, dressed slate. Prebake the
// chipped joints, directional edge lighting and grain into one colour map.
import {PNG} from 'pngjs';
import {writeFileSync} from 'node:fs';

const mix=(a,b,t)=>a+(b-a)*t;
const sat=x=>Math.min(1,Math.max(0,x));
const smooth=x=>sat(x)**2*(3-2*sat(x));
const fract=x=>x-Math.floor(x);
const {abs,sin,cos,exp}=Math;

export function bakePaving(){
    const n=1024,atlas=new PNG({width:n,height:n});
    let seed=7301;
    const random=()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296);
    const grid=Float32Array.from({length:1024*1024},()=>random()-.5);
    function noise(u,v,f,g=f){
        const x=fract(u)*f,y=fract(v)*g;
        const i=Math.floor(x),j=Math.floor(y),p=smooth(x-i),q=smooth(y-j);
        const row=j=>mix(grid[j*n+i],grid[j*n+(i+1)%f],p);
        return mix(row(j),row((j+1)%g),q);
    }
    const rows=[0,.17,.317,.515,.666,.81,1];
    const blocks=rows.slice(1).map((_,j)=>{
        const count=[4,3,4,4,3,4][j];
        const cuts=Array.from({length:count},(_,i)=>(i+(i ? .34*(random()-.5) : 0))/count);
        return {offset:j*.137,cuts:[...cuts,1],tiles:cuts.map(()=>({
            tone:random()-.5,vein:random(),grain:random()*2,chip:random()
        }))};
    });
    for(let j=0;j<n;j++)for(let i=0;i<n;i++){
        const u=(i+.5)/n,v=(j+.5)/n;
        const grain=noise(u,v,512),dust=noise(u,v,991);
        const flake=noise(u,v,124),dent=noise(u,v,53);
        const rough=.006*dent+.003*flake+.002*grain;
        const y=fract(v+.003*noise(u,v,12)+rough*.53);
        const row=rows.findIndex(edge=>edge>y)-1;
        const {cuts,tiles,offset}=blocks[row];
        const x=fract(u+offset+.004*noise(v,u,15)+rough);
        const col=cuts.findIndex(edge=>edge>x)-1;
        const {tone,vein,grain:angle,chip}=tiles[col];
        const a=x-cuts[col],b=cuts[col+1]-x,c=y-rows[row],d=rows[row+1]-y;
        const dx=Math.min(a,b),dy=Math.min(c,d);
        const chipDepth=Math.max(0,dent+.62*flake+.44*grain-.16)**2;
        const r=(.005+.009*chip);
        const corner=Math.hypot(Math.max(0,r-dx),Math.max(0,r-dy));
        const edge=n*(Math.min(dx,dy,r-corner)-.00115-.020*chipDepth);
        const slope=dx<dy?(a<b?1:-.68):(c<d?.82:-.85);
        const layer=noise(u,v,8)+.53*noise(u,v,16)+.31*noise(u,v,32);
        const strata=noise(u+vein,v+angle+layer*.024,25,133);
        const wet=noise(u,v,5)+.46*layer+.25*dent;
        const mica=noise(u+angle,v+vein,310,525);
        const scratch=abs(noise(u+.007*dent,v+.002*flake,9,16)+.11*dent+.042*grain);
        const fissure=(1-smooth(scratch*44))*smooth((layer+.28)*3);
        const chipLight=exp(-Math.max(0,edge)*.45)*slope*(46+35*flake);
        const grainValue=17*grain+23*dust+13*mica+11*flake+17*strata;
        const polish=smooth((wet+.11)*2.1);
        const ash=20*smooth((dent*.55+grain*.36+dust*.74-.29)*5);
        const value=78+tone*25+layer*25+grainValue+polish*15+ash-31*fissure;
        const lit=mix(15+9*dent+10*dust,value+chipLight,smooth((edge+.4)*.69));
        const blue=(.65+polish*.35)*sat(lit/60);
        const k=4*(i+n*j);
        for(const [ch,c] of [lit-12*blue,lit+5*blue,lit+19*blue].entries())
            atlas.data[k+ch]=Math.round(255*sat(c/255));
        atlas.data[k+3]=255;
    }
    writeFileSync(new URL('paving.png',import.meta.url),PNG.sync.write(atlas,{colorType:2}));
}

// Keep the paving continuous across the connected decks. Only the baked
// light changes near the walls. The collision surface stays perfectly flat.
export function paving(batch,face,floors){
    batch.material=3;
    batch.uv=[];
    for(const [x,y,z,w,d] of floors){
        const cols=Math.ceil(w/2),rows=Math.ceil(d/2);
        const sample=(i,j)=>{
            const X=x+w*(i/cols-.5),Z=z+d*(j/rows-.5);
            const edge=1-smooth(Math.min(i,cols-i)*w/cols/1.65);
            const l=.90+.048*sin(1.6*X+Z)*cos(.6*Z)+.031*cos(X*.8-Z*.31);
            const tint=[.88-.08*edge,.98-.29*edge,.96-.38*edge].map(t=>
                Math.round(255*sat(t*l)).toString(16).padStart(2,'0')).join('');
            return {p:[X,y,Z],tint};
        };
        for(let i=0;i<cols;i++)for(let j=0;j<rows;j++){
            const quad=[sample(i,j+1),sample(i+1,j+1),sample(i+1,j),sample(i,j)];
            face(quad.map(q=>q.tint),...quad.map(q=>q.p));
        }
    }
    // face() supplies a 3.2 m world projection for lit stone.
    for(let i=0;i<batch.uv.length;i++)batch.uv[i]*=.5;
}

// Brass keys sit in a dark stone margin. Break the rail at the edge of
// each slab and reserve the patterned borders for the approach and court.
export function inlays(glow){
    for(const [half,near,far] of [[2.66,45.95,24.05],[8.65,23.95,10.05],[11.3,9.95,-21.95],[11.3,-22.05,-31.95]]){
        for(const side of [-1,1]){
            const count=Math.round((near-far)/2.75);
            for(let i=0;i<count;i++){
                const start=near-(near-far)*i/count,end=near-(near-far)*(i+1)/count;
                const z=(start+end)/2,span=(start-end)/2-.025;
                const p=(u,v,h)=>[side*(half+u),h,z+v];
                const line=(u,a,b,r,c,h)=>glow(c,p(u-r,a,h),p(u+r,a,h),p(u+r,b,h),p(u-r,b,h));
                const metal=['805d3c','98744e','705035','97704a'][(i+(side+1))%4];
                // Make each bevel a band of its own. Subpixel slivers of
                // brass over black flicker at grazing angles on the bridge.
                const shade='37282a';
                line(0,span,-span,.073,shade,.006);
                for(const s of [-1,1]){
                    for(const k of [-1,1]){
                        const a=s*.096,b=a+k*.023;
                        glow([metal,shade,shade,metal],p(a,span,.006),p(b,span,.006),p(b,-span,.006),p(a,-span,.006));
                    }
                    line(0,s*span,s*.186,.018,metal,.014);
                    for(const k of [-1,1])
                        glow(metal,p(0,s*.164,.014),p(k*.068,0,.014),p(k*.044,0,.014),p(0,s*.105,.014));
                }
                glow('c7985f',p(0,.067,.014),p(.026,0,.014),p(0,-.067,.014),p(-.026,0,.014));
            }
        }
    }
}

// A few scorched maple leaves blown against the stone kerbs. Each lobe
// folds along its vein. No moving parts, alpha cards or extra material.
export function windfall(glow){
    let seed=210;
    const random=()=>((seed=(Math.imul(seed,1664525)+1013904223)>>>0)/4294967296);
    const colors=['8a2319','bc3920','682322','9d3420','593829','b35524'];
    for(const [x,z,count] of [[-2.24,39.4,14],[2.13,41.25,9],[2.63,36.3,18],[-2.5,33,12],
        [-2.57,27.2,12],[7.83,20,10],[-8.26,16.9,12],[10.9,6.8,13],[-10.78,-17,13]]){
        for(let i=0;i<count;i++){
            const cx=x+Math.sign(x)*(.36-random()**3*1.67),cz=z+(random()-.5)*2.65;
            const size=.064+.068*random(),angle=random()*6.28;
            const tint=colors[Math.floor(colors.length*random())];
            const at=(a,r,h)=>[cx+r*size*sin(angle+a),.018+h*size,cz+r*size*cos(angle+a)];
            const base=at(0,0,.02);
            for(let k=-2;k<=2;k++){
                const len=1.11-.12*k*k,tip=at(.92*k,len,.13+random()*.19);
                const shade=at(.92*k-.36,.36*len,.05);
                const light=at(.92*k+.36,.36*len,.08);
                glow(['3b1c1b',tint,'722612'],base,shade,tip);
                glow([tint,'d56528',tint],base,tip,light);
            }
            glow('612928',at(-1.57,.05,0),at(1.57,.05,0),at(3.14,.55,.09));
        }
    }
}
