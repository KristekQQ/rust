// Greyhaven. Static, opaque art for the Mukade district. Use the same house
// plans as the belfry game, including its sloped roof and chimney hulls.
import {readFileSync,writeFileSync} from 'node:fs';
import {PNG} from 'pngjs';
import {fractureBlock} from './city-fracture.mjs';
import {block} from '../thalassa/city.mjs';
import {face,primitive,lit,unlit,writeGlb} from './stage-geometry.mjs';
const {min,max,sin,cos,abs,hypot,floor,PI,exp,atan2}=Math, TAU=2*PI;
const local=name=>new URL(name,import.meta.url);
const fract=n=>n-floor(n),clamp=x=>max(0,min(1,x)),lerp=(a,b,t)=>a+(b-a)*t;
const blend=(a,b,t)=>a.map((v,i)=>lerp(v,b[i],clamp(t)));
const shade=(a,t)=>a.map(v=>max(0,min(255,v*t)));
function hash(i,j){
    let a=Math.imul(i+1423,0x21f0aaad)^Math.imul(j+131,0x735a2d97);
    a=Math.imul(a^a>>>15,0x2c1b3c6d);
    return ((a^a>>>12)>>>0)/4294967296;
}
function noise(x,y){
    const i=floor(x),j=floor(y);
    let s=x-i,t=y-j;
    s*=s*(3-2*s);t*=t*(3-2*t);
    return lerp(lerp(hash(i,j),hash(i+1,j),s),lerp(hash(i,j+1),hash(i+1,j+1),s),t);
}
const white=[255,255,255],cream=[241,210,159],ochre=[221,155,66],ink=[36,42,49];
const V=[[0,1],[1,1],[1,0],[0,0]];
function arms(x,y){
    // Gilt north star inside two broken compass rings.
    const r=hypot(x,y),a=atan2(y,x);
    return r<.19+.57*Math.pow(abs(cos(a*4)),10)||abs(r-.55)<.034||
        (abs(r-.78)<.018&&cos(a*8)<.4);
}
// One quarter of the bottom-right atlas quadrant is loose brick, lime
// and fractured limestone. Bake occlusion and light-catching chipped edges
// here so even the moving rubble uses the same opaque draw as the plaster.
function aggregate(x,y){
    const u=x/29+.28*noise(x/9,y/11)+.09*noise(x/3,y/4);
    const v=y/22+.29*noise(x/12,y/10)+.1*noise(x/3,y/3);
    let d1=9,d2=9,rock=0,bevel=0;
    for(let i=floor(u)-1;i<=floor(u)+1;i++)for(let j=floor(v)-1;j<=floor(v)+1;j++){
        const a=u-i-.09-.82*hash(i+63,j),b=v-j-.09-.82*hash(i,j+30);
        const d=hypot(a,b)+.16*max(abs(a),abs(b));
        if(d<d1){
            d2=d1;d1=d;rock=hash(i+3,j+11);bevel=-b-.55*a;
        }else d2=min(d,d2);
    }
    const edge=d2-d1,grit=noise(x*.45,y*.38);
    const dust=hash(x,y)*.17+.28*grit+.18*noise(x/7,y/6);
    const pigment=rock<.16?[177,113,80]:rock<.56?[140,131,119]:[205,192,169];
    const light=edge<.054?.12:edge<.16?.51+bevel*.87:.5+.33*bevel;
    return shade(pigment,(light+dust)*(.68+.59*noise(x/31,y/22)));
}
function houses(tex){
    const src=PNG.sync.read(readFileSync(local('../thalassa/city-masonry.png')));
    const atlas=tex(1024,1024,(u,v,x,y)=>{
        const i=(x+y*1024)*4, grain=hash(x,y)-.5;
        let c=[src.data[i],src.data[i+1],src.data[i+2]];
        const a=fract(u*2),b=fract(v*2),s=fract(a*5),t=fract(b*5);
        const age=.84+.15*noise(a*17,b*8)+.065*noise(a*99,b*71)+.035*grain;
        if(y<512){
            // Recesses, iron corner ties, weather streaks, lintel shade.
            const d=abs(s-.5),k=floor(5*a),l=floor(5*b),r=hash(k+(x<512?8:0),l);
            if(l<4&&d<.16&&t>.265+.12*(d/.17)**2&&t<.788&&c[0]<160){
                const panes=d>.016&&abs(t-.51)>.019;
                if(panes)c=r>.88?[244,161+50*(1-t),80]:blend([115,141,154],[28,37,48],(t-.29)*2.1);
                if(d<.148&&t>.54&&r<.28)c=shade(c,.62);
            }
            if(l===4&&d<.325&&k!==2&&t>.28+.94*d*d&&t<.957){
                c=blend([53,38,33],[156,82,42],.55*noise(s*15,t*2));
                if(fract(s*14)<.087||abs(t-.43)<.033||abs(t-.82)<.034)c=ink;
            }
            if(x>=512&&min(a,1-a)<.026+.015*(floor(b*26)%2))c=shade([192,165,129],fract(b*26)<.08?.62:.99);
            if(l<4&&t>.86&&d<.28)c=shade(c,.68+2.18*(t-.86));
            if(l<4&&r>.62&&d>.41&&abs(t-.13)<.024)c=[48,38,33];
            const damp=.58+.42*clamp((1-b)*7);
            return shade(c,age*damp*(.76+.24*clamp(b*8))*(.86+.14*clamp(10*min(a,1-a))));
        }
        if(x<512){
            const row=floor(b*28),xx=a*37+.5*(row%2),f=fract(xx),w=fract(b*28);
            const groove=(w+.125*(2*f-1)**2);
            return shade([250,229,199],(.66+.26*hash(floor(xx),row)+.12*sin(f*TAU))*
                (groove<.10||f<.047?.51:groove>.95?1.14:1)*age);
        }
        if(y<768){
            // Keep the square banner on the left and cut stone on the right.
            if(x>=768)return aggregate(x-768,y-512);
            const dx=(a*2-.5)*2,dy=(b-.25)*6;
            if(arms(dx,dy)||abs(abs(dx)-.835)<.032||abs(abs(dy)-1.31)<.05)return cream;
            return shade([115,155,179],.68+.21*cos(dx*8+.22*sin(dy*5))+.06*grain);
        }
        return shade(c,age);
    });
    writeFileSync(local('city-guilds.png'),atlas);
    for(let i=0;i<5;i++){
        const name='city-house-'+i,groups=[],g=primitive(groups,0),shapes=[];
        // The block generator writes UVs after emitting each face.
        const adapter={
            group:()=>({positions:g.position,uv:g.uv}),shapes,
            solid:(x,y,z,w,h,d)=>shapes.push({x,y,z,w,h,d,planes:[]}),
            face:(hex,...pts)=>{
                const c=hex.match(/../g).map(d=>parseInt(d,16));
                const colors=pts.map(([,y])=>shade(c,y<.01?.66:1));
                face(g,pts,colors);
            }
        };
        block(adapter,i,name);
        for(let j=0;j<g.uv.length;j+=2)if(g.uv[j]>.5&&g.uv[j+1]>.5)
            g.uv[j+1]=.755+(g.uv[j+1]-.5)*.48;
        const masonry=[[.51,.99],[.99,.99],[.99,.76],[.51,.76]];
        const cloth=[[.504,.746],[.746,.746],[.746,.504],[.504,.504]];
        // Mouldings and awning edges sit against the existing house volume.
        // Overhangs are shallow so contact with the solid wall stays legible.
        for(const {x,y,z,w,h,d} of shapes.filter(b=>b.y===0)){
            for(const axis of [0,1]){
                const sign=Math.sign(axis?x:z),l=axis?d:w;
                const p=(u,v,o)=>axis?[x+sign*(w/2+o),v,z-sign*u]:[x+sign*u,v,z+sign*(d/2+o)];
                const strip=(a,b,y0,y1,o0,o1,color,uv=masonry)=>
                    face(g,[p(a,y0,o0),p(b,y0,o0),p(b,y1,o1),p(a,y1,o1)],color,uv);
                strip(-l*.5,l*.5,h-.66,h-.25,.02,.28,[123,86,62]);
                strip(-l*.5,l*.5,h*.20,h*.20+.19,.14,.02,cream);
                const fabric=(i+axis+(x<0?1:0))%2?[154,61,40]:[38,105,107];
                const top=h*.188;
                for(let j=-2;j<=2;j++){
                    const tint=j%2?cream:fabric;
                    strip(j*.91-.455,j*.91+.455,top-.58,top,.68,.01,tint);
                }
                strip(-2.28,2.28,top-.81,top-.58,.68,.68,shade(fabric,.85));
                if((x*z>0)===!!axis){
                    const a=l*.347;
                    strip(a-.93,a+.93,h*.39,h*.79,.09,.09,white,cloth);
                    strip(a-1.11,a+1.11,h*.79,h*.79+.14,.12,.12,ochre);
                }
            }
        }
        fractureBlock(name,g,shapes,i);
    }
}

