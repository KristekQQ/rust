// Offline bake. One set of world-space hulls drives AI, VR and hook targeting.
import {readFileSync,writeFileSync} from 'node:fs';
import {PNG} from 'pngjs';
import {bakeCity} from './city-art.mjs';
import {lit,unlit,primitive,polar,face,prism,writeGlb} from './stage-geometry.mjs';
const {min,max,floor,abs,cos,sin,PI,hypot,exp,sqrt}=Math;
const TAU=2*PI;
const local=f=>new URL(f,import.meta.url);
let seed=72663;
const rand=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
const tint=(c,n)=>c.map(x=>max(0,min(255,x*n)));
function tex(w,h,sample){
    const png=new PNG({width:w,height:h});
    for(let j=0;j<h;j++)for(let i=0;i<w;i++){
        const rgb=sample((i+.5)/w,(j+.5)/h,i,j);
        for(let l=0;l<4;l++)png.data[4*(j*w+i)+l]=Math.round(max(0,min(255,rgb[l]??255)));
    }
    return PNG.sync.write(png);
}
const stone=tex(256,256,(u,v,i,j)=>{
    const y=v*12,x=u*6+.5*(floor(y)%2),seam=min(x%1,1-x%1,y%1,1-y%1);
    const color=201+9*sin(floor(y)*2.8+floor(x)*4.2)+10*cos(u*21+v*53+sin(v*37))+30*(rand()-.5)
        +8*cos(v*131+sin(u*43))*sin(v*364+u*30)-(seam<.033?56:seam<.07?-18:0);
    return [color,color+3,color+6];
});
function map(radius,rise=1){
    const shapes=[],anchors=[],models=[];
    const instance=(name,...p)=>{
        let model=models.find(m=>m.name===name);
        if(!model){model={name,places:[]};models.push(model);}
        if(!p.length)p=[0,0,0,1,1,1];
        p[1]*=rise;p[4]*=rise;
        model.places.push(p);
        return model;
    };
    function box(x,z,w,d,b,t){
        b*=rise;t*=rise;
        const minX=x-w/2,maxX=x+w/2,minZ=z-d/2,maxZ=z+d/2;
        shapes.push({bounds:{minX,maxX,minY:b,maxY:t,minZ,maxZ},
            planes:[[1,0,0,maxX],[-1,0,0,-minX],[0,1,0,t],[0,-1,0,-b],[0,0,1,maxZ],[0,0,-1,-minZ]]
                .map(([x,y,z,d])=>({x,y,z,d}))});
    }
    return {box,instance,shapes,anchors,save(name){
        anchors.sort((a,b)=>hypot(...a)-hypot(...b));
        const doc={radius,models,shapes,anchors:anchors.slice(0,320)};
        writeFileSync(local(name+'.json'),JSON.stringify(doc,(_,v)=>typeof v==='number'?Number(v.toFixed(5)):v));
        console.log(name,models.map(m=>[m.name,m.places.length]),shapes.length,doc.anchors.length);
    }};
}
function pavement(g,x,z,width,depth,y,color,uvSize=4){
    const p=[[x-width/2,y,z-depth/2],[x-width/2,y,z+depth/2],[x+width/2,y,z+depth/2],[x+width/2,y,z-depth/2]];
    face(g,p,color,p.map(([a,,b])=>[a/uvSize,b/uvSize]));
}
function city(){
    const m=map(52);
    const source=JSON.parse(readFileSync(local('../thalassa/belfry.json'),'utf8'));
    const [dx,dz,,,clearance]=source.streetGrid;
    const hx=dx/2-clearance,hz=dz/2-clearance;
    // Re-centre a complete 8x8 district. Widen avenues without stretching the
    // architecture. Rebase the original convex planes, including sloping roofs.
    const spacingX=20,spacingZ=19.5;
    m.box(0,0,spacingX*8,spacingZ*8,-1,0);
    for(const block of source.cityBlocks)for(const [x,sy,z] of block.places){
        const i=x/dx-4.5,j=z/dz;
        if(abs(i)>3.5||abs(j)>3.5)continue;
        const cx=i*spacingX,cz=j*spacingZ;
        const first=m.shapes.length;
        const parcel=m.instance(block.name.replace('block','house'),cx,0,cz,.25,sy/4,.25);
        const tx=cx-x/4,tz=cz-z/4;
        for(const {bounds:b,planes} of source.shapes){
            if(b.minX<x-hx-.01||b.maxX>x+hx+.01||b.minZ<z-hz-.01||b.maxZ>z+hz+.01||b.minY<-.01)continue;
            const bounds={minX:b.minX/4+tx,maxX:b.maxX/4+tx,minZ:b.minZ/4+tz,maxZ:b.maxZ/4+tz,minY:b.minY/4,maxY:b.maxY/4};
            m.shapes.push({bounds,planes:planes.map(p=>({...p,d:p.d/4+p.x*tx+p.z*tz}))});
            if(bounds.minY===0 && bounds.maxY>1.95){
                const {minX:a,maxX:b,minZ:c,maxZ:d,maxY:y}=bounds;
                for(const xx of [a+.22,b-.22])for(const zz of [c+.22,d-.22])m.anchors.push([xx,y-.22,zz]);
            }
        }
        (parcel.hulls??=[]).push([first,m.shapes.length-first]);
    }
    bakeCity(tex,spacingX,spacingZ,m);
    m.instance('city-streets');
    m.instance('city-skyline');
    m.save('city');
}
if(!process.argv.includes('--cathedral-only'))city();

