// Bake a single shared mesh per caste. The two alternating tripods have
// independent pivots so their feet can lift on the return stroke.
import {PNG} from 'pngjs';
import {primitive,lit,unlit,face,writeGlb} from './stage-geometry.mjs';
const {sin,cos,PI,exp,max,min,hypot}=Math;
const plus=(a,b)=>a.map((v,i)=>v+b[i]), sub=(a,b)=>a.map((v,i)=>v-b[i]);
const mul=(a,s)=>a.map(v=>v*s);
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const unit=v=>mul(v,1/hypot(...v));
const ring=(n,f)=>Array.from({length:n},(_,i)=>f(i*2*PI/n));
function connect(g,a,b,c){
    for(let i=0;i<a.length;i++){
        const j=(i+1)%a.length;
        face(g,[a[i],a[j],b[j],b[i]],c);
    }
}
function bulb(g,p,r,c,steps=9,rows=6){
    let last;
    for(let i=0;i<=rows;i++){
        const a=PI*(i/rows-.5);
        const row=ring(steps,t=>plus(p,[sin(t)*r[0]*max(.012,cos(a)),r[1]*sin(a),cos(t)*r[2]*max(.012,cos(a))]));
        if(last)connect(g,last,row,mul(c,.56+.52*i/rows));
        last=row;
    }
}
function limb(g,path,c,n=5){
    let last;
    for(let i=0;i<path.length;i++){
        const p=path[i].slice(0,3),r=path[i][3];
        const d=unit(sub(path[min(i+1,path.length-1)].slice(0,3),path[max(0,i-1)]));
        const u=unit(cross(d,Math.abs(d[0])<.98?[1,0,0]:[0,1,0])),v=cross(d,u);
        const row=ring(n,t=>plus(p,plus(mul(u,r*cos(t)),mul(v,r*sin(t)))));
        if(last)connect(g,last,row,c);
        last=row;
    }
}
const poolOnly=process.argv.includes('--pool-only');
if(!poolOnly)for(const nurse of [false,true]){
    const groups=[],head=primitive(groups,0),legs=[primitive(groups,0),primitive(groups,0)],fire=primitive(groups,1);
    const shell=nurse?[219,178,101]:[42,34,40], trim=nurse?[255,236,176]:[137,77,43];
    const glow=nurse?[85,255,194]:[255,92,16];
    bulb(head,[0,.134,.173],[.099,.089,.092],shell);
    bulb(head,[0,.145,.022],[.082,.071,.121],shell);
    bulb(head,[0,.129,-.096],[.049,.045,.086],trim,7,4);
    bulb(nurse?fire:head,[0,.151,-.219],[.118,.113,.154],nurse?glow:shell,10,7);
    for(const z of [-.30,-.229,-.16]){
        const v=Math.sqrt(1-((z+.219)/.154)**2);
        limb(head,[[0,.151,z-.007,.121*v],[0,.151,z+.007,.121*v]],trim,10);
    }
    for(const s of [-1,1]){
        bulb(fire,[s*.078,.156,.226],[.021,.021,.022],glow,6,4);
        limb(head,[[s*.041,.104,.225,.028],[s*.062,.078,.297,.018],[s*.018,.082,.326,.002]],trim);
        limb(head,[[s*.028,.196,.209,.009],[s*.096,.29,.26,.006],[s*.139,.258,.356,.002]],shell,4);
        for(let i=0;i<3;i++){
            const dz=1-i,k=.171+(.025*(i%2)),toe=.26+.031*(i%2);
            const g=legs[(i+(s>0?1:0))%2];
            limb(g,[[s*.045,.117,.034+dz*.076,.024],[s*k,.176,.025+dz*.164,.016],[s*toe,.022,.024+dz*.24,.009],[s*(toe+.042),.005,.047+dz*.24,.002]],shell);
            bulb(g,[s*k,.176,.025+dz*.164],[.021,.018,.021],trim,5,3);
        }
    }
    const nodes=['carapace','tripod_a','tripod_b','lantern'].map((name,mesh)=>({name,mesh}));
    nodes[0].children=[1,2,3];
    for(const g of groups)g.packedColor=true;
    writeGlb(nurse?'amber-nurse':'amber-guard',groups,[lit(null,.32,.49),unlit()],[],{nodes,scenes:[{nodes:[0]}]});
}
if(!poolOnly){
    const groups=[],g=primitive(groups,0),bead=primitive(groups,0);
    const path=Array.from({length:21},(_,i)=>{const u=i/20;return [0,4*u*(1-u),u,.0048+.005*(2*u-1)**2]});
    limb(g,path,[64,227,172],5);
    bulb(bead,[0,0,0],[.045,.04,.019],[197,255,241],7,5);
    writeGlb('amber-silk',groups,[unlit()],[],{nodes:[{name:'filament',mesh:0,children:[1]},{name:'sap',mesh:1}],scenes:[{nodes:[0]}]});
}
{
    // Tileable short wavelets. The receiver shader moves these in world
    // space, shaping the falloff and the long highlight separately per eye.
    const n=256,img=new PNG({width:n,height:n}),tau=2*PI;
    for(let i=0;i<n*n;i++){
        const x=i%n/n*tau,z=Math.floor(i/n)/n*tau;
        const bend=sin(3*x+4*z)+.61*sin(8*x-5*z)+.24*cos(15*x+7*z);
        const crossWind=cos(4*x-3*z+sin(2*z))+.6*sin(8*z+7*x);
        const a=sin(22*z+3*x+3.1*bend+crossWind);
        const b=cos(39*z-7*x+2.6*crossWind+1.4*bend);
        const c=sin(15*z+8*x+crossWind+sin(6*x-5*z));
        const water=.5+.24*a+.14*b+.12*c;
        const glint=min(1,max(0,(water-.48)*2.12)**2);
        const halo=.5+.5*sin(5*z+2*x+crossWind);
        const alpha=.10+.22*water+.12*halo+.56*glint;
        img.data.set([223+32*glint,120+42*water+61*glint,27+43*water+89*glint,255*alpha],i*4);
    }
    const groups=[],g=primitive(groups,0),steps=32;
    // Keep one draw with shared vertices. No square corners in the blend.
    for(let j=0;j<=steps;j++)for(let i=0;i<=steps;i++){
        const u=i/steps,v=j/steps;
        g.position.push(2*u-1,0,2*v-1);
        g.uv.push(u,v);
        g.normal.push(0,1,0);
        g.color.push(1,1,1);
        if(i===steps||j===steps||hypot(2*(i+.5)/steps-1,2*(j+.5)/steps-1)>1.03)continue;
        const p=j*(steps+1)+i,q=p+steps+1;
        g.indices.push(p,q,q+1,p,q+1,p+1);
    }
    g.packedColor=true;
    writeGlb('amber-pool',groups,[{...unlit(0),alphaMode:'BLEND',doubleSided:false}],[PNG.sync.write(img)]);
}