// Single continuous surface. A tiled pavement supplies the small detail at
// eye level. Vertex colours darken the curb and the foot of every building.
function streets(tex,dx,dz){
    const tiles=tex(512,512,(u,v,x,y)=>{
        const row=v*29+.043*sin(u*TAU*7)+.031*sin(v*TAU*31+cos(u*TAU*13));
        const col=u*16+.5*(floor(row)%2)+.066*cos(row*3.4)+.04*sin(v*TAU*13+2*cos(u*TAU*9));
        const a=fract(col),b=fract(row),r=hash(floor(col)%16,floor(row));
        const seam=min(min(a,1-a)*1.8,b,1-b)-.045*Math.pow(abs(a-.5)*2,6);
        const grain=hash(x,y)-.5,relief=noise(x*.062,y*.062);
        let c=blend([155,142,128],[244,231,207],r);
        if(r>.63&&r<.79)c=[185,188,183];
        const shadeEdge=lerp(.42,1,clamp((seam-.017+grain*.05)*10));
        return shade(c,shadeEdge*(.86+.25*relief+.125*grain+
            (b>.855||a>.922?.12:0))*(.91+.1*noise(x*.21,y*.21)));
    });
    const groups=[],g=primitive(groups,0);
    const uv=([x,,z])=>[x/2.95,z/2.95];
    const section=(points,c)=>face(g,points,c,points.map(uv));
    // One monotone lattice covers all 64 blocks. Detailed ruts use extra
    // samples only on the two main avenues. Neighbours share edge vertices.
    const axis=(pitch,r)=>{
        const half=[[0,1.025],[.71,1],[.86,.75],[1.04,.98],[r-.46,.91],[r-.24,.54],[r-.14,1.19],[r,.94],[r+.74,.49]];
        for(let i=1;i<=4;i++){
            const mid=i*pitch;
            half.push([mid-r-.74,.49],[mid-r,.995],[mid,1.025]);
            if(i<4)half.push([mid+r,.995],[mid+r+.74,.49]);
        }
        const all=[...half.slice(1).reverse().map(([x,t])=>[-x,t]),...half];
        if(all.some(([x],i)=>i&&x<=all[i-1][0])||all[0][0]!==-pitch*4||all.at(-1)[0]!==pitch*4)
            throw Error('Street lattice must span the entire floor without overlaps');
        return all;
    };
    const X=axis(dx,4.35),Z=axis(dz,4.18);
    for(const [x,a] of X)for(const [z,b] of Z){
        const p=[x,0,z];
        const ex=abs(x-Math.round(x/dx)*dx),ez=abs(z-Math.round(z/dz)*dz);
        const t=ex<1.3&&ez<1.3?1.02:ex<3.8&&ez>=1.3?a:ez<3.8&&ex>=1.3?b:
            Math.min(a,b)+.25*(Math.max(a,b)-1);
        const tint=shade(ex>4.18&&ez>4.03?[250,229,199]:[206,195,181],t*(.94+.10*noise(x*.63,z*.63)));
        g.position.push(...p);g.normal.push(0,1,0);g.uv.push(...uv(p));
        g.color.push(...tint.map(c=>Math.pow(c/255,2.2)));
    }
    for(let i=0;i<X.length-1;i++)for(let j=0;j<Z.length-1;j++){
        const a=i*Z.length+j,b=a+Z.length;
        g.indices.push(a,a+1,b,b,a+1,b+1);
    }
    // Shallow granite and warm stone compass in the main crossing.
    const point=(i,r)=>[sin(TAU*i/80)*r*.82,.003,cos(TAU*i/80)*r*.82];
    for(let i=0;i<80;i++){
        for(const [r,w,c] of [[3.52,.063,ink],[3.26,.19,i%2?cream:[151,109,66]],[3.15,.053,ink]])
            section([point(i,r),point(i+1,r),point(i+1,r+w),point(i,r+w)],c);
        if(i%10!==0&&i%10!==9)
            section([point(i,2.43),point(i+1,2.43),point(i+1,2.482),point(i,2.482)],ochre);
        if(i%5===0){
            const tip=point(i,i%10===0?2.99:2.13);
            section([point(i-2,1.44),tip,point(i,.45)],ochre);
            section([point(i,.45),tip,point(i+2,1.44)],[114,111,102]);
        }
    }
    writeGlb('city-streets',groups,[lit(0,.84)],[tiles]);
}

