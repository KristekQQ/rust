// The default scene retains a whole block in one primitive. Damage masks
// reference four shared nodes. The final twelve scenes use short-lived rigid
// sections, centred on their own pivots for spin and collision.
import {readFileSync} from 'node:fs';
import {face,primitive,writeGlb,lit} from './stage-geometry.mjs';
const plans=JSON.parse(readFileSync(new URL('city-fracture.json',import.meta.url)));
const {min,max,sin,cos,abs}=Math;
const uvStone=[[.51,.99],[.99,.99],[.99,.76],[.51,.76]];
const lerp=(a,b,t)=>a.map((v,k)=>v+(b[k]-v)*t);
function copyTriangle(dst,src,ids){
    for(const id of ids){
        dst.indices.push(dst.position.length/3);
        for(const [key,n] of [['position',3],['normal',3],['uv',2],['color',3]])
            dst[key].push(...src[key].slice(n*id,n*(id+1)));
    }
}
function centre(mesh){
    const lo=[Infinity,Infinity,Infinity],hi=lo.map(v=>-v);
    mesh.position.forEach((v,i)=>{const a=i%3;lo[a]=min(lo[a],v);hi[a]=max(hi[a],v);});
    const p=lo.map((v,i)=>(v+hi[i])/2);
    if(!p.every(Number.isFinite))throw Error('Missing house section');
    mesh.position=mesh.position.map((v,i)=>v-p[i%3]);
    return p;
}
// Six solver bodies carry eight rigid islands each. Each island is bound to
// exactly one joint. The baker uses the very same transforms for the sleeping
// meshes as for the final joint poses. Only the exposed surfaces are kept.
const islands=8;
const add=(a,b)=>a.map((v,k)=>v+b[k]);
const mul=(v,k)=>v.map(x=>x*k);
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const turn=(v,q)=>add(v,mul(cross(q,add(cross(q,v),mul(v,q[3]))),2));
const angle=(axis,r)=>[...mul(axis,sin(.5*r)),cos(.5*r)];
const yaw=(q,a)=>{
    const [x,y,z,w]=q,s=sin(.5*a),c=cos(.5*a);
    return [x*c+z*s,y*c+w*s,z*c-x*s,w*c-y*s];
};
function compose(a,b){
    const c=cross(a,b);
    return [...c.map((v,i)=>v+a[i]*b[3]+b[i]*a[3]),
        a[3]*b[3]-a[0]*b[0]-a[1]*b[1]-a[2]*b[2]];
}
// Project in block space on the dominant plane. Stretching a whole tile
// across every skinny triangle produces a starburst on a fractured wall.
function aggregateFace(mesh,pts,color){
    const edge=v=>add(v,mul(pts[0],-1));
    const n=cross(edge(pts[1]),edge(pts[2])).map(abs);
    const axes=[0,1,2].filter(k=>k!==n.indexOf(max(...n)));
    const lo=axes.map(k=>min(...pts.map(v=>v[k])));
    const extent=axes.map((k,i)=>max(...pts.map(v=>v[k]))-lo[i]);
    const scale=.226/max(7.7,...extent);
    const origin=lo.map((x,i)=>[.762,.512][i]+(.226-extent[i]*scale)*(.5+.47*sin(x*1.48)));
    const uv=pts.map(v=>axes.map((k,i)=>origin[i]+(v[k]-lo[i])*scale));
    face(mesh,pts,color,uv);
}
function append(dst,g,pose){
    const base=dst.position.length/3;
    if(pose){
        for(let i=0;i<g.position.length;i+=3){
            dst.position.push(...add(pose.translation,turn(g.position.slice(i,i+3),pose.rotation)));
            dst.normal.push(...turn(g.normal.slice(i,i+3),pose.rotation));
        }
    }else{
        dst.position.push(...g.position);
        dst.normal.push(...g.normal);
    }
    for(const k of ['uv','color'])dst[k].push(...g[k]);
    dst.indices.push(...g.indices.map(i=>i+base));
}
function triangles(mesh,visit){
    for(let i=0;i<mesh.indices.length;i+=3){
        visit(mesh.indices.slice(i,i+3).map(n=>[
            ...mesh.position.slice(3*n,3*n+3),...mesh.normal.slice(3*n,3*n+3),
            ...mesh.uv.slice(2*n,2*n+2),...mesh.color.slice(3*n,3*n+3)]));
    }
}
// The first two quads remain the collision roof. Splay the low perimeter
// outwards, retaining the dark rubble core behind the shattered shutters.
function bed(p,upper,variation){
    const mesh=upper?p.stump:p.ruin;
    const {x,z,w,d,eave}=p;
    const along=p.axis===0;
    const [nx,,nz,q]=p.template.planes[0];
    const ridge=.10*sin(variation*3.1);
    const depth=upper?min(3.89,.216*eave):min(5.85,.349*eave);
    const base=(a,b)=>upper?.5*eave*(1-q-a*nx-b*nz):0;
    const height=(a,b)=>{
        const [u,v]=along?[a,b]:[b,a];
        return base(a,b)+depth*(.18+.064*u+.77*(v<ridge?(1+v)/(1+ridge):(1-v)/(1-ridge)));
    };
    const point=(u,v,h=height)=>{
        const [a,b]=along?[u,v]:[v,u];
        return [x+a*w/2,h(a,b),z+b*d/2];
    };
    for(const [a,b] of [[-1,ridge],[ridge,1]])
        aggregateFace(mesh,[point(-1,a),point(1,a),point(1,b),point(-1,b)],[175,165,155]);
    for(const side of [-1,1]){
        for(const [a,b] of [[-1,ridge],[ridge,1]])
            aggregateFace(mesh,[point(side,a,base),point(side,b,base),point(side,b),point(side,a)],[143,135,125]);
        aggregateFace(mesh,[point(-1,side,base),point(1,side,base),point(1,side),point(-1,side)],[172,158,145]);
    }
    // A convex core under both slopes. If all three vertices lie in
    // this inset, the entire triangle is buried in the final static pile.
    const buried=([u,h,v])=>{
        const a=2*(u-x)/w,b=2*(v-z)/d;
        return abs(a)<.997&&abs(b)<.997&&h<height(a,b)-.02&&h>base(a,b)+.02;
    };
    return {mesh,base,height,depth,buried};
}
// Each of the two piers has an outside wall and two returns. Broken courses
// do not align vertically. Window UVs and the banner continue across a split.
function wallBays(p,j,trim,plan,corner){
    const {w,d,x,z,eave}=p;
    const tint=['f8e6d6','f4f3e7','f0caac','dddacd','efd6ae','ded4c5'][(plan*3+corner)%6].match(/../g).map(s=>parseInt(s,16));
    const top=j>=2;
    const axis=top?2:0,sgn=j%2?1:-1;
    const spans=[[axis,sgn,-1],[axis,sgn,1],[2-axis,-1,0],[2-axis,1,0]];
    const [nx,,nz,q]=p.template.planes[0];
    const bays=[];
    const ash=[120,119,117],stone=[218,217,209],clay=[180,152,128];
    for(const [i,[edge,side,split]] of spans.entries()){
        const normal=edge===0?[side,0,0]:[0,0,side];
        const radius=(edge===0?w:d)/2;
        const span=(edge===0?d:w)/2;
        const tangent=edge===0?[0,0,1]:[1,0,0];
        const at=(u,h)=>add(add([x,h,z],mul(normal,radius)),mul(tangent,u*span));
        const u=v=>(v[2-edge]-(edge===0?z:x))/span;
        const mid=v=>u(v)+.45*(v[1]/eave-.45)+.11*sin(j+plan);
        const row=v=>{
            const cut=eave*.5*(1-q-2*nx*(v[0]-x)/w-2*nz*(v[2]-z)/d);
            const t=.49+.309*u(v)*sgn+.09*sin(variation+i*7);
            return v[1]-(top?cut+(eave-cut)*t:cut*t);
        };
        const variation=plan+corner*13+j*3;
        for(const band of [-1,1]){
            const g=primitive([],0);
            const clip=poly=>{
                poly=half(poly,row,band);
                return split&&poly.length?half(poly,mid,split):poly;
            };
            let poly=[at(-1,0),at(1,0),at(1,eave),at(-1,eave)];
            if(side!==(edge===0?-1:1))poly.reverse();
            poly=half(poly,p.seams[0],top?1:-1);
            poly=clip(half(poly,p.seams[1+Number(top)],sgn));
            if(poly.length<3)throw Error('Empty wall bay');
            // Break the facing diagonally through the plaster and arches.
            // Behind the facing, a rough haunch carries deeper courses and
            // split timber. An exposed back should read as rubble in stereo.
            const seed=variation*7.7+side*2.7+band*14+i*11;
            const uv=v=>[((corner+plan)%2+.5+.494*side*u(v)*(edge===0?-1:1))/2,.497-.494*v[1]/p.h];
            const centre=mul(poly.reduce(add),1/poly.length);
            const inward=(v,t)=>add(v,mul(normal,-t));
            const spine=inward(centre,1.19+.44*sin(seed));
            const depth=k=>.96+.29*sin(seed+2.17*k)+.31*cos(k*8.15+seed);
            const inside=poly.map((v,k)=>inward(lerp(v,centre,.06+.075*sin(seed+k)**2),depth(k)));
            // A corner crushed off the face. Keep the intact outline on the
            // first pose using dark aggregate in the missing plaster.
            const chip=poly.reduce((best,v,k)=>abs(row(v))+.4*cos(k+seed)<abs(row(poly[best]))+.4*cos(best+seed)?k:best,0);
            const skin=[];
            for(const [k,v] of poly.entries()){
                const l=(k+1)%poly.length;
                const prev=poly[(k+poly.length-1)%poly.length],next=poly[l];
                const shade=k%2?stone:clay;
                const a=inside[k],b=inside[l],c=lerp(a,b,.38+.13*sin(seed+k));
                const tooth=add(inward(c,.41+.56*cos(seed-k)**2),mul(add(c,mul(spine,-1)),.17));
                // Tilt the mortar and split the silhouette at the impact edge.
                if(k===chip){
                    const left=lerp(v,prev,.32+.30*sin(seed)**2);
                    const right=lerp(v,next,.43+.25*cos(seed)**2);
                    const fractured=lerp(lerp(left,right,.35),v,.39);
                    skin.push(left,fractured,right);
                    const seam=inward(lerp(fractured,v,.65),.23);
                    aggregateFace(g,[left,v,seam,fractured],stone);
                    aggregateFace(g,[v,right,fractured,seam],clay);
                }else skin.push(v);
                aggregateFace(g,[v,a,b,next],shade);
                // Stagger broken courses close to the open shear plane.
                // Keep the outside UV seam flush until the two walls part.
                if(abs(p.seams[0](v))<.0001&&abs(p.seams[0](next))<.0001){
                    const count=min(4,Math.floor(abs(u(v)-u(next))*span/1.76));
                    for(let n=0;n<count;n++){
                        const t=(n+.5)/count;
                        const onEdge=h=>inward(lerp(v,next,t+h/count),.14);
                        const tip=add(onEdge(.16*sin(n+seed)),[0,(top?-1:1)*(.18+.64*cos(n*4.4+seed)**2),0]);
                        const rear=inward(lerp(v,next,t),.79);
                        const l=onEdge(-.45),r=onEdge(.43);
                        aggregateFace(g,[l,tip,r],[ash,n%3?stone:clay,ash]);
                        aggregateFace(g,[l,rear,tip],shade);
                        aggregateFace(g,[tip,rear,r],ash);
                    }
                }
                aggregateFace(g,[a,spine,tooth],[ash,clay,stone]);
                aggregateFace(g,[tooth,spine,b],[stone,shade,ash]);
                aggregateFace(g,[a,tooth,b],[ash,stone,ash]);
                // Detached street bays expose a core of broken brickwork.
                // Ridge vertices break the long straight profile of a slice.
                if(j===(z>0?3:2)&&band<0&&side===Math.sign(edge===0?x:z)){
                    const start=lerp(a,tooth,.28),end=lerp(b,tooth,.25);
                    const l=lerp(spine,tooth,.56);
                    const peak=inward(lerp(start,l,.57),.47+.3*cos(seed+k)**2);
                    const lip=inward(lerp(end,l,.35),.29+.48*sin(seed-k)**2);
                    const h=lerp(l,spine,.45);
                    aggregateFace(g,[start,tooth,peak],[ash,clay,stone]);
                    aggregateFace(g,[tooth,end,lip,peak],[clay,ash,stone,stone]);
                    aggregateFace(g,[peak,lip,h],[stone,clay,ash]);
                    aggregateFace(g,[start,peak,h],clay);
                    aggregateFace(g,[end,h,lip],shade);
                }
            }
            const color=(v,f)=>tint.map(c=>c*(.66+.34*v[1]/p.h)*f);
            for(const [k,v] of skin.entries()){
                const next=skin[(k+1)%skin.length];
                const pts=[v,next,centre];
                const edgeShade=a=>poly.includes(a)?.94:.59;
                face(g,pts,[color(v,edgeShade(v)),color(next,edgeShade(next)),color(centre,1)],pts.map(uv),normal);
            }
            // A splintered joist crosses the inside of a broken return.
            // It moves with the wall, so the final pile needs no extra draw.
            if(top&&i<2){
                const ends=poly.map(v=>inward(v,1.5));
                const a=lerp(ends[0],ends.at(-1),.31),b=lerp(ends[1],ends[2],.54);
                const tip=lerp(a,b,1.12);
                const up=[0,.47,0];
                const W=[83,52,35];
                face(g,[a,tip,add(tip,up),add(a,up)],W,uvStone);
                face(g,[add(a,up),add(tip,up),inward(add(tip,up),.33),inward(add(a,up),.33)],[145,97,54],uvStone);
                face(g,[inward(a,.33),inward(tip,.33),inward(add(tip,up),.33),inward(add(a,up),.33)],W,uvStone);
            }
            triangles(trim,t=>{
                const gap=t.map(v=>side*(v[edge]-(edge===0?x:z))-radius);
                if(min(...gap)<-.001||max(...gap)>.82)return;
                emit(g,clip(t));
            });
            bays.push({g,normal,band});
        }
    }
    return bays;
}
// Separate each slope at its ridge and across the rafters. The chimney or
// tower has its own hinge and can topple independently of the tiled panels.
function rafters(p,j,src){
    const {x,z,w,d,axis,h,rise}=p;
    const along=v=>v[axis]-(axis===0?x:z),across=v=>v[2-axis]-(axis===0?z:x);
    const sign=j%2?1:-1;
    const span=(axis===0?w:d)/2;
    const mid=.5*(p.cut+sign*span);
    const sets=Array.from({length:islands},()=>({g:primitive([],0)}));
    triangles(src,t=>{
        const tower=!rise&&!p.terrace&&t.every(v=>v[1]>=h-.001)&&t.some(v=>v[1]>h+.01);
        const chimney=rise&&t.every(v=>v[1]>=h+.54*rise)&&t.some(v=>v[1]>h+rise+.2||
            (abs(v[0]-x-.19*w)<.7&&abs(v[2]-z+.19*d)<.7));
        if(tower||chimney){
            emit(sets[4].g,t);return;
        }
        // Opposite tile planes meet at the ridge. Split the fascia with
        // the corresponding tiles and give the cut edges real thickness.
        for(const a of [-1,1]){
            const poly=half(t,v=>along(v)-mid+.083*across(v),a);
            if(poly.length<3)continue;
            for(const b of [-1,1]){
                const front=half(poly,across,b);
                if(front.length<3)continue;
                const k=(a>0?2:0)+(b>0?1:0);
                // Diagonal fractures across the two outer slopes. Keep
                // windows of the tower and its finial together on impact.
                const diagonal=v=>along(v)-mid+(a===b?.68:-.52)*across(v)-a*span*.42;
                for(const wing of k===3?[-1]:[-1,1]){
                const panel=k===3?front:half(front,diagonal,wing);
                if(panel.length<3)continue;
                const g=sets[wing===1?5+k:k].g;
                emit(g,panel);
                if(abs(t[0][4])<.56||t.some(v=>v[1]<h-.001))continue;
                const top=panel.map(v=>v.slice(0,3));
                const bottom=top.map(v=>[v[0],v[1]-.54,v[2]]);
                aggregateFace(g,bottom.toReversed(),[89,66,50]);
                for(let k=0;k<top.length;k++){
                    const l=(k+1)%top.length;
                    if(abs(abs(across(top[k]))-(axis===0?d:w)*.5)<.2&&abs(abs(across(top[l]))-(axis===0?d:w)*.5)<.2||
                       abs(diagonal(top[k]))<.001&&abs(diagonal(top[l]))<.001||
                       abs(across(top[k]))<.001&&abs(across(top[l]))<.001||
                       abs(along(top[k])-mid+.083*across(top[k]))<.001&&abs(along(top[l])-mid+.083*across(top[l]))<.001)
                       face(g,[top[k],top[l],bottom[l],bottom[k]],[111,70,43],uvStone);
                }
                }
            }
        }
    });
    for(const [k,{g}] of sets.entries()){
        if(!g.indices.length||k===4)continue;
        // A batten and a supporting rafter under each surviving tile course.
        // Select the longest sloping edge instead of the triangle diagonal.
        let beam,length=0;
        triangles(g,t=>{
            if(t[0][4]<.55)return;
            for(let i=0;i<3;i++){
                const v=t[i],u=t[(i+1)%3];
                const l=abs(across(u)-across(v))-.48*abs(along(u)-along(v));
                if(l>length){length=l;beam=[v.slice(0,3),u.slice(0,3)];}
            }
        });
        if(length<1.6)continue;
        const [lo,hi]=beam;
        const at=(v,t,d)=>add(v,axis===0?[t,-d,0]:[0,-d,t]);
        const end=(t,d)=>at(add(hi,mul(add(hi,mul(lo,-1)),.047)),t,d);
        const timber=[91,59,39];
        for(const t of [-.21,.21])
            face(g,[at(lo,t,.42),end(t,.42),end(t,1.04),at(lo,t,1.04)],timber,uvStone);
        face(g,[end(.21,1.04),at(lo,.21,1.04),at(lo,-.21,1.04),end(-.21,1.04)],[132,85,49],uvStone);
        face(g,[end(.21,.42),end(-.21,.42),end(-.21,1.04),end(.21,1.04)],[159,110,66],uvStone);
    }
    return sets;
}
// Lay each bay onto the rubble in its own sector. Tilt the separated tiles
// toward the broken ridge. The most exposed edge bears against the pile.
function land(p,bed,bay,j,id,seed){
    const {w,d,x,z}=p,{pivot,normal,band,g}=bay;
    const a=seed*3.47+id*7.55+j*4.77;
    const roof=j>=4;
    const tall=roof&&id===4;
    const dx=pivot[0]-x,dz=pivot[2]-z;
    const across=(p.axis===0?[0,0,1]:[1,0,0]);
    const axis=cross([0,1,0],normal??across);
    const top=band===1;
    // These two street-facing panels leave the footprint. Both can stay
    // where they land even if a later blow removes the standing ground floor.
    const facing=j===(z>0?3:2);
    if(facing&&(id===(x>0?6:4)||id===(x>0?2:0))){
        // Fall out from the sill. The weathered plaster strikes the
        // street first, exposing the fractured backing and timber.
        const tilt=normal[0]!==0?1.65+.10*sin(a):1.46+.15*sin(a);
        const rotation=yaw(angle(axis,tilt),.42*cos(a));
        const loc=[x+dx,0,z+dz];
        let low=0,inner=0;
        for(let i=0;i<g.position.length;i+=3){
            const [u,v,t]=turn(g.position.slice(i,i+3),rotation);
            low=min(low,v);
            inner=min(inner,u*normal[0]+t*normal[2]);
        }
        const translation=add(loc,mul(normal,.07-inner));
        translation[1]=-low-.57;
        return {translation,rotation};
    }
    // Keep an occasional ragged pier standing at the perimeter. The
    // inward-turned panels pack into the heap under the broken roof.
    const pier=j<2&&!top&&(id+j+seed)%3===0;
    const reverse=sin(a*1.81+seed)>-.52;
    const topple=pier?-.28+.15*sin(a):
        reverse?1.43+.58*sin(a):-(top?.69:.56)-.33*sin(a);
    const tip=tall?1.47+.12*sin(a):.94*sin(a*1.43)+.31*(id%2?1:-1);
    const cant=roof&&!tall?.67*sin(seed*4+id*9.34+j):.31*sin(a*4.2);
    const rotation=yaw(angle(axis,roof?tip:topple),.46*cos(a)+.33*sin(id+j));
    // Roll about the second horizontal axis. A single-axis crease makes
    // the two rows of eaves land like an unbroken folding lid.
    const roll=angle(normal??across,cant);
    const rot=compose(roll,rotation);
    const radius=roof?(tall?.45:.56+.19*sin(a)):pier?.95:top?.50:.70;
    const tx=dx*radius+.79*sin(a*.6),tz=dz*radius+.91*cos(a*.8);
    let y=-Infinity;
    for(let i=0;i<g.position.length;i+=3){
        const [u,v,t]=turn(g.position.slice(i,i+3),rot);
        const b=max(-1,min(1,2*(tx+u)/w)),c=max(-1,min(1,2*(tz+t)/d));
        // Some faces are buried under broken courses. The outside edge
        // never drops below the street or the surviving sloping deck.
        const level=bed.height(b,c);
        const sink=roof?1.61+1.24*sin(a):((j<2?.91:.50)+(top?0:.18))*bed.depth;
        const contact=max(bed.base(b,c)-.31,level-sink);
        // Frayed masonry, the thin joist ends and broken chimneys can
        // penetrate loose fill. Only the broad face carries the weight.
        y=max(y,contact-max(v,roof?(tall?-2.25:-1.32):-1.9));
    }
    const lift=roof?.04+.14*(.5+.5*sin(a)):0;
    return {translation:[x+tx,y+lift,z+tz],rotation:rot};
}
// Do this only for resting pieces. Preserve index order and all hard seams
// at the exposed boundary. Never touch either of the collision quads.
function deposit(bed,mesh,pose){
    const g=primitive([],0);
    append(g,mesh,pose);
    const inside=Array.from({length:g.position.length/3},(_,k)=>bed.buried(g.position.slice(k*3,k*3+3)));
    const kept=[];
    for(let i=0;i<g.indices.length;i+=3){
        const a=g.indices[i],b=g.indices[i+1],c=g.indices[i+2];
        if(!inside[a]||!inside[b]||!inside[c])kept.push(a,b,c);
    }
    const remap=new Map();
    const out=bed.mesh;
    for(const i of kept){
        if(!remap.has(i)){
            remap.set(i,out.position.length/3);
            for(const [key,n] of [['position',3],['normal',3],['uv',2],['color',3]])
                out[key].push(...g[key].slice(n*i,n*(i+1)));
        }
        out.indices.push(remap.get(i));
    }
}
function fractureRig(p,plan,i,nodes,skins,keys){
    const ground=bed(p,false,plan+i),deck=bed(p,true,plan+i);
    for(const [j,g] of p.parts.entries()){
        const node=nodes[9+6*i+j];
        node.skin=j;
        const bays=j<4?wallBays(p,j,p.trim[j],plan,i):rafters(p,j,g);
        Object.assign(g,primitive([],0),{joints:[]});
        for(const [k,bay] of bays.entries()){
            const m=bay.g;
            if(!m.indices.length)continue;
            bay.pivot=centre(m);
            append(g,m);
            for(let v=0;v<m.position.length/3;v++)g.joints.push(k);
            const start={translation:bay.pivot,rotation:[0,0,0,1]};
            const low=land(p,ground,bay,j,k,plan+i);
            const high=j<2?start:land(p,deck,bay,j,k,plan+i);
            keys.push({node:skins[j].joints[k],poses:[start,low,high]});
            deposit(ground,m,low);
            if(j>=2)deposit(deck,m,high);
        }
    }
}
function ruins(g,{x,z,w,d},seed){
    const rand=()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};
    function rock(cx,cz,l,b,h,y,a,color,tile=false){
        const c=cos(a),s=sin(a);
        const point=(i,j,t)=>[cx+i*l*c+j*b*s,t,cz+j*b*c-i*l*s];
        const pts=[[-.50,.5],[.50,.5],[.5,-.5],[-.50,-.5]];
        const bottom=pts.map(([i,j])=>point(i,j,-.11));
        const top=pts.map(([i,j])=>point(i*(.73+.24*rand()),j*(.72+.24*rand()),y+h*(.6+.6*rand())));
        for(let i=0;i<4;i++){const j=(i+1)%4;aggregateFace(g,[bottom[i],bottom[j],top[j],top[i]],color);}
        if(tile)face(g,top,color,[[.01,.92],[.49,.92],[.49,.54],[.01,.54]]);
        else aggregateFace(g,top,color);
    }
    const stone=[212,207,199],clay=[162,77,49],wood=[73,53,43];
    // Keep a low broken sill and a wedge of brickwork below the rafters.
    // These are static, with no inside faces from the moving sections.
    for(const side of [-1,1]){
        rock(x+.31*w*side,z+.34*d*side,.36*w,.105*d,1.48,0,.03*side,stone);
        rock(x+.43*w*side,z+.24*d*side,.093*w,.29*d,1.12,0,-.08*side,stone);
    }
    // Most of the old infill would be hidden under the new folded roof.
    // Keep only exposed outliers on the broken perimeter.
    for(let i=0;i<15;i++){
        const a=i*2.4001,r=.47+.055*rand();
        rock(x+w*r*cos(a),z+d*r*sin(a),w*(.115+.19*rand()),d*(.08+.1*rand()),
            .45+rand()*1.23,0,a,i%4===0?clay:i%3===0?wood:stone,i%4===0);
    }
    for(let i=0;i<18;i++){
        const a=i*2.4001,r=.43+.11*rand();
        const cx=x+w*r*cos(a),cz=z+d*r*sin(a),h=.39+rand()*.84;
        const verts=[[cx-.64,0,cz-.41],[cx,0,cz+.62],[cx+.56,0,cz-.35],[cx+.23,h,cz]];
        for(let j=0;j<3;j++)face(g,[verts[j],verts[(j+1)%3],verts[3]],
            i%3===0?clay:[165,139,112],[[.51,.99],[.71,.99],[.61,.91]]);
    }

}
// Clip the original artwork, including the trim and banners. Interpolate the
// existing linear colours and UVs at each new edge, preserving the atlas.
function half(poly,distance,sign){
    const out=[];
    let a=poly.at(-1),da=distance(a)*sign;
    for(const b of poly){
        const db=distance(b)*sign;
        if((da<0)!==(db<0)){
            const t=da/(da-db);
            if(t>0&&t<1)out.push(a.map((x,i)=>x+t*(b[i]-x)));
        }
        if(db>=0)out.push(b);
        a=b;da=db;
    }
    return out;
}
function emit(mesh,poly){
    if(poly.length<3)return;
    const base=mesh.position.length/3;
    for(const v of poly){
        mesh.position.push(...v.slice(0,3));
        mesh.normal.push(...v.slice(3,6));
        mesh.uv.push(...v.slice(6,8));
        mesh.color.push(...v.slice(8));
    }
    for(let j=2;j<poly.length;j++)mesh.indices.push(base,base+j-1,base+j);
}
function artwork(p,poly){
    if(poly.every(v=>v[1]>=p.eave-.0001)){
        // Match the pitched tiles and their gables to the fascia's outer
        // edge exactly, including where the split crosses the eaves.
        if(p.rise)for(const v of poly){
            for(const axis of [0,2]){
                const mid=axis===0?p.x:p.z,r=(axis===0?p.w:p.d)/2+.14;
                if(abs(abs(v[axis]-mid)-r)<.00001)v[axis]+=.005*Math.sign(v[axis]-mid);
            }
        }
        for(let i=0;i<2;i++)emit(p.parts[4+i],half(poly,p.roofPlane,i*2-1));
        return;
    }
    // The four original wall quads are replaced by the sliced solid.
    if(poly.some(v=>v[1]===0)&&poly.some(v=>v[1]===p.h))return;
    for(let i=0;i<2;i++){
        const floor=half(poly,p.seams[0],i*2-1);
        if(floor.length<3)continue;
        for(let j=0;j<2;j++)emit(p.parts[2*i+j],half(floor,p.seams[i+1],2*j-1));
    }
}
function masonry(p,plan,i){
    const {x,z,w,d,eave,parts,template}=p;
    const tint=['f8e6d6','f4f3e7','f0caac','dddacd','efd6ae','ded4c5'][(plan*3+i)%6].match(/../g).map(s=>parseInt(s,16));
    const at=([a,b,c])=>[x+a*w/2,(b+1)*eave/2,z+c*d/2];
    for(const [j,triangles] of template.pieces.entries()){
        const mesh=parts[j];
        for(const tri of triangles){
            const edge=[0,2].find(k=>abs(tri[0][k])>.9999&&tri.every(v=>abs(v[k]-tri[0][k])<.0001));
            if(edge!==undefined){
                const uv=tri.map(([a,b,c])=>[((i+plan)%2+.5+.494*(edge===0?-a*c:c*a))/2,(.5-.494*b*eave/p.h-.494*(eave/p.h-1))/2]);
                const pts=tri.map(at);
                face(mesh,pts,pts.map(v=>tint.map(c=>c*(.66+.34*v[1]/p.h))),uv);
                continue;
            }
            if(tri.every(v=>abs(p.seams[0](at(v)))<.0001))
                face(mesh,tri.map(at),[130,95,67],tri.map(([a,,c])=>[.75+.239*a,.874+.115*c]));
        }
    }
}
export function fractureBlock(name,g,shapes,plan){
    const houses=shapes.filter(b=>b.y===0);
    if(houses.length!==4)throw Error('Expected four independent house footprints');
    const groups=[g],nodes=[{mesh:0,name}],scenes=[{nodes:[0]}];
    function part(label){
        nodes.push({mesh:groups.length,name:label});
        return primitive(groups,0);
    }
    const plots=houses.map((house,i)=>{
        const whole=part('house-'+i),ruin=part('ruins-'+i);

        const {x,z,w,d,h}=house,eave=h-.36;
        const template=plans[(i+plan)%plans.length];
        const seams=template.planes.map(([a,b,c,q])=>([u,y,v])=>a*(u-x)*2/w+b*(2*y/eave-1)+c*(v-z)*2/d+q);
        const roofTint=['b95136','c35c3c','a34b38','974637','718782','6a7779','bd6746'][(plan*3+i*2)%7].match(/../g).map(s=>parseInt(s,16));
        const roof=shapes.find(s=>s.x===x&&s.z===z&&s.y===h);
        const rise=roof?.planes.length===2?roof.h:0;
        const axis=(i+plan)%2===0?0:2;
        const cut=roof&&!rise?-4.1:(axis===0?-1.07:1.07);
        const terrace=!roof;
        const roofPlane=terrace?seams[2]:v=>v[axis]-(axis===0?x:z)-cut;
        return {...house,whole,ruin,roofTint,template,seams,axis,rise,cut,eave,roofPlane,terrace};
    });
    for(const [i,p] of plots.entries()){
        p.parts=['lower-west','lower-east','upper-north','upper-south','ridge-a','ridge-b'].map(s=>part(s+'-'+i));
    }
    for(const [i,p] of plots.entries())p.stump=part('severed-'+i);
    for(const [i,p] of plots.entries())p.support=part('standing-'+i);
    for(const [i,p] of plots.entries()){
        p.scars=part('foundation-'+i);
        // Clearance after a second hit. Also used below a falling ground floor.
        for(let j=0;j<9;j++){
            const a=j*2.399+i,x=p.x+p.w*.41*sin(a),z=p.z+p.d*.41*cos(a);
            const pts=[[x-.83,.012,z-.57],[x+.58,.012,z-.39],[x,.012,z+.72],[x+.11,.13+.21*sin(a)**2,z]];
            for(let k=0;k<3;k++)face(p.scars,[pts[k],pts[(k+1)%3],pts[3]],[123,96,75],uvStone);
        }
    }
    // Each digit picks a single shared mesh. No per-block combinations are baked.
    const masks=5**4;
    for(let code=1;code<masks;code++)scenes.push({nodes:plots.map((p,i)=>{
        const state=Math.floor(code/5**i)%5;
        return [1+2*i,2+2*i,33+i,37+i,41+i][state];
    })});
    for(const [from,to] of [[0,6],[2,6],[0,2]])for(const [i,p] of plots.entries())
        scenes.push({nodes:p.parts.map((_,j)=>9+6*i+j).slice(from,to)});
    // Only one plot per active rig. Reuse its short palette across all four
    // corners, including the two partial collapses. No skin on static meshes.
    const skeleton=nodes.push({name:'masonry',children:[]})-1;
    const skins=Array.from({length:6},(_,j)=>{
        const joints=Array.from({length:islands},(_,k)=>nodes.push({name:'bay-'+j+'-'+k})-1);
        nodes[skeleton].children.push(...joints);
        return {skeleton,joints};
    });
    const keys=plots.map(()=>[]);
    for(const scene of scenes.slice(masks))scene.nodes.push(skeleton);
    for(let t=0;t<g.indices.length;t+=3){
        const ids=g.indices.slice(t,t+3);
        const poly=ids.map(id=>[...g.position.slice(3*id,3*id+3),...g.normal.slice(3*id,3*id+3),
            ...g.uv.slice(2*id,2*id+2),...g.color.slice(3*id,3*id+3)]);
        const i=Number(poly[0][0]>0)+2*Number(poly[0][2]>0);
        copyTriangle(plots[i].whole,g,ids);
        artwork(plots[i],poly);
    }
    for(const [i,p] of plots.entries()){
        p.trim=p.parts.slice(0,4).map(g=>structuredClone(g));
        masonry(p,plan,i);

        // The surviving shell has a single exterior cap. No internal seam
        // between its supported bays, and no open rooms or hidden floors.
        for(const mesh of p.parts.slice(0,2)){
            for(let t=0;t<mesh.indices.length;t+=3){
                const ids=mesh.indices.slice(t,t+3);
                const pts=ids.map(id=>mesh.position.slice(3*id,3*id+3));
                if(pts.every(v=>abs(p.seams[1](v))<.0001))continue;
                copyTriangle(p.support,mesh,ids);
            }
        }
        // Pose selection keeps both variants in the same one-draw budget.
        fractureRig(p,plan,i,nodes,skins,keys[i]);
        ruins(p.ruin,p,177+plan*53+i*911);
        const start=p.stump.position.length/3;
        for(const key of ['position','normal','uv','color'])p.stump[key].push(...p.support[key]);
        p.stump.indices.push(...p.support.indices.map(n=>n+start));
        // Loose mortar under the two fallen bays.
        const side=Math.sign(p.x);
        const fallen=(u,y,v)=>[p.x+side*(p.w/2+v),y,p.z+u*side];
        // Chips lie against the breached face instead of spanning the lane.
        // A grapple follows the two baked slopes on top of the deck.
        for(let j=0;j<19;j++){
            const t=j*2.399+i,v=.75+2.1*(1+sin(t)),u=cos(t)*(.43*p.d)*(1-j%3*.14);
            const size=.58+1.10*(.5+.5*cos(t*4.77));
            const tint=j%4===0?[185,118,85]:j%3===0?[146,139,128]:[215,209,196];
            const base=[[u-size,0,v-.41],[u+.21,-.05,v+size],[u+size,-.03,v-.29],[u,-.03,v-.76]];
            const a=fallen(u-size*.24,size*(.58+.47*abs(sin(t*3))),v-.2);
            const b=fallen(u+size*.63,size*.61,v+.04);
            const q=base.map(e=>fallen(...e));
            aggregateFace(p.stump,[q[0],q[1],a],tint);
            aggregateFace(p.stump,[a,q[1],q[2],b],tint);
            aggregateFace(p.stump,[b,q[2],q[3]],tint);
            aggregateFace(p.stump,[b,q[3],q[0],a],tint);
        }
        // Expose a ragged dark course immediately beneath the deck.
        const [nx,,nz,q]=p.template.planes[0];
        for(let k=0;k<4;k++){
            const ex=cos(k*Math.PI/2),ez=sin(k*Math.PI/2);
            const wall=(t,drop)=>{
                const a=ex-ez*t,b=ez+ex*t;
                return [p.x+a*(p.w/2+.033),.5*p.eave*(1-q-a*nx-b*nz)-drop,p.z+b*(p.d/2+.033)];
            };
            const depth=j=>.13+.78*abs(sin(j*6.92+k*3.93+i));
            for(let j=0;j<11;j++){
                const a=j*2/11-1,b=(j+1)*2/11-1;
                const left=wall(a,0),right=wall(b,0),lo=wall(a,depth(j)),hi=wall(b,depth(j+1));
                const tint=j%3?[146,135,121]:[197,184,167];
                aggregateFace(p.stump,[left,right,hi,lo],tint);
                // Lime and footings jut out at the broken lip of the deck.
                const t=(a+b)*.5;
                const tip=add(wall(t,-depth(j+1)*.86),[ex*.35,0,ez*.35]);
                const heel=add(wall(t,-.12),[-ex*1.22,0,-ez*1.22]);
                aggregateFace(p.stump,[lo,hi,tip],[[72,67,61],[91,82,74],tint]);
                aggregateFace(p.stump,[left,tip,heel],tint);
                aggregateFace(p.stump,[tip,right,heel],tint);
            }
        }
        if(p.terrace)nodes[9+6*i+4].name='terrace-'+i;
    }
    for(const p of plots)for(const mesh of [p.ruin,p.support,p.stump,...p.parts])mesh.packedColor=true;
    writeGlb(name,groups,[lit(0,.84)],['city-guilds.png'],{nodes,scenes,skins,keys});
}
