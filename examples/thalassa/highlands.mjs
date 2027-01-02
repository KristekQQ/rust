// Offline sky and surfacing for the high court. Clouds and ridgelines share a
// spherical bake. The second layer is a horizontal, parallax cloud shelf.
import {PNG} from 'pngjs';
import {writeFileSync} from 'node:fs';
const {floor,abs,sin,cos,min,max,sqrt,exp,PI,atan2,hypot}=Math;
const mix=(a,b,t)=>a+(b-a)*t;
const blend=(a,b,t)=>[mix(a[0],b[0],t),mix(a[1],b[1],t),mix(a[2],b[2],t)];
const sat=t=>min(1,max(0,t));
function smooth(a,b,t){const x=sat((t-a)/(b-a));return x*x*(3-2*x)}
let seed=1124567;
const rand=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
const samples=Float32Array.from({length:65536},rand);
function noise(x,y,mask=255){
    let u=floor(x),v=floor(y);
    const a=smooth(0,1,x-u),b=smooth(0,1,y-v);
    let p=(v&mask)*256,q=((v+1)&mask)*256;
    const i=u&mask,j=(u+1)&mask;
    return mix(mix(samples[p+i],samples[p+j],a),mix(samples[q+i],samples[q+j],a),b);
}
function clouds(x,y,layers=7){
    let weight=.53,total=0;
    for(let i=0;i<layers;i++){
        total+=weight*noise(x,y);
        const t=x;x=x*1.72-y*1.11+24;y=t*1.11+y*1.72+6;
        weight*=.49;
    }
    return total;
}
function texture(name,width,height,paint){
    const png=new PNG({width,height});
    for(let y=0;y<height;y++)for(let x=0;x<width;x++){
        const rgb=paint((x+.5)/width,(y+.5)/height,x,y),i=(x+y*width)*4;
        const dust=rand()-.5;
        for(let c=0;c<3;c++)png.data[i+c]=max(0,min(255,Math.round(rgb[c]+dust)));
        png.data[i+3]=255;
    }
    writeFileSync(new URL(name+'.png',import.meta.url),PNG.sync.write(png,{colorType:2}));
}
function limestone(u,v){
    let streak=0,rough=0;
    for(let scale=4;scale<=256;scale*=2){
        const weight=(4/scale)**.48;
        streak+=weight*(noise(scale*u,scale*v,scale-1)-.5);
        rough+=weight*(noise(scale*u,scale*(v*2+u),scale-1)-.5);
    }
    const vein=1-smooth(.002,.028,abs(streak+.41*rough-.086));
    const rust=smooth(.19,.62,rough);
    const c=207+31*streak+24*rough-38*vein+27*(rand()-.5)-(rand()<.027?53:0);
    return [c+7,c+2-rust*15,c-6-rust*26];
}
function stratus(u,v){
    const x=(u-.5)*36,y=(v-.5)*36;
    const a=clouds(x,y),b=clouds(x+a*2.6,1.3*y+a*2.7);
    const high=smooth(.26,.82,b);
    let col=blend([91,119,135],[245,226,179],high*.89);
    return blend(col,[209,193,163],smooth(5,14,hypot(x,y)));
}
const W=3072,H=W/2;
function panorama(){
    const light=.337,pitch=.595;
    const ridges=Array.from({length:4},(_,j)=>Array.from({length:W},(_,k)=>{
        const t=k/W;
        let v=0;
        for(let f=8;f<=1024;f*=2)v+=(noise(t*f,38.2+j*9.38,min(f-1,255))-.5)*(8/f)**.68;
        return (.115-j*.066)+.24*abs(v)+.08*sin(t*PI*(16+j*4)+j);
    }));
    texture('altitude',W,H,(u,v,k)=>{
        const a=(u-.5)*2*PI,b=(.5-v)*PI;
        if(b<-.47)return [190,182,156];
        const dz=cos(b),x=sin(a)*dz,z=cos(a)*dz;
        const dx=atan2(sin(a-light),cos(a-light)),dy=b-pitch;
        const r=sqrt(dx*dx*.71+dy*dy);
        const horizon=exp(-max(0,b)*3.1);
        let col=blend([33,57,79],[252,213,147],horizon);
        const haze=exp(-r*r*2.8);
        col=blend(col,[255,209,127],.8*haze);
        const X=x*4.3+z*2.4+7,Y=b*6.7-z*2.8+20;
        const curl=clouds(X,Y,5);
        const billow=clouds(X+curl*2,Y+curl*2.1);
        const w=smooth(.39,.66,billow-.12*haze);
        const rim=smooth(.64,.42,billow);
        const silver=blend([62,80,89],[243,225,182],rim*.78+.12);
        col=blend(col,blend(silver,[255,221,151],haze*.7),w*.95);
        const rays=(.55+.45*noise(atan2(dy,dx)*43,14.2))*exp(-r*3.6);
        const corona=.42*exp(-r*8)+.39*exp(-r*28)+.15*rays;
        col=blend(col,[255,249,193],sat(corona+(1-smooth(.044,.0455,r))));
        for(let j=0;j<4;j++){
            const edge=ridges[j][k];
            if(b>edge)continue;
            const prev=ridges[j][(k+W-8)%W];
            const slope=sat(.46+8*(edge-prev)+.33*(clouds(u*330,v*190,4)-.5));
            const mist=smooth(edge+.006,edge-.16,b);
            const rock=blend([58,77,85],[175,158,121],slope);
            col=blend(rock,[245,216,163],sat(.67-.17*j+.32*mist+.24*haze));
        }
        col=blend(col,[202,192,166],smooth(-.06,-.4,b));
        return blend(col,[44,68,85],smooth(1.19,1.54,b));
    });
}
export function highlands({group,face,box,ring}){
    texture('limestone',512,512,limestone);
    texture('stratus',1024,1024,stratus);
    panorama();
    const sky=group('Winter light',true);sky.uv=[];
    const R=1450, steps=96, levels=36;
    const point=(u,v)=>{
        const t=(u-.5)*2*PI,h=(.5-v)*PI;
        return [R*sin(t)*cos(h),R*sin(h)+10,-R*cos(t)*cos(h)];
    };
    for(let i=0;i<steps;i++)for(let j=0;j<levels;j++){
        const a=i/steps,b=(i+1)/steps,c=j/levels,d=(j+1)/levels;
        const uv=j===0?[[a,d],[b,d],[a,c]]:j===levels-1?[[a,d],[b,c],[a,c]]:[[a,d],[b,d],[b,c],[a,c]];
        face('ffffff',...uv.map(pair=>point(...pair)));
        sky.uv.push(...uv.flat());
    }
    const mist=group('Cloud shelf',true);mist.uv=[];
    face('ffffff',[-990,-6.84,990],[990,-6.84,990],[990,-6.84,-990],[-990,-6.84,-990]);
    mist.uv.push(0,0,1,0,1,1,0,1);
    // Remote bastions stand outside the reachable bounds, with perspective
    // and parallax independent of the panoramic mountains.
    group('Distant pinnacles',true);
    for(let i=0;i<19;i++){
        const a=2*PI*i/19+.21*rand(),r=980+75*rand();
        const x=sin(a)*r,z=-cos(a)*r,y=76+rand()*88;
        const stone=i%2?'a19983':'969684';
        const flank=39+rand()*23;
        const sides=11;
        const peaks=Array.from({length:sides},(_,j)=>{
            const q=j*2*PI/sides;
            const p=(w,h)=>[x+w*sin(q),h,z+w*cos(q)];
            return [p(flank*(.7+rand()*.45),-8),p(6+rand()*4,y-6+rand()*6)];
        });
        for(let j=0;j<sides;j++){
            const [b,t]=peaks[j],[c,u]=peaks[(j+1)%sides];
            const shade=j%3?'a7a08d':'bab09b';
            face(['d5c9ac','d5c9ac',shade,stone],b,c,u,t);
            face(shade,t,u,[x,y+1,z]);
        }
        if(i%3===0)continue;
        for(let j=-2;j<=2;j++){
            const w=1.3+rand()*1.7,h=(j?3+rand()*12:15+rand()*17);
            const px=x+cos(a)*j*3.2,pz=z+sin(a)*j*3.2;
            box(px,y-4,pz,w,h,w,stone);
            box(px,y+h-5,pz,w+.42,1.1,w+.42,'bbae8e');
            ring(px,y+h-4,pz,w*.65,0,3+h*.31,stone,6);
        }
    }
}