// A single horizon atlas. Top half is a seamless, high summer cloud bank,
// lower half holds stonework, the portcullis, roof, clock and long standards.
function horizonAtlas(tex){
    function clouds(u,v){
        const a=u*TAU,e=(1-v)*1.69-.12;
        const x=sin(a)*cos(e),y=sin(e),z=cos(a)*cos(e);
        const sun=max(0,-.55*x+.74*y+.38*z);
        const glow=exp(-19*(1-sun));
        let sky=blend([255,218,162],[49,129,197],clamp(y*1.72));
        sky=blend(sky,[16,70,146],clamp(y*y)*.88);
        const k=1/(.4+max(y,-.11));
        const s=(x+z*.52)*k*3+13,t=(z-x*.47)*k*3+42;
        let weight=.53,total=0;
        for(let l=0,f=1;l<7;l++,f*=2.02,weight*=.53)
            total+=weight*noise(s*f,t*f);
        const threshold=total+.135*(1-y)+.065*sin(t*2)-.59;
        const body=clamp(threshold*10);
        const light=clamp(.19+total*.34+.53*noise(s*.84,t*.81+1)+.14*sun);
        const cloud=blend([109,132,174],[255,243,203],light);
        sky=blend(sky,blend(cloud,[255,249,228],clamp(1-threshold*13)),body);
        return blend(sky,[255,249,209],glow*.84+.68*exp(-abs(y)*5));
    }
    function brick(u,v,n,m){
        const y=v*m,x=u*n+.5*(floor(y)%2),f=fract(x),h=fract(y);
        const r=hash(floor(x),floor(y));
        const seam=min(f*1.8,(1-f)*1.8,h,1-h);
        const stain=.065*noise(53*u,3*v)+.105*noise(19*u,9*v)+.068*noise(126*u,92*v);
        const t=(.70+.14*r+stain)*(seam<.05?.68:h>.89?1.12:1);
        return shade([235,213,181],t);
    }
    function fort(u,v){
        let c=brick(u,v,13,39);
        const x=fract(u*4),d=abs(x-.5);
        // Long recess and deep-set windows get a sunlit right reveal.
        const crown=.18+d*d*.40,offset=v-crown;
        if(offset>0&&d<.428){
            const rim=min(.428-d,offset*2.35);
            if(rim<.032)c=shade(c,1.18);
            else if(rim<.072)c=shade(c,x<.5?.52:.94);
            else c=shade(c,.76-.17*exp(-rim*7));
        }
        if(d<.106&&v>.24+1.6*d*d&&v<.35)c=ink;
        if(d<.13&&v>.052&&v<.109)c=[60,56,52];
        if(v<.033||abs(v-.077)<.013||abs(v-.142)<.012||abs(v-.92)<.032)c=shade(c,.62);
        if(v>.148&&v<.18)c=shade(c,.64+9*(v-.148));
        if(fract(u*2)<.07)c=shade(c,.75);
        return shade(c,.82+.23*(1-v));
    }
    function gate(u,v){
        const x=abs(u-.5)*2,y=max(0,(.58-v)*1.77),r=hypot(x,y),a=atan2(y,x);
        let c=brick(u,v,17,29);
        if(r<.975)c=shade(c,fract((y>0?a*9.55:v*20))<.055?.50:1.04);
        if(r<.847)c=shade([154,113,74],.89+.19*cos(r*137));
        if(r<.76)c=shade([42,39,45],.88+.27*sin(r*83));
        if(r<.63){
            c=shade([92,53,35],.45+.53*(1-r)+.26*noise(103*u,v));
            if(fract(u*27)<.145||fract(v*11)<.135)c=[27,26,28];
            if(x<.016)c=[192,129,63];
        }
        return c;
    }
    function clock(u,v){
        const x=u*2-1,y=v*2-1,r=hypot(x,y),a=atan2(x,-y);
        if(r>.985)return brick(u,v,7,11);
        if(r>.80)return shade(cream,.77+.15*sin(115*r)+.1*sin(3*a));
        if(r<.076||abs(r-.55)<.013||abs(r-.77)<.014)return cream;
        if(r>.61&&abs(sin(a*6))<.135)return white;
        if((r<.69&&abs(a-1.11)<.043)||(r<.53&&abs(a+1.14)<.083))return white;
        return [19,35,48];
    }
    return tex(2048,1024,(u,v,x,y)=>{
        if(y<512)return clouds(u,2*v);
        const b=2*v-1;
        if(x<512)return fort(u*4,b);
        if(x<1024)return gate(4*u-1,b);
        if(x<1280&&y<768)return clock(8*u-4,b*2);
        if(x<1536){
            const row=floor(b*46),f=fract(u*159+row*.5);
            return shade([59,110,116],.83+.14*cos(f*TAU)+.14*noise(u*61,b*26)-(fract(b*46)<.13?.24:0));
        }
        if(x<1792){
            const dx=16*u-13,dy=(b-.433)*4;
            if(arms(dx,dy)||abs(abs(dx)-.88)<.032||abs(dy+1.55)<.036||abs(dy-1.70+.29*abs(dx))<.025)return cream;
            return shade([184,42,29],.86+.15*cos(10*dx+cos(6*b)));
        }
        return brick(u*8-7,b,6,25);
    });
}
function skyline(tex,map){
    const groups=[],g=primitive(groups,0);
    // Keep architectural parallax for both eyes. The sky replaces the
    // courtyard dome and shares an opaque, unshadowed mesh with the walls.
    const sky=(i,j)=>{
        const a=i/64*TAU,e=(j/12)*1.69-.12;
        return [128*sin(a)*cos(e),128*sin(e),128*cos(a)*cos(e)];
    };
    for(let i=0;i<64;i++)for(let j=0;j<12;j++){
        const cell=[[i,j],[i,j+1],[i+1,j+1],[i+1,j]];
        face(g,cell.map(([x,y])=>sky(x,y)),white,cell.map(([x,y])=>[x/64,(1-y/12)*.495+.002]));
    }
    const regions={
        wall:[0,512,512,512],join:[1792,512,256,512],gate:[512,512,512,512],
        clock:[1024,512,256,256],roof:[1280,512,256,512],cloth:[1536,512,256,512],
    };
    const archStone=[245,223,191],cool=[173,184,199],shadow=[98,111,135];
    for(let side=0;side<4;side++){
        // u runs along the inner face of the rampart. z grows into town.
        const P=(u,y,z)=>[[u,y,z-78],[78-z,y,u],[-u,y,78-z],[z-78,y,-u]][side];
        const tint=[.91,.98,.80,.73][side];
        function panel(points,key,colors=white,uv=V){
            const [a,b,w,h]=regions[key];
            const coords=uv.map(([u,v])=>[(a+4+(w-8)*u)/2048,(b+4+(h-8)*v)/1024]);
            face(g,points.map(p=>P(...p)),colors,coords);
        }
        function rect(x,y,z,w,h,key,c=white){
            panel([[x-w/2,y,z],[x+w/2,y,z],[x+w/2,y+h,z],[x-w/2,y+h,z]],key,c);
        }
        // The boss stays in the fighting district, but tracked players can
        // travel all the way to a gate. Cast against the actual inside face.
        function hull(x,y,z,w,h,d){
            const [cx,,cz]=P(x,y,z-d/2);
            map.box(cx,cz,side%2?d:w,side%2?w:d,y,y+h);
        }
        // Replace the middle of a wall with the inset, never draw two
        // almost coincident faces. The seam shares the same position in
        // both eyes even from the far side of the district.
        function slab(x,y,z,w,h,d,key,c=white,inset=null,sideBottoms=[y,y]){
            hull(x,y,z,w,h,d);
            if(!inset)rect(x,y,z,w,h,key,c);
            else{
                const [tile,width,lo,hi,color=white]=inset;
                if(width>w||lo<y||hi>y+h||hi<=lo)throw Error('Invalid gate reveal');
                const band=(cx,bottom,span,top)=>{
                    if(span<=0||bottom>=top)return;
                    const x0=cx-span/2,x1=cx+span/2;
                    const pts=[[x0,bottom,z],[x1,bottom,z],[x1,top,z],[x0,top,z]];
                    panel(pts,key,c,pts.map(([u,v])=>[.5+(u-x)/w,1-(v-y)/h]));
                };
                band(x,y,w,lo);
                band(x,hi,w,y+h);
                for(const sign of [-1,1])band(x+sign*(w+width)/4,lo,(w-width)/2,hi);
                rect(x,lo,z,width,hi-lo,tile,color);
            }
            for(const [sideIndex,bottom] of sideBottoms.entries()){
                if(bottom>=y+h)continue;
                const a=x+(sideIndex===0?-1:1)*w*.5;
                const f=sideIndex===0?.81:.59;
                const v=1-(bottom-y)/h;
                panel([[a,bottom,z],[a,bottom,z-d],[a,y+h,z-d],[a,y+h,z]],'join',shade(c,f),[[0,v],[1,v],[1,0],[0,0]]);
            }
            panel([[x-w/2,y+h,z],[x+w/2,y+h,z],[x+w/2,y+h,z-d],[x-w/2,y+h,z-d]],'join',archStone);
        }
        function roof(x,y,z,w,h){
            hull(x,y,z+w/2,w,h,w);
            const [cx,,cz]=P(x,y,z),slope=2*h/w;
            const shape=map.shapes.at(-1);
            for(const sign of [-1,1]){
                const a=sign*slope;
                shape.planes.push({x:a,y:1,z:0,d:y+h+a*cx},{x:0,y:1,z:a,d:y+h+a*cz});
            }
            for(let k=0;k<4;k++){
                const corner=i=>[x+[-1,1,1,-1][i%4]*w/2,y,z+[1,1,-1,-1][i%4]*w/2];
                panel([corner(k),corner(k+1),[x,y+h,z]],'roof',shade(white,[.97,.61,.77,1][k]),[[0,1],[1,1],[.5,0]]);
            }
        }
        function banner(x,y,z,w,h){
            rect(x,y,z,w,h,'cloth');
            panel([[x-w/2,y,z],[x,y-w*.5,z+.1],[x+w/2,y,z]],'cloth',white,[[0,.99],[.5,.99],[1,.99]]);
        }
        const wallH=[29,24,26,27][side],light=shade(white,tint);
        hull(0,0,0,156,wallH,1.8);
        panel([[-78,wallH,0],[78,wallH,0],[78,wallH,-1.8],[-78,wallH,-1.8]],'join',archStone);
        for(let i=-6;i<6;i++){
            const x=i*13+6.5;
            const bottom=shade(cool,.43),top=shade(white,tint);
            rect(x,0,0,13,wallH,'wall',[bottom,bottom,top,top]);
            if(i!==0){
                slab(i*13,-.1,1.31,1.85,wallH+.64,1.51,'join',light);
                slab(i*13,wallH-.62,1.62,2.52,1.4,1.82,'join',archStone);
                if(i%2===0)banner(i*13,wallH*.48,1.91,1.51,wallH*.45);
            }
            for(let k=0;k<5;k++)rect(i*13+1.3+2.6*k,wallH,0,1.48,.83,'join',light);
        }
        slab(0,wallH-1.6,.59,156,.72,.69,'join',archStone,null,[]);
        for(const x of [-52,52]){
            slab(x,0,3.8,7.3,wallH+4.4,7.6,'wall',light);
            slab(x,wallH+4.4,4.2,8.2,1.3,8.2,'join',archStone);
            roof(x,wallH+5.7,0,8.62,6.7);
        }
        // A deep gatehouse frames every vanishing point. Bell towers alternate
        // with clock towers so players can tell the cross streets apart.
        const h=wallH+2.7;
        slab(0,0,3,18,h,5,'wall',light,['gate',16,0,19.42]);
        slab(0,19.42,3.58,18.3,.81,4,'join',archStone);
        slab(0,h-.68,3.45,18.26,.84,4.0,'join',cream);
        if(side%2===0){
            slab(0,20.36,3.62,9.3,h-19.1,6,'join',light,['clock',8.8,h-8.14,h+.66]);
            roof(0,h+1.1,.65,10.22,5.25);
        }else{
            const gableHeight=i=>1.68*max(0,3-abs(i));
            for(let i=-2;i<=2;i++)
                slab(i*2.7,h,3.4,2.7,gableHeight(i),4,'join',light,null,[h+gableHeight(i-1),h+gableHeight(i+1)]);
            banner(0,16.9,3.78,4.3,10.62);
        }
        for(const sign of [-1,1]){
            const x=sign*10.4,t=h+3+side%2*4;
            slab(x,-.1,5,6.2,t,8,'wall',light,['join',6.2,t-1.29,t-.70,shadow]);
            for(const level of [3.4,19,t-6,t-.7])slab(x,level,5.42,6.93,.74,8.52,'join',archStone);
            banner(x,8.6,5.85,3.15,t-15.15);
            roof(x,t,1.24,7.52,side===0?10:7);
            // Twin swallowtail pennants.
            const v=t+(side===0?10:7);
            rect(x,v-.33,1.26,.19,3.06,'join',ink);
            panel([[x+.095,v+.4,1.26],[x+3.9,v+.63,1.26],[x+4.54,v+1.56,1.26],[x+.095,v+2.65,1.26]],'cloth');
        }
    }
    writeGlb('city-skyline',groups,[unlit(0)],[horizonAtlas(tex)]);
    console.log('City horizon including sky:',g.indices.length/3,'triangles');
}
export function bakeCity(tex,dx,dz,map){
    houses(tex);
    streets(tex,dx,dz);
    skyline(tex,map);
}