// Submerged nave. Repeated bays are rigid and use the same few indexed meshes
// in both eyes. Leadwork and capillary fractures live in the glazing atlas.
function cathedral(){
    // More bays, not longer grapple lines. Keep the low anchor tiers
    // within shooting range and raise the windows and their hulls together.
    const X=54,Z=72,rise=1.54,nave=12.5,aisle=34,last=65;
    const rows=[-aisle,-nave,nave,aisle];
    const m=map(70,rise),slate=[102,120,139],pearl=[175,189,201],deep=[62,74,89],
        iron=[49,58,66],brass=[198,162,100],bright=[216,225,230];
    const lancet=tex(256,512,(u,v)=>{
        const x=u*8,y=v*22,diam=abs((x+y)%1-.5),fret=abs((x-y+28)%1-.5);
        const edge=min(diam,fret);
        const tile=sin(floor(x+y+.5)*7.33+floor(x-y+.5)*13.501);
        const a=abs(u-.5)*2,b=abs(v-.35)*1.45;
        if(a>.89||edge<.028||abs(a-.78)<.023)return [55,71,91];
        const shade=(.85+.09*tile+.035*rand())*max(.34,1.15-.29*a-.52*b);
        return tint(a>.79?[249,209,138]:[205,234,255],shade);
    });
    const wheel=tex(768,768,(u,v)=>{
        const x=u*2-1,y=v*2-1,r=hypot(x,y),t=Math.atan2(y,x);
        const fold=n=>(t+4*PI+PI/n)%(TAU/n)-PI/n;
        const a=fold(12),p=cos(a)*r,q=sin(a)*r;
        const petal=hypot(p-.626,q*1.77);
        const trefoil=hypot(p-.752,q);
        const leaf=hypot(cos(fold(24))*r-.906,sin(fold(24))*r);
        const line=min(abs(petal-.31),abs(trefoil-.127)*1.3,abs(r-.267),abs(r-.96),abs(r-.146),
            abs(leaf-.077),abs(r-.848),abs(r-.303),abs(r-.829),
            r>.286&&r<.84?abs(fold(12)*r):1,r<.265?abs(sin(t*6)*r):1);
        if(r>.977||line<.013)return [35,46,57];
        if(line<.017||abs(r-.932)<.006)return brass;
        const a1=(t+4*PI)/TAU, lead=min(abs((a1*96+3*r)%1-.5),abs((r*32+.5*cos(t*12))%1-.5));
        const sparkle=(.88+.09*cos(11*floor(a1*96+r*3)+8*floor(r*32))+.07*rand())*(lead<.04?.65:1);
        return tint(r<.144||trefoil<.12||leaf<.074?[255,240,201]:petal<.3||r<.275?[221,243,255]:[97,152,188],sparkle);
    });
    const archPoint=(w,h,sign,t)=>{
        const a=t*PI/3;
        return [sign*w*(2*cos(a)-1),h*sin(a)/sin(PI/3)];
    };
    function part(name,axis=0){
        const groups=[],wall=primitive(groups,0),metal=primitive(groups,1);
        const P=(u,y,v)=>axis?[v,y,u]:[u,y,v];
        function pier(u,v,y,top,r,s,c,n=8){
            const rim=(size,h)=>Array.from({length:n},(_,i)=>P(u+size*sin(i*TAU/n),h,v+size*cos(i*TAU/n)));
            prism(c===brass?metal:wall,rim(r,y),rim(s,top),c);
        }
        function block(u,v,y,top,width,depth,c){
            const edge=Y=>[[-1,-1],[-1,1],[1,1],[1,-1]].map(([i,j])=>P(u+i*width/2,Y,v+j*depth/2));
            prism(c===brass?metal:wall,edge(y),edge(top),c);
        }
        function arch(cx,z,base,w,h,rib,depth,c,n=7){
            const g=c===brass?metal:wall;
            for(const sign of [-1,1])for(let i=0;i<n;i++){
                const path=(t,r,d)=>{const [x,y]=archPoint(w+r,h+r,sign,t/n);return P(cx+x,base+y,z+d);};
                for(const v of [-depth,depth])
                    face(g,[path(i,0,v),path(i+1,0,v),path(i+1,rib,v),path(i,rib,v)],c);
                face(g,[path(i,0,depth),path(i+1,0,depth),path(i+1,0,-depth),path(i,0,-depth)],tint(c,.72));
                face(g,[path(i,rib,-depth),path(i+1,rib,-depth),path(i+1,rib,depth),path(i,rib,depth)],tint(c,1.13));
            }
        }
        function post(x,z,h,s){
            const steps=[[0,.38,1.38,1.35,slate],[.38,.68,1.28,1.07,pearl],[.68,.78,1.11,1.11,brass],
                [.78,1.28,1.06,.87,slate],[1.28,h-1.25,.84,.71,slate],[h-1.25,h-1.14,.91,.91,brass],
                [h-1.14,h-.51,.88,1.37,pearl],[h-.51,h-.38,1.39,1.4,deep],[h-.38,h,1.43,1.42,pearl]];
            for(const [a,b,r,t,c] of steps)pier(x,z,a,b,r*s,t*s,c);
            for(let i=0;i<8;i++){
                const u=x+cos(i*PI/4)*s*.78,v=z+sin(i*PI/4)*s*.78;
                pier(u,v,1,h-1,s*.204,s*.147,i%2?deep:pearl,5);
            }
        }
        function finish(textures=[],materials=[]){
            const mats=[lit(0,.82),lit(null,.43,.48),...materials];
            writeGlb(name,groups.filter(g=>g.indices.length),mats,[stone,...textures]);
        }
        return {P,wall,metal,groups,arch,block,pier,post,finish};
    }
    function bay(name,axis,rose){
        const q=part(name,axis),{P,wall,metal,groups,arch,block,pier,post}=q;
        const glass=primitive(groups,2),medallion=primitive(groups,3);
        // Lit lancets are actual arched openings, behind the recessed orders.
        function window(x,y,w,h,rise,z){
            const contour=[[-w,0],[w,0]];
            for(const sign of [1,-1])for(let i=0;i<=7;i++){
                if(i===0&&sign<0)continue;
                const [u,v]=archPoint(w,rise,sign,(sign>0?i:7-i)/7);
                contour.push([u,h+v]);
            }
            face(glass,contour.map(([u,v])=>P(x+u,y+v,z)),[254,255,255],
                contour.map(([u,v])=>[.5+u/(2*w),1-v/(h+rise)]));
            for(const i of [-1,1])block(x+i*(w+.07),z,y-.09,y+h,.155,.38,pearl);
            arch(x,z,h+y,w,rise,.145,.2,pearl,6);
        }
        const W=rose?7.5:5;
        block(0,0,-.8,24,2*W,.66,deep);
        for(const z of [-.54,.54]){
            const d=Math.sign(z);
            for(const x of [-W, W]) {
                pier(x,z,0,21,.44,.28,slate,6);
                pier(x,z,21,24.3,.52,.06,pearl,6);
            }
            const n=rose?5:3;
            for(let i=0;i<n;i++){
                const x=(i-(n-1)/2)*(2*W-1.6)/n;
                window(x,.64,rose?.82:1.04,3.8,2,z);
                arch(x,z+.20*d,4.42,rose?.99:1.24,2.24,.23,.27,slate);
            }
            for(const [y,h,r,c] of [[.06,.4,.65,slate],[6.88,.26,.45,pearl],[7.14,.14,.63,brass],[7.28,.27,.68,slate],[21.4,.46,.54,pearl]])
                block(0,z,y,y+h,W*2,r,c);
            if(rose){
                const cy=13.7,r=5.54;
                const circle=(a,R,v=0)=>P(Math.cos(a)*R,cy+Math.sin(a)*R,z+d*v);
                const angles=Array.from({length:72},(_,k)=>k*TAU/72);
                face(medallion,angles.map(a=>circle(a,r)),bright,angles.map(a=>[.5+cos(a)*.5,.5+sin(a)*.5]));
                for(let k=0;k<72;k++){
                    const a=angles[k],b=a+TAU/72;
                    for(const [R,rim,off,c] of [[r,.32,.06,pearl],[r+.33,.15,.25,brass],[r+.48,.24,.14,slate],[r*.3,.13,.12,pearl]])
                        face(c===brass?metal:wall,[circle(a,R,off),circle(b,R,off),circle(b,R+rim,off),circle(a,R+rim,off)],c);
                    if(k%6===0)face(wall,[circle(a-.034,r*.3,.10),circle(a-.015,r*.85,.10),circle(a+.015,r*.85,.10),circle(a+.034,r*.3,.10)],deep);
                }
                arch(0,z,12.3,6.26,9.12,.34,.4,slate,14);
                arch(0,z,12.3,6.65,9.56,.092,.42,brass,14);
            }else{
                for(let j=-1;j<2;j++)window(2.42*j,8.35,1,6.17+(j===0?2.1:0),2.3,z);
                arch(0,z,14.18,3.99,6.62,.38,.32,pearl,9);
                arch(0,z,14.18,4.44,7.14,.12,.43,brass,9);
            }
        }
        q.finish(rose?[lancet,wheel]:[lancet],rose?[unlit(1),unlit(2)]:[unlit(1)]);
    }
    for(const axis of [0,1])for(const rose of [false,true]){
        const name='cathedral-'+(axis?'transept':'apse')+(rose?'-rose':'');
        bay(name,axis,rose);
        // Keep a circular rose between matched runs of lancets.
        const end=axis?Z:X,halfRose=7.5*rise,count=axis?6:4;
        const step=(end-halfRose)/count;
        for(const s of [-1,1]){
            const place=(t,span)=>axis?m.instance(name,s*X,0,t,1,1,span):m.instance(name,t,0,s*Z,span,1,1);
            if(rose)place(0,rise);
            else for(const sign of [-1,1])for(let i=0;i<count;i++)
                place(sign*(halfRose+(i+.5)*step),step/10);
        }
    }
    for(const s of [-1,1]){
        m.box(s*X,0,1.22,2*Z+2,0,24);
        m.box(0,s*Z,2*X,1.22,0,24);
    }
    // A clear central nave with suspended galleries down both side aisles.
    {
        const {post,pier,finish}=part('cathedral-pier');
        post(0,0,10.7,.89);
        for(const [y,r,c] of [[2.6,.9,slate],[2.76,.86,brass],[7.3,.86,brass],[7.44,.95,slate]])
            pier(0,0,y,y+.12,r,r,c,10);
        pier(0,0,10.65,21.5,.59,.44,slate);
        pier(0,0,20.1,21.64,.52,1.07,pearl);
        pier(0,0,21.62,21.8,1.12,1.12,brass);
        finish();
        for(const x of rows)for(let z=-last;z<=last;z+=10){
            m.instance('cathedral-pier',x,0,z,1,1,1);
            m.box(x,z,1.57,1.57,0,21.8);
            m.box(x,z,2.15,2.15,0,.79);
            for(const y of [4.45,7.8,14.6,22.9])m.anchors.push([x-Math.sign(x)*.71,y,z]);
        }
    }
    {
        const {arch,block,pier,finish,wall,P}=part('cathedral-gallery',1);
        arch(0,0,10.4,4.36,5.62,.55,.42,slate,9);
        arch(0,0,10.4,4.21,5.46,.13,.51,brass,9);
        arch(0,0,10.4,4.99,6.48,.21,.53,pearl,9);
        block(0,0,16.79,17.22,10,1.48,pearl);
        block(0,0,17.22,17.36,10,1.56,brass);
        for(let i=-5;i<=5;i++){
            const t=i*.89;
            pier(t,0,17.32,18.55,.105,.085,pearl,5);
            if(abs(i)%2===1)pier(t,0,18.51,19.3,.184,.018,brass,5);
        }
        block(0,0,18.55,18.69,10,.37,slate);
        // Recessed spandrels between the arch ring and gallery floor.
        for(const s of [-1,1])for(let i=0;i<7;i++){
            const p=t=>{let [x,y]=archPoint(4.92,6.42,s,t/7);return [x,10.4+y];};
            const [a,y]=p(i),[b,k]=p(i+1);
            face(wall,[P(a,y,0),P(b,k,0),P(b,16.85,0),P(a,16.85,0)],deep);
        }
        finish();
        for(const x of rows)for(let z=5-last;z<last;z+=10){
            m.instance('cathedral-gallery',x,0,z,1,1,1);
            m.box(x,z,1.48,10,16.79,17.36);
            for(const s of [-1,1])for(let i=0;i<6;i++){
                const [a,y]=archPoint(4.36,5.62,s,i/6),[b,k]=archPoint(4.36,5.62,s,(i+1)/6);
                m.box(x,z+(a+b)*.5,.86,abs(a-b),10.4+.5*(y+k),16.8);
            }
        }
    }
    {
        const {arch,finish}=part('cathedral-vault');
        arch(0,0,21.42,nave-.21,9.22,.58,.35,slate,14);
        arch(0,0,21.42,nave-.4,8.96,.21,.42,brass,14);
        for(const s of [-1,1]) {
            arch(s*(nave+aisle)/2,0,21.42,(aisle-nave)/2-.18,5.25,.36,.33,pearl,10);
            arch(s*(aisle+X)/2,0,21.42,(X-aisle)/2-.18,5.25,.36,.33,pearl,10);
        }
        finish();
        for(let z=-last;z<=last;z+=10){
            m.instance('cathedral-vault',0,0,z,1,1,1);
            for(const sign of [-1,1])for(let i=0;i<8;i++){
                const [a,y]=archPoint(nave-.21,9.22,sign,i/8),[b,k]=archPoint(nave-.21,9.22,sign,(i+1)/8);
                m.box((a+b)*.5,z,abs(a-b)+.02,.68,21.42+y,22+k);
            }
        }
        const shell=part('cathedral-ceiling');
        for(const sign of [-1,1])for(let i=0;i<10;i++){
            const [a,y]=archPoint(nave,9.3,sign,i/10),[b,t]=archPoint(nave,9.3,sign,(i+1)/10);
            face(shell.wall,[[a,22+y,-Z],[b,22+t,-Z],[b,22+t,Z],[a,22+y,Z]],slate);
            m.box((a+b)/2,0,abs(a-b)+.02,2*Z,22+(y+t)/2,32);
        }
        for(const s of [-1,1]){
            const side=(X+nave)*.5*s;
            shell.block(side,0,26.8,27.6,X-nave,2*Z,deep);
            m.box(side,0,X-nave,2*Z,26.8,27.6);
            shell.block(0,Z*s,23,32,2*X,.72,deep);
            shell.block(X*s,0,23,27,1,2*Z,deep);
            m.box(0,Z*s,2*X,1,23,32);
            m.box(X*s,0,1,2*Z,23,27);
        }
        shell.finish();
        m.instance('cathedral-ceiling');
    }
    // A single rippled stone pool, with soft streaks underneath the four
    // windows. No second view or screen-space reflection pass in either eye.
    const water=tex(1024,1024,(u,v,x,y)=>{
        const rx=sin(104*v+16*u+sin(28*u)*2.1)+.52*cos(55*v-37*u);
        const rz=cos(137*u+42*v+3*cos(32*v))+.48*sin(45*u-63*v);
        const wave=sin(1760*v+rx*4+cos(84*u))+cos(520*u+3*rz)*.64+sin(1831*v+602*u+rx*5)*.49;
        const bend=rx+rz*.75+rand()-.5;
        const pool=exp(-(((u-.5)*8+.103*bend)**2))+exp(-(((v-.5)*8+.11*bend)**2));
        const reflection=pool*(10+33*Math.pow(max(0,(wave+1.5)/3.62),2)+12*sin(155*u+bend));
        const seams=min(abs(u*60%1-.5),abs(v*80%1-.5));
        const glint=max(0,wave-1.42)**1.5;
        const n=wave*3+reflection*.48+glint*28+3*bend+(seams<.013?-10:0);
        return [56+n,74+n,88+n];
    });
    const smoke=tex(256,128,(u,v)=>{
        const t=u*TAU,f=sin(t*3+sin(t*5+v*9))+cos(t*6-v*6)*.52+sin(t*11+v*7)*.29+sin(t*33+v*15)*.15;
        return [162,195,220,105*exp(-((v-.83+.07*f)**2)*13)*min(1,(1-v)*10)*(1+.29*f)];
    });
    const sun=tex(128,128,(u,v)=>{
        const a=(u-.5)*2;
        return [214,234,255,(1-a*a)**3*(1-v)**.8*(40+5*sin(71*u)+8*sin(33*u+1)+7*cos(16*u))];
    });
    const pool=[],tiles=primitive(pool,0),fog=primitive(pool,1),beams=primitive(pool,2);
    pavement(tiles,0,0,2*X+1,2*Z+1,0,[255,255,255],2*Z+1);
    tiles.uv=[0,0,0,1,1,1,1,0];
    m.box(0,0,2*X+1,2*Z+1,-.72,0);
    const uv=[[0,1],[1,1],[1,0],[0,0]];
    for(const s of [-1,1]){
        for(const x of [-48,-32,-16,0,16,32,48])face(fog,[[x-9,-.3,(Z-4)*s],[x+9,-.3,(Z-4)*s],[x+9,4.2,(Z-4)*s],[x-9,4.2,(Z-4)*s]],bright,uv);
        for(const z of [-60,-40,-20,0,20,40,60])face(fog,[[(X-3)*s,-.3,z-11],[(X-3)*s,-.3,z+11],[(X-3)*s,4.2,z+11],[(X-3)*s,4.2,z-11]],bright,uv);
        for(const x of [-3.6,.4,3.8]) {
            const z=s*(Z-1.4),dx=14;
            face(beams,[[x+dx-4,0,z*.23],[x+dx+5,0,z*.23],[x+2.3,16,z],[x-1.9,16,z]],bright,uv);
        }
        for(const z of [-13,0,13]){
            const x=(X-1.2)*s;
            face(beams,[[x*.16,0,z-1],[x*.16,0,z+8],[x,16,z+2.4],[x,16,z-2.4]],bright,uv);
        }
    }
    writeGlb('cathedral-water',pool,[lit(0,.41,.13),{...unlit(1),alphaMode:'BLEND'},{...unlit(2),alphaMode:'BLEND'}],[water,smoke,sun]);
    m.instance('cathedral-water');
    m.save('cathedral');
}
if(!process.argv.includes('--city-only'))cathedral();
