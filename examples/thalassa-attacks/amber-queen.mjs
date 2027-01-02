import { deflateSync } from 'node:zlib';
import { primitive, writeGlb } from './stage-geometry.mjs';

const { sin, cos, sqrt, abs, atan2, exp, floor, hypot, min, max, PI } = Math;
const TAU = 2 * PI;
const Y = [0, 1, 0];
const Z = [0, 0, 1];
const clamp = (x, a = 0, b = 1) => max(a, min(b, x));
const lerp = (a, b, t) => a + (b - a) * t;
const add = (a, b) => a.map((v, i) => v + b[i]);
const sub = (a, b) => a.map((v, i) => v - b[i]);
const scale = (a, s) => a.map(v => v * s);
const mix = (a, b, t) => a.map((v, i) => lerp(v, b[i], t));
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a.reduce((sum, v, i) => sum + v * b[i], 0);
const norm = v => scale(v, 1 / max(1e-20, hypot(...v)));
const rgb = (x, y, z) => [x, y, z];
const coal = rgb(.025, .024, .031);
const steel = rgb(.082, .085, .105);
const bronze = rgb(.29, .146, .056);
const gold = rgb(.65, .34, .12);
const honey = rgb(.95, .63, .28);
const eye = rgb(.015, .009, .008);
const white = rgb(1, 1, 1);

let seed = 0xa39cb257;
function random() {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
}

function png(width, height, rgba) {
    const crcTable = Uint32Array.from({ length: 256 }, (_, k) => {
        for (let i = 0; i < 8; i++) k = k & 1 ? 0xedb88320 ^ (k >>> 1) : k >>> 1;
        return k >>> 0;
    });
    function chunk(type, data) {
        const name = Buffer.from(type);
        const packet = Buffer.alloc(data.length + 12);
        packet.writeUInt32BE(data.length);
        name.copy(packet, 4);
        data.copy(packet, 8);
        let crc = 0xffffffff;
        for (const byte of packet.subarray(4, -4)) crc = crcTable[(crc ^ byte) & 255] ^ (crc >>> 8);
        packet.writeUInt32BE((crc ^ 0xffffffff) >>> 0, packet.length - 4);
        return packet;
    }
    const header = Buffer.alloc(13);
    header.writeUInt32BE(width);
    header.writeUInt32BE(height, 4);
    header[8] = 8;
    header[9] = 6;
    const scan = Buffer.alloc((width * 4 + 1) * height);
    for (let y = 0; y < height; y++) {
        const dest = y * (width * 4 + 1);
        scan[dest] = 1;
        for (let x = 0; x < width * 4; x++) {
            const src = (y * width * 4) + x;
            scan[dest + x + 1] = rgba[src] - (x < 4 ? 0 : rgba[src - 4]);
        }
    }
    return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), chunk('IHDR', header),
        chunk('IDAT', deflateSync(scan)), chunk('IEND', Buffer.alloc(0))]);
}

function texture(width, height, sample) {
    const pixels = Buffer.alloc(width * height * 4);
    for (let y = 0; y < height; y++) {
        for (let x = 0; x < width; x++) {
            const p = sample(x / width, y / height, x, y);
            const i = 4 * (y * width + x);
            for (let k = 0; k < 4; k++) pixels[i + k] = Math.round(255 * clamp(p[k] ?? 1));
        }
    }
    return pixels;
}

const patch = (u, v) => sin(TAU * (7 * u + 2 * v) + 1.3 * sin(TAU * (2 * u - 5 * v)))
    * cos(TAU * (3 * u - 9 * v)) + .44 * cos(TAU * (23 * u + 15 * v));
function chitinHeight(u, v) {
    const long = TAU * (42 * u - 3 * v) + 2.8 * sin(TAU * (3 * u + 2 * v));
    const pits = max(0, sin(TAU * (61 * u - 23 * v)) * cos(TAU * (21 * u + 57 * v)) - .73);
    const p=patch(u,v), grain=patch(3*u,4*v);
    const ridged=.5+.5*sin(long+.71*grain);
    const score=bell(18*sin(TAU*(9*u+3*v+.098*p)+.34*sin(17*v)));
    return .186*p+.082*grain+.091*ridged+.065*patch(7*u,9*v)-.29*score-.57*pits;
}

// A longitudinal clutch on each flank. A few nearly hatched workers face
// the torn lip at the rear. U runs around the sac, V from waist to tail.
const chambers = [];
const wrap = x => x-Math.round(x);
const bell = x => exp(-x*x);
for (const side of [-1,1]) {
    const groups = [
        [[.091,.39,.085],[.092,.54,.092],[.105,.697,.091]],
        [[.162,.258,.081],[.159,.418,.113],[.171,.568,.105],[.166,.725,.101],[.167,.841,.073]],
        [[.24,.19,.075],[.253,.322,.111],[.245,.49,.114],[.25,.648,.117],[.258,.787,.106],[.265,.918,.064]],
        [[.327,.267,.089],[.335,.414,.115],[.345,.571,.093],[.346,.72,.083],[.365,.843,.064]],
        [[.407,.348,.079],[.421,.50,.083],[.417,.63,.091],[.431,.779,.071]],
    ];
    for (const [j,row] of groups.entries()) for(const [u,v,r] of row) {
        const angle=-.68+random()*1.08+(random()<.16?PI:0);
        chambers.push({side,u:(1+side*(u+.014*sin(v*11+side)+.018*(random()-.5)))%1,
            v:v+.025*(random()-.5),r:r*(.94+.10*random()),angle,
            heat:.6+.4*random(),phase:random(),occupied:j<4&&random()>.08});
    }
}
for(let j=0;j<8;j++){
    const v=.101+.112*j;
    chambers.push({u:.013*sin(j*1.72),v,r:.082+.016*cos(j*2.04),heat:.81,side:j%2?1:-1,
        angle:1.04+j*2.16,phase:.21*j%1,occupied:j===1||j===2||j===6});
}
function membrane(u,v) {
    const x=u+.007*sin(TAU*(3*u+2*v))+.004*sin(TAU*(6*u-5*v))+.0015*patch(u,v);
    const y=v+.009*sin(TAU*(2*u-2*v))+.004*cos(TAU*(7*u+v))+.001*patch(v*2,u);
    let first=1000,second=1000,cell;
    for(const b of chambers){
        const dx=wrap(x-b.u);
        const dist=(dx*dx*2.15+(y-b.v)**2)/(b.r*b.r);
        if(dist<first){second=first;first=dist;cell=b}
        else if(dist<second)second=dist;
    }
    const edge=(second-first)/(second+first+.01);
    return {edge,cell,first};
}
// A low frequency crease across each flank, below the dorsal plates.
const fold=(u,v)=>abs(wrap(u))-.202-.06*sin(5.3*v+.7)-.034*sin(9*v);
function glaze(u,v){
    const {edge,first}=membrane(u,v);
    const grain=patch(8*u,9*v);
    return irisRelief(u,v)+.41*exp(-first)+.24*bell((edge-.093)*16)-.35*bell(edge*11)
        +.36*bell(94*fold(u,v))+.093*patch(2*u,2*v)+.043*grain;
}
// These tiny, half-sealed ocelli live beneath the varnish. UV radii in the
// existing maps, no additional geometry, draw or sampled layer.
const hollows=[
    [-.015,.434,.022,.011,.448,-.18],
    [.118,.686,.028,.013,-.27,.13]
];
function irisRelief(u,v){
    let h=0;
    for(const [a,b,w,r,slant] of hollows){
        const x=wrap(u-a)/w;
        if(abs(x)>1.55)continue;
        const y=(v-b)/r-x*slant-.075*sin(3*x);
        if(abs(y)>2.1)continue;
        const lid=abs(x)**1.68+abs(y);
        h+=.88*bell(lid*.9)-.65*bell((lid-1.0)*5)+.28*bell((lid-1.35)*5);
    }
    return h;
}
function underSkin(pixels,width,height){
    const tint=(i,col,f)=>{
        for(let j=0;j<3;j++)pixels[i+j]=Math.round(clamp(lerp(pixels[i+j],col[j],clamp(f)),0,255));
    };
    function thread(a,b,c,thickness,density,phase){
        const n=Math.ceil(1.7*width*(hypot(b[0]-a[0],b[1]-a[1])+hypot(c[0]-b[0],c[1]-b[1])));
        const R=Math.ceil(thickness*1.7);
        for(let i=0;i<n;i++){
            const t=i/n,f=1-t;
            const x=width*(a[0]*f*f+2*f*t*b[0]+t*t*c[0])+f*t*(6*sin(14*t+phase)+3*cos(32*t+phase)+sin(61*t));
            const y=height*(a[1]*f*f+2*f*t*b[1]+t*t*c[1])+f*t*4*sin(18*t);
            const w=thickness*(1-.82*t)+.18;
            for(let yy=floor(y)-R;yy<=floor(y)+R;yy++)for(let xx=floor(x)-R;xx<=floor(x)+R;xx++){
                if(yy<1||yy>=height)continue;
                const d=hypot(xx-x,yy-y)/w;
                if(d>1.8)continue;
                const k=4*(yy*width+(xx+width)%width);
                tint(k,[77,11,6],.21*density*bell(d*1.3));
                if(xx>x)tint(k,[242,107,35],.09*density*bell((d-1.26)*4));
            }
        }
    }
    for(const sign of [-1,1]){
        for(let j=0;j<11;j++){
            const u=sign*(.029+.081*(j%4)+.011*sin(8*j)),v=.19+(j%3)*.214+.069*sin(j*7.2+sign);
            const tail=u+.017*sign*cos(j);
            thread([u,v],[tail+.042*sign,v+.095],[tail,v+.29],1.61,.87,j);
            thread([tail+.020*sign,v+.119],[tail+.069*sign,v+.17],[tail+.107*sign,v+.197],.87,.76,j*4);
        }
    }
    // Branching tissue fades into the edge of the large socket.
    for(let py=floor(.446*height);py<.656*height;py++)for(let px=floor(-.123*width);px<width*.126;px++){
        const x=(px/width-.005)/.078, y=(py/height-.551)/.060;
        const id=4*(py*width+(px+width)%width);
        const d=hypot(x,y+.094*x)+.032*patch(px/134,py/122);
        tint(id,[89,10,5],clamp(1.34-d)*.75+.48*bell((d-.96)*5.6));
    }
    for(const s of [-1,1])for(let i=0;i<8;i++){
        const u=.005+s*(.063-.001*abs(4-i)),v=.552+.008*(i-4);
        const x=u+s*(.027+.027*sin(3*i+1)),y=v+.027*(i-4);
        thread([u,v],[u+s*.04,v+.021*(i-4)],[x,y],2,.91,i);
    }
    for(const [a,b,w,r,tilt,offset] of hollows){
        for(const sign of [-1,1]){
            const u=a+sign*w*.91,v=b+r*sign*tilt;
            for(let j=0;j<4;j++)thread([u,v],[u+sign*.029,v+.014*(j-1.6)],[u+sign*(.041+.029*sin(j+1)),v+.05*(j-1.4)],1.45,.85,j*3);
        }
        for(let py=floor((b-r*2.7)*height);py<=(b+r*2.7)*height;py++)for(let px=floor((a-w*1.62)*width);px<=(a+w*1.62)*width;px++){
            const x=(px/width-a)/w,y=(py/height-b)/r-tilt*x-.075*sin(3*x);
            const id=4*(py*width+(px+width)%width),f=patch(px/99,py/83);
            const lid=abs(x)**1.68+abs(y)+.026*f;
            const iris=(x+offset)*1.99,yr=y*.964+.082;
            const rad=hypot(iris,yr),phi=atan2(yr,iris);
            const glint=bell((iris+.34)*5.7)*bell((yr+.42)*9.4)+.57*bell((iris+.62)*16)*bell((yr+.16)*15);
            const streak=.52+.19*sin(33*phi+2*rad)+.22*cos(53*phi-rad)+.14*f;
            const pupil=clamp((hypot(iris*2.3,yr)-.49)*13);
            const gaze=(.78*streak+.26*bell((rad-.7)*7)+.33*bell((rad-.58)*22))*pupil*clamp((.97-rad)*7)*clamp(1.2+yr*.85);
            const redness=bell((lid-1.24)*2.65);
            tint(id,[91+27*f,21,8],.86*redness+.26*bell((lid-1.13)*1.07));
            const lower=bell((lid-1.21)*13)*clamp(.65+y);
            tint(id,[253,157,55],.65*lower);
            const irisColor=[16+gaze*227+glint*275,5+gaze*92+glint*238,7+gaze*16+glint*187];
            tint(id,irisColor,clamp((1.05-lid)*10));
        }
    }
}

function makeAmber(width,height){
    const pixels=texture(width,height,(u,v)=>{
        const {edge,cell,first}=membrane(u,v);
        const f=patch(u,v),small=patch(4*u,5*v),grain=random();
        const crack=abs(edge+.014*small);
        const vein=clamp(1-9*crack)**1.5;
        const rim=bell((crack-.107)/.05);
        const tendril=max(0,1-abs(sin(TAU*(16*u+11*v+.24*f+.08*small)))*7)**2;
        const glint=max(0,small+.35*f+grain*.38-1.42);
        const a=abs(wrap(u));
        const bottom=clamp((a-.285)*8)*bell((v-.70)*4.5);
        const flare=bell((a-.32)*12)*bell((v-.73)*5.5);
        const border=clamp(6.7*min(v,1-v))*(.91+.09*clamp(a*9));
        const depth=.415+.248*exp(-first)+.106*f+.062*small+.056*grain;
        const hot=clamp((depth*cell.heat+.27*flare+.37*bottom+.13*rim-.255*vein
            +.073*tendril+.49*glint)*border);
        const sparks=clamp(.24*glint+.06*rim+.22*max(0,grain-.87));
        const silk=clamp(.39*f+.21*small+.32*grain+.31);
        const pole=clamp(1.12-abs(v-.543)*3.1);
        const red=(.32+.20*bell((v-.52)*4))*bell((edge-.04+.024*small)*7.5)*clamp(1.05-a*1.77);
        const fire=clamp(.095+hot*.935+.067*rim+.038*silk-.078*pole+.064*exp(-first));
        const bruise=clamp(.27+.31*f+.44*small+red*.87);
        const threads=bell((sin(47*v+57*a+1.4*f+.35*small))*9)*.39*bruise;
        const amber=[.18+1.16*fire+sparks,.036+.949*fire**1.28+sparks,.016+.364*fire**2.5+sparks*.68];
        const tissue=[.34+.5*fire,.012+.105*fire+.04*silk,.009+.06*fire];
        return mix(amber,tissue,clamp(.17*bruise+red*.80+threads+.14*vein));
    });
    // Bake individual ant silhouettes with elbowed antennae, folded
    // legs, a pinched petiole and a specular edge on each abdominal plate.
    for(const b of chambers){
        if(!b.occupied)continue;
        const c=cos(b.angle),s=sin(b.angle);
        const size=b.r*(.88+.23*random()),curl=.29+.75*random();
        const depth=random(),opacity=.73+.26*depth;
        // A huddled side profile. Vary development, abdomen curl and leg
        // folds so neighbouring cells do not read like repeated decals.
        const limbs=[];
        const arc=(a,knee,z,r)=>{
            let p=a;
            for(let j=1;j<=4;j++){
                const t=j/4,q=mix(mix(a,knee,t),mix(knee,z,t),t);
                limbs.push([p,q,r*(1.12-.43*t)]);
                p=q;
            }
        };
        for (const side of [-1,1]){
            const behind=side<0 ? .65 : 1;
            for(let j=0;j<3;j++){
                const y=-.119+j*.083;
                const f=.85+.14*sin(23*b.u+j*11+side);
                const foot=[(.24+.075*j)*f,y+.09*(j-1)-.132*curl+side*.053];
                const joint=[(.108+.028*j)*behind,y+.15*(j-1)+side*.054];
                const end=[foot[0]+.019,foot[1]+.09*(1.25-j)];
                limbs.push([[-.068,y],joint,.024*behind]);
                arc(joint,[foot[0]-.05,joint[1]],foot,.019*behind);
                limbs.push([foot,end,.012*behind]);
            }
            arc([.014,-.33],[-.293*behind,-.535+side*.062],[.091,-.495+side*.044],.012*behind);
            arc([.088,-.321],[.161,-.393+side*.024],[.207,-.273+side*.033],.022*behind);
        }
        const tail=.27*curl-.22;
        const lobes=[[.029,-.242,.156,.154],[-.087,-.124,.093,.11],
            [-.095,-.027,.108,.103],[-.047,.047,.064,.071],
            [-.066,.116,.044,.058],[tail,.264,.14+.041*curl,.188]];
        const radius=Math.ceil(size*.66*max(width,height));
        for(let py=-radius;py<=radius;py++)for(let px=-radius;px<=radius;px++){
            const ix=(floor(b.u*width)+px+width)%width,iy=floor(b.v*height)+py;
            if(iy<0||iy>=height)continue;
            const dx=px/width*1.46/size,dy=py/height/size;
            const x=(dx*c+dy*s)*b.side+.009*sin(35*dx+cos(47*dy))+.013*sin(dy*13);
            const y=dy*c-dx*s+.011*cos(19*dx+3*dy);
            if(abs(x)>.58||abs(y)>.61)continue;
            let density=-1,reflection=0;
            for(const [a,d,r,h] of lobes){
                const nx=(x-a)/r,ny=(y-d)/h;
                const k=1-nx*nx-ny*ny;
                density=max(density,k*.084);
                reflection=max(reflection,bell((nx+.39)*2.1)*bell((ny+.5)*3.1));
            }
            for(const [[ax,ay],[bx,by],r] of limbs){
                const t=clamp(((x-ax)*(bx-ax)+(y-ay)*(by-ay))/((bx-ax)**2+(by-ay)**2));
                const ex=x-lerp(ax,bx,t),ey=y-lerp(ay,by,t);
                density=max(density,r-sqrt(ex*ex+ey*ey));
            }
            if(density<-.06)continue;
            const i=4*(iy*width+ix);
            const inside=clamp(.53+density*(12+depth*18));
            const glaze=bell((density+.017)*41);
            const eye=bell((x+.005)*44)*bell((y+.293)*64);
            const stripe=y>.14?bell(sin(39*y+3*x+12*x*x)*3.2)*.24:0;
            const shine=clamp(.53*reflection+eye+.25*glaze+stripe);
            const shade=.92+.078*sin(37*y+12*x)+.07*sin(55*x-41*y);
            const a=clamp(opacity*inside*shade);
            for(let j=0;j<3;j++){
                pixels[i+j]=min(255,lerp(pixels[i+j],[24,11,8][j],a)+[86,55,26][j]*shine);
            }
        }
    }
    underSkin(pixels,width,height);
    return png(width,height,pixels);
}
function flowPaint(u,v) {
    // All motion is a field in one continuous UV unwrap. No UV frame jumps.
    const {cell:b,edge,first}=membrane(u,v);
    if(!b.occupied){
        for(const [a,d,w,r,slant] of hollows){
            const x=wrap(u-a)/w,y=(v-d)/r-slant*x;
            if(abs(x)>1.5||abs(y)>2)continue;
            const flex=.32*clamp(y*1.53,-1,1)*bell(.86*x)*bell(.77*y);
            return [128/255,(128+127*flex)/255,b.phase];
        }
    }
    const c=cos(b.angle),s=sin(b.angle);
    const dx=1.46*wrap(u-b.u)/b.r,dy=(v-b.v)/b.r;
    const x=(dx*c+dy*s)*b.side,y=dy*c-dx*s;
    // Tail presses into the sac, head and feet draw up in opposition.
    const reach=clamp(2.85*(y+.17));
    const leg=clamp((x-.042)*4.5);
    const pull=(.69*reach+.51*leg-.16)*b.side;
    const curl=.77*reach-.17-.34*leg;
    const seam=clamp((edge-.047)*3.2);
    const gain=(b.occupied?.97:0)*seam*seam*(3-2*seam)*clamp((.495-first)*4.6);
    const len=max(1,hypot(pull,curl));
    const encode=z=>(128+127*gain*z/len)/255;
    return [encode(c*pull-s*curl),encode(s*pull+c*curl),b.phase];
}
// The angle between neighbouring movement vectors is data dependent. Limit
// local strain at bake time instead of clamping the whole effect on the GPU.
function fitFlow(g){
    const c=g.color,uv=g.uv,idx=g.indices,n=c.length/3,damper=new Float32Array(n);
    const q=new Float64Array(uv.length);
    const det=(p,i,j,k)=>(p[2*j]-p[2*i])*(p[2*k+1]-p[2*i+1])-(p[2*k]-p[2*i])*(p[2*j+1]-p[2*i+1]);
    for(let i=0;i<c.length;i++)c[i]=Math.round(255*c[i])/255;
    for(let round=0;round<6;round++){
        damper.fill(1);
        for(let t=0;t<168;t++){
            const phase=TAU*t/168;
            for(let i=0;i<n;i++){
                const dx=(c[i*3]*255-128)/127,dy=(c[i*3+1]*255-128)/127,phi=TAU*c[i*3+2];
                const drift=sin(phase+phi);
                const clock=(3*phase/TAU+phi/TAU+.091*drift+1)%1;
                const ease=(a,b)=>{const v=Math.min(1,Math.max(0,(clock-a)/(b-a)));return v*v*(3-2*v)};
                const squeeze=ease(0,.051)*(1-ease(.051,.172));
                const recoil=ease(.11,.178)*(1-ease(.178,.26));
                const flex=sin(2*phase-phi+.47*drift);
                const a=.0026*flex+.0108*squeeze-.0038*recoil,b=.0022*drift+.0058*squeeze-.0023*recoil;
                q[2*i]=uv[2*i]+.685*(dx*a-dy*b);
                q[2*i+1]=uv[2*i+1]+dy*a+dx*b;
            }
            for(let z=0;z<idx.length;z+=3){
                const i=idx[z],j=idx[z+1],k=idx[z+2],ratio=det(q,i,j,k)/det(uv,i,j,k);
                if(ratio>=.37&&ratio<=2.19)continue;
                const fix=clamp(ratio<1?.60/(1-ratio):1.03/(ratio-1),.42,.89);
                for(const v of [i,j,k])damper[v]=min(damper[v],fix);
            }
        }
        for(let i=0;i<n;i+=73)damper[i+72]=damper[i]=min(damper[i],damper[i+72]);
        if(!damper.some(v=>v<1))break;
        for(let i=0;i<n;i++)for(let j=0;j<2;j++){
            const k=i*3+j;
            c[k]=(128+Math.round((255*c[k]-128)*damper[i]))/255;
        }
    }
}

const surfaceSize = 512;
const textures = [
    png(surfaceSize, surfaceSize, texture(surfaceSize, surfaceSize, (u, v) => {
        const texture = clamp(.796 + .053 * patch(u, v) + .23 * chitinHeight(u, v) + .089 * random());
        return [texture, texture * .97, texture * .93];
    })),
    png(surfaceSize, surfaceSize, texture(surfaceSize, surfaceSize, (u, v) => {
        const d = 1 / surfaceSize;
        const x = (chitinHeight(u - d, v) - chitinHeight(u + d, v)) * .39;
        const y = (chitinHeight(u, v - d) - chitinHeight(u, v + d)) * .39;
        return norm([x, y, 1]).map(n => .5 + n * .5);
    })),
    makeAmber(1024, 1024),
    png(512, 128, texture(512, 128, (u, v) => {
        const cloud = .5 + .32 * patch(u, v);
        const striae = .5 + .5 * sin(TAU * (13 * u + 74 * v + .2 * sin(TAU * 9 * u)));
        const glass = clamp(.27 + max(0, cloud) * .59 + .13 * striae);
        return [(.73 + .24 * v) * glass, (.84 - .2 * v) * glass, (.86 - .33 * v) * glass,
            clamp(.73 + .33 * cloud + .14 * striae - .15 * v)];
    })),
];
// A static, glossy skin over a separately animated inner light map.
textures.push(png(512,512,texture(512,512,(u,v)=>{
    const {edge,first}=membrane(u,v);
    const fibre=patch(u*7,v*8),noise=random(),spot=patch(4*u,5*v);
    const streak=bell(84*fold(u,v))+.65*bell(109*(fold(u,v)+.008));
    const thread=bell((edge-.072)*26);
    const fleck=clamp((spot+fibre*.58+noise*.52-1.42)*1.7);
    const wax=.044+.07*exp(-first)+.142*thread+.17*streak+.028*spot+.036*fibre+.045*noise;
    return [wax*1.14+.52*fleck,wax*.74+.39*fleck,wax*.42+.21*fleck];
})),png(512,512,texture(512,512,(u,v)=>{
    const d=1/512;
    return norm([.44*(glaze(u-d,v)-glaze(u+d,v)),.44*(glaze(u,v-d)-glaze(u,v+d)),1]).map(n=>n*.5+.5);
})));
const materials = [
    { name: 'Burnished black chitin', doubleSided: true, normalTexture: { index: 1, scale: .54 },
        pbrMetallicRoughness: { baseColorTexture: { index: 0 }, metallicFactor: .29, roughnessFactor: .33 } },
    { name: 'Living amber / inner clutch', doubleSided: true, emissiveTexture: { index: 2 },
        emissiveFactor: [1., .84, .64], normalTexture: {index:5, scale:.84},
        pbrMetallicRoughness: { baseColorTexture: { index: 4 }, metallicFactor: .15, roughnessFactor: .27 } },
    { name: 'Wing membrane', emissiveTexture: {index:3}, emissiveFactor:[.08,.063,.042], alphaMode: 'BLEND', doubleSided: true,
        pbrMetallicRoughness: { baseColorFactor: [.55, .46, .42, .94], baseColorTexture: { index: 3 },
            roughnessFactor: .3, metallicFactor: .38 } },
    { name: 'Compound eyes / ember', doubleSided: true, extensions: { KHR_materials_unlit: {} },
        pbrMetallicRoughness: { metallicFactor: 0, roughnessFactor: 1 } },
];

const model = [];
const nodes = [{ name: 'queen', children: [] }];
const origins = [[0, 0, 0]];
function part(name, origin, parent, material = 0) {
    const id = nodes.length;
    const g = primitive(model, material);
    g.origin = origin;
    origins.push(origin);
    nodes.push({ name, translation: sub(origin, origins[parent]), mesh: model.length - 1, children: [] });
    nodes[parent].children.push(id);
    return { id, g };
}

function surface(g, rows, columns, point, pigment, { flip = false, skip, uvScale = [1, 1] } = {}) {
    const base = g.position.length / 3;
    const d = .0001;
    const faceOrder = flip ? [0, 2, 1] : [0, 1, 2];
    for (let iy = 0; iy <= rows; iy++) {
        for (let ix = 0; ix <= columns; ix++) {
            const u = ix / columns, v = iy / rows;
            const p = point(u, v);
            const du = sub(point(clamp(u + d), v), point(clamp(u - d), v));
            const dv = sub(point(u, clamp(v + d)), point(u, clamp(v - d)));
            const n = norm(cross(du, dv));
            g.position.push(...sub(p, g.origin));
            g.normal.push(...scale(n, flip ? -1 : 1));
            g.color.push(...pigment(u, v));
            g.uv.push(u * uvScale[0], v * uvScale[1]);
        }
    }
    for (let y = 0; y < rows; y++) {
        for (let x = 0; x < columns; x++) {
            if (skip?.((x + .5) / columns, (y + .5) / rows)) continue;
            const a = base + y * (columns + 1) + x;
            const ring = [a, a + 1, a + columns + 2, a + columns + 1];
            g.indices.push(...faceOrder.map(k => ring[k]), ...faceOrder.map(k => ring[[0, 2, 3][k]]));
        }
    }
}

function catmull(rows, t) {
    const n = rows.length - 1;
    const j = min(n - 1, floor(t * n));
    const a = t * n - j;
    const p0 = rows[max(0, j - 1)], p1 = rows[j], p2 = rows[j + 1], p3 = rows[min(n, j + 2)];
    return p1.map((b, i) => {
        const c = p2[i], p = p0[i], q = p3[i];
        return b + .5 * a * (c - p + a * (2 * p - 5 * b + 4 * c - q + a * (3 * b - p - 3 * c + q)));
    });
}

function tube(g, rows, color, sides = 10, divisions = (rows.length - 1) * 3, braced = false) {
    const sweep = t => catmull(rows, t);
    const start = rows[0], end = rows.at(-1);
    const axis = norm(sub(end.slice(0, 3), start.slice(0, 3)));
    const ref = abs(dot(axis, Y)) > .82 ? Z : Y;
    const frame = Array.from({ length: divisions + 1 }, (_, i) => {
        const t = i / divisions, [x, y, z, width, depth = width] = sweep(t);
        const before = sweep(max(0, t - .001)).slice(0, 3);
        const after = sweep(min(1, t + .001)).slice(0, 3);
        const dir = norm(sub(after, before));
        // Transport the first radial axis to avoid roll discontinuities on curved limbs.
        const prev = i ? null : norm(cross(ref, dir));
        return { center: [x, y, z], dir, width: max(.001, width), depth: max(.001, depth), right: prev };
    });
    for (let i = 1; i < frame.length; i++) {
        const { dir } = frame[i], prev = frame[i - 1].right;
        frame[i].right = norm(sub(prev, scale(dir, dot(dir, prev))));
    }
    surface(g, divisions, sides, (u, v) => {
        const i = min(divisions - 1, floor(v * divisions)), t = v * divisions - i;
        const a = frame[i], b = frame[i + 1];
        const right = norm(mix(a.right, b.right, t)), dir = norm(mix(a.dir, b.dir, t));
        const forward = cross(dir, right), q = TAU * u;
        const ridge = braced ? 1 + .095 * cos(q * 3 + v * 3) + .035 * cos(q * 8 + v * 11) : 1;
        return add(mix(a.center, b.center, t), add(
            scale(right, cos(q) * lerp(a.width, b.width, t) * ridge),
            scale(forward, sin(q) * lerp(a.depth, b.depth, t) * ridge)));
    }, typeof color === 'function' ? color : () => color, { uvScale: [1, braced ? 2 : 1] });
}
const joint = (p, width, depth = width) => [...p, width, depth];
const line = (g, a, b, r1, r2, color, sides = 6) => tube(g, [joint(a, r1), joint(b, r2)], color, sides, 1);

function ellipsoid(g, center, radii, color, rows = 9, cols = 15, bend = 0) {
    surface(g, rows, cols, (u, v) => {
        const q = TAU * u, t = lerp(.002, PI - .002, v);
        return add(center, [radii[0] * sin(t) * sin(q), radii[1] * (sin(t) * cos(q) + bend * cos(t)),
            radii[2] * cos(t)]);
    }, typeof color === 'function' ? color : () => color);
}

function metal(u, v) {
    const bevel = max(0, cos(TAU * (3 * u + .46 * v))) ** 10;
    const streak = max(0, sin(TAU * (6 * u + .38 * v))) ** 20;
    return mix(mix(coal, steel, .42 + .35 * sin(TAU * v)), bronze, bevel * .095 + streak * .09);
}

function collar(g, p, tangent, radius, length) {
    const dir = norm(tangent);
    tube(g, [joint(add(p, scale(dir, -length)), radius * .9), joint(p, radius),
        joint(add(p, scale(dir, length)), radius * .9)], (u, v) => mix(bronze, gold, (sin(PI * v) ** 5) * .5),
    5, 2);
}

const thorax = part('thorax', [0, 2.5, 0], 0);
const head = part('head', [0, 1.9, 1.65], thorax.id);
const abdomen = part('abdomen', [0, 1.8, -3.3], thorax.id, 1);
const armor = part('abdomen_carapace', abdomen.g.origin, abdomen.id);

// Rounded chitin lobes with raised, overlapping carapace plates.
const thoraxPoint = (u, v, lift = 0) => {
    const q = TAU * u;
    const swelling = (.77 + .26 * sin(PI * v) + .051 * sin(TAU * v * 3)) * sin(PI * clamp(v, .002, .998)) ** .37;
    const radius = swelling * (1 + .047 * cos(7 * q + 8 * v)) + lift;
    return [1.01 * sin(q) * radius, 2.49 + .84 * cos(q) * radius - .11 * v, lerp(1.37, -1.5, v)];
};
surface(thorax.g, 19, 30, thoraxPoint, metal);

function strip(g, point, from, to, start, end, rows, columns, paint = metal) {
    surface(g, rows, columns, (u, v) => {
        const t = lerp(start(u), end(u), v);
        return point(lerp(from, to, u), t, .018 + .11 * sin(PI * u) ** .45 * sin(PI * v) ** .73);
    }, paint);
}

for (const [a, b] of [[-.25, .02], [-.02, .25], [.19, .46], [.54, .81]]) {
    for (let k = 0; k < 4; k++) {
        const start = u => .075 + .209 * k + .022 * cos(TAU * u);
        const end = u => start(u) + .212 + .053 * sin(PI * u) ** 2;
        strip(thorax.g, thoraxPoint, a, b, start, end, 5, 7, (u, v) => {
            const rim = (1 - sin(PI * v)) ** 9 * .65 + (1 - sin(PI * u)) ** 10 * .38;
            return mix(metal(u, v), gold, clamp(rim));
        });
        const rim = Array.from({ length: 10 }, (_, j) => {
            const u = j / 9;
            return joint(thoraxPoint(lerp(a, b, u), end(u), .027), .018 * sin(PI * u) + .004);
        });
        tube(thorax.g, rim, (u, v) => mix(bronze, honey, .24 * sin(PI * v)), 4, 8);
    }
}
ellipsoid(thorax.g, [0, 2.04, -1.44], [.64, .48, .64], metal);
ellipsoid(thorax.g, [0, 1.87, -1.62], [.43, .37, .49], metal);
ellipsoid(thorax.g, [0, 2.08, 1.03], [.59, .54, .71], metal);
// Irregular shoulder spurs break up the smooth plates at grazing angles.
for (const side of [-1,1]) {
    for(let i=0;i<5;i++){
        const a=side*(.136+.034*cos(i*2.7)), v=.131+.16*i;
        const at=thoraxPoint(a,v,.008);
        const r=.076+.051*abs(cos(i*1.51+side));
        tube(thorax.g,[joint(at,r),joint(add(at,[side*r*.85,1.13*r,-r]),.76*r),
            joint(add(at,[side*r*2.6,2.19*r,-4.24*r]),.002)],(u,v)=>mix(coal,bronze,.16+.71*v**3),6,5,true);
    }
}
for (let i = 0; i < 50; i++) {
    const u = (random() - .5) * .66, v = .13 + .76 * random();
    const p = thoraxPoint(u, v, .09);
    line(thorax.g, p, add(p, [.1 * sin(TAU * u), .055 + .19 * random(), -.12 - .18 * random()]),
        .013 + .019 * random(), .001, mix(bronze, honey, random() * .43), 4);
}

const abdomenPoint=(u,v,lift=0)=>{
    const a=TAU*u,t=lerp(.003,PI-.003,v),s=sin(t),c=cos(t);
    const {edge,first}=membrane(u,v);
    // Keep the summit on the contact ellipsoid. Tight waist at the thorax,
    // a pear-shaped trailing lobe and heavy, soft individual flank chambers.
    const side=sin(a)**2;
    const folds=.018*sin(3*a+8*v)+.019*sin(6*a-16*v)+.009*sin(9*a+18*v);
    const lobe=.088*(1-exp(-5*edge))+.081*exp(-first)-.086;
    const r=s*(1+(.56+.44*side)*(folds+lobe)-.138*c*side) + lift;
    const x=1.86*r*sin(a)+.045*sin(t*3)*s,y=1.8+1.72*r*cos(a)-.099*c*s+.07*max(0,-cos(a))**4*r;
    const z=-3.3+2.98*c+.081*sin(3*a)*s*s;
    const d=sqrt((abs(x-.02)/.886)**1.72+(abs(z+3.78+.052-.10*x)/.482)**1.51);
    if(cos(a)<0||d>1.5)return [x,y,z];
    const sh=clamp((1.50-d)/.425);
    const rim=clamp((d-.77)/.344);
    const pole=2.567+sqrt(max(.058,1.073**2-(x-.02)**2-(z+3.78)**2));
    const shell=pole-.066+.211*rim*rim*(3-2*rim)+.011*patch(u*2,v*3)+.014*bell((d-1.108)*37);
    return [x,lerp(y,shell,sh*sh*(3-2*sh)),z];
};

// Concentrate existing rings around the cutaneous seam. Position, texture
// coordinates and the flow field use the same smooth, periodic remapping.
const focusU=u=>u-.50*wrap(u)*bell(wrap(u)/.115);
const focusV=v=>v-.55*(v-.55)*bell((v-.55)/.138)*sin(PI*v);
surface(abdomen.g,48,72,(u,v)=>abdomenPoint(focusU(u),focusV(v)),(u,v)=>flowPaint(focusU(u),focusV(v)));
for(let i=0;i<abdomen.g.uv.length;i+=2){
    abdomen.g.uv[i]=focusU(abdomen.g.uv[i]);
    abdomen.g.uv[i+1]=focusV(abdomen.g.uv[i+1]);
}

fitFlow(abdomen.g);
// Only the ventral rim remains. The dorsal surface is entirely organic.
for(const side of [-1,1]){
    const obsidian=(u,t)=>mix(mix(coal,steel,.32+.29*sin(13*u+5*t)),bronze,.13+.47*u**9+.17*t**7);
    const rim=(u,v)=>mix(bronze,honey,.06+.57*sin(TAU*u)**6);
    // A lower, open lip curling away from the luminous nursery.
    const lip=(u,t,lift=0)=>{
        const v=.24+.721*t-.033*u*sin(t*PI);
        const q=.45+.036*cos(5*t)-.051*bell(6*(t-.64))-.072*u-.064*t*t;
        return abdomenPoint(side*q,v,.016+lift+.043*sin(u*PI)*sin(t*PI)
            +.065*u**3*bell((t-.58)*6));
    };
    surface(armor.g,21,5,(u,t)=>lip(u,t),obsidian,{flip:side>0});
    tube(armor.g,Array.from({length:25},(_,j)=>joint(lip(1,j/24,.004),.012+.023*sin(j*PI/24))),rim,5,24);
    // Retain the original seeded details of the head and legs.
    for(let i=0;i<64;i++)random();
    for(let i=0;i<8;i++){
        const p=lip(.9,.22+.62*random(),.019);
        const d=.12+.34*random(),q=add(p,[side*.04,-d,-.02]);
        tube(armor.g,[joint(p,.039),joint(mix(p,q,.6),.007),joint(q,.012),joint(add(q,[0,-.045,0]),.001)],gold,5,4);
    }
}

// A partly buried eye in a depression of the same continuous abdomen surface.
const eyeRoot=[.02,2.567,-3.78],orbR=1.073;
const gate=(v,a,b)=>{const x=clamp((v-a)/(b-a));return x*x*(3-2*x)};
// The pole strips of the cornea's existing texture are occluded by the shell.
// Use that same map for the lids with a matching golden, vascular transition.
function lidPaint(u,v,sign){
    const t=v*8.15,x=2*u-1;
    const ripple=.023*patch(2*u,t)+.008*patch(6*u,2*t);
    const tissue=patch(1.7*u,1.3*t)*.46+.33*patch(4.1*u,t*2.7)+.21*patch(9*u,4*t);
    const root=gate(t+ripple,.015,.27);
    const furrow=t+.06*x*x+.014*sin(11*u+sign)+.013*tissue;
    const crease=bell((furrow-.194)*59)+.39*bell((furrow-.29)*45);
    const ridge=bell((furrow-.219)*55);
    const streak=sin(TAU*(5*u+sign*.57*t+.27*x*x+.13*sin(8*u+5*t)+.09*tissue));
    const stem=bell(streak*12)*gate(t,.04,.16);
    const fork=bell(sin(TAU*(21*u+.33*t+.31*sin(11*u+2*t)+.05*tissue))*9);
    const wax=clamp(.65+.16*tissue+.13*t-.18*crease+.10*ridge-.25*stem-.086*fork);
    const vein=gate(t,.086,.20)*bell((furrow-.36)*5.2);
    const resin=[.26+.41*wax,.026+.187*wax**1.5,.014+.092*wax**2];
    const lip=[.27+.11*tissue,.028+.01*tissue,.019];
    const wet=bell((t-.034+.007*tissue)*181)*.22;
    return add(mix(lip,resin,root*(.92-.24*vein)),scale([1,.8,.54],wet));
}

function optic(u,v){
    if(v<.13||v>.87)return lidPaint(u,min(v,1-v),v<.5?1:-1);
    const a=2.92*(u-.5),b=2.70*(v-.5);
    const x=sin(a)*orbR,z=cos(a)*sin(b)*orbR;
    const r=hypot(x,z),theta=atan2(z,x);
    const grit=patch(u*21,v*19),noise=.5*patch(6*u,5*v)+.14*grit;
    const p=r/.377+.012*noise;
    const phi=theta+.023*sin(5*theta+17*r)+.012*noise;
    const fibres=.22*sin(59*phi+cos(7*theta+11*r))+.26*sin(phi*103+2*sin(19*phi-4*r))+.18*sin(197*phi+7*r)+.12*grit;
    const corona=.42*bell((p-.64)*11)+.53*bell((p-.82)*24)+.31*bell((p-.465)*46);
    const heat=clamp(.42+corona+.56*fibres+.09*noise-.26*z-.49*gate(p,.73,.975));
    const iris=[.23+.82*heat,.031+.63*heat**2,.012+.27*heat**4];
    const voidR=hypot(x*1.65,z*.81)+.004*noise;
    const pupil=gate(voidR,.138,.152);
    let pigment=mix([.022,.009,.015],iris,pupil);
    const spark=bell((voidR-.155)*180)*.49;
    pigment=add(pigment,scale([1,.61,.20],spark));
    const edge=gate(p,.86,.992);
    pigment=mix(pigment,[.048,.008,.012],edge);
    const network=bell(sin(29*theta+18*r+1.86*noise)*9)+.37*bell(sin(17*theta-9*r+1.7*noise)*7);
    const warmth=clamp(.58+.16*noise-.79*(r-.48)+.09*sin(8*theta+15*r)-.33*network-.36*z);
    const outer=[.113+.55*warmth,.027+.21*warmth**2,.023+.112*warmth**2];
    pigment=mix(pigment,outer,gate(p,1.005,1.19));
    return pigment;
}
const corneaTexture=textures.push(png(384,384,texture(384,384,optic)))-1;
const opticMat=materials.push({name:'Lacquered blood amber',doubleSided:true,
    pbrMetallicRoughness:{baseColorTexture:{index:corneaTexture},roughnessFactor:.164,metallicFactor:.075},
    emissiveTexture:{index:corneaTexture},emissiveFactor:[.68,.46,.31]})-1;
const lidMat=opticMat;
const eyeBall=part('watcher',eyeRoot,abdomen.id,opticMat);
const polarEye=(a,b,r)=>add(eyeRoot,[r*sin(a),r*cos(a)*cos(b),r*cos(a)*sin(b)]);
surface(eyeBall.g,16,24,(u,v)=>polarEye((u-.5)*2.92,(v-.5)*2.70,orbR),()=>white,{flip:true});
for(const s of [-1,1]){
    const node=part(s===1?'lid_crown':'lid_cheek',eyeRoot,abdomen.id,lidMat);
    const pt=(u,v,lift=0)=>{
        const a=(u-.5)*2.01,q=2*u-1;
        const arc=(s===1?.421:.345)*(1-1.48*q*q)+.013*sin(u*11+1.5)+.012*sin(23*u)*q;
        const b=s*(arc+v*(1.38-arc))+.089*q-.013*q*q-.065;
        const rip=.007*sin(23*u+4*cos(11*u+v*5))+.003*sin(46*u-v*8);
        const r=orbR+(s===1?.034:.014)+(s===1?.022:.009)*bell((v-.14)*12)+.013*bell((v-.26)*13)+rip+lift;
        return polarEye(a,b,r);
    };
    surface(node.g,12,30,pt,()=>white,{flip:s===1});
    for(let i=0;i<node.g.uv.length;i+=2){
        const t=.003+.119*node.g.uv[i+1];
        node.g.uv[i+1]=s===1?t:1-t;
    }
    const before=node.g.uv.length;
    tube(node.g,Array.from({length:31},(_,j)=>joint(pt(j/30,.007,.002),.013*(.43+.56*sin(j*PI/30)))),
        ()=>white,5,30);
    for(let i=before;i<node.g.uv.length;i+=2){
        const t=node.g.uv[i+1];
        node.g.uv[i+1]=s===1?.003:.997;
        node.g.uv[i]=t;
    }
}

// Chitin spurs on the legs.
const horn = (u, v) => mix(metal(u, v), rgb(.48, .266, .119),
    .022 + .49 * v ** 3 + .19 * max(0, cos(TAU * (2 * u + .19 * v))) ** 10);
// A broad, bilobed occiput narrows toward the mouthparts. The dorsal
// seam and fine striae follow the curvature of the chitin.
const skull = (u, v, lift=0) => {
    // Place UV poles under the neck and on top, clear of the face.
    const t=TAU*u,a=lerp(.003,PI-.003,v);
    const x=sin(a)*sin(t), y=cos(a), z=cos(t)*sin(a);
    const radius=(max(.006,1-z*z))**(-.13);
    const seam=.045*bell(10*x)*max(0,y)**2;
    const r=radius*(1.-seam+.013*cos(6*t)) + lift;
    const channel=.026*bell(34*(abs(x)-.245+.115*y)) * gate(z,.71,.89) * gate(y,-.46,.06);
    return [.99*x*r*(1.-.118*z),1.955-.248*z+.815*y*r,
        1.751+(.993+lift)*z+.059*(.48-y)*max(0,z)-channel];
};
surface(head.g,28,48,skull,(u,v)=>{
    const striae=max(0,cos(TAU*(u*16+v*.45)))**5;
    return mix(metal(u,v),bronze,.031+.053*striae+.062*v**4);
},{flip:true});
// Two laterally facing compound eyes without a pupil or luminous rim.
function cells(u,v) {
    const x=(u-.5)*34,y=(v-.5)*19;
    const row=Math.round(y/.8660254),col=Math.round(x-.5*(row&1));
    let best=9,distX=0,distY=0,h=0;
    for(let i=row-1;i<=row+1;i++){
        const j=Math.round(x-.5*(i&1)),dx=x-j-.5*(i&1),dy=y-i*.8660254;
        const d=dx*dx+dy*dy;
        if(d<best){best=d;distX=dx;distY=dy;h=.5+.5*sin(i*932.7+43.1*cos(j*729.8-i*2.7));}
    }
    const edge=max(abs(distX),.5*abs(distX)+.8660254*abs(distY));
    const glaze=clamp((.51-edge)*13);
    return {dx:distX,dy:distY,h,glaze};
}
const ommatidia=textures.push(png(320,192,texture(320,192,(u,v)=>{
    const {dx,dy,h,glaze}=cells(u,v);
    const x=(u-.5)*2,y=(v-.5)*2;
    const fresnel=gate(hypot(.87*x,y),.51,.99);
    const umber=(.053+.114*h+.038*patch(u,v))*(.4+.6*glaze)*(1.-.61*fresnel);
    const glint=bell((dx+.16)*7)*bell((dy-.16)*8)*glaze*(.024+.09*h**4);
    return [.017+umber+glint,.012+umber*.51+glint,.021+.31*umber+glint];
})))-1;
const facetNormals=textures.push(png(320,192,texture(320,192,(u,v)=>{
    const {dx,dy,h,glaze}=cells(u,v);
    return norm([dx*.44*glaze,dy*.44*glaze,1]).map(z=>.5+.5*z);
})))-1;
materials[3]={name:'Smoked amber ommatidia',doubleSided:true,
    normalTexture:{index:facetNormals,scale:.32},
    pbrMetallicRoughness:{baseColorTexture:{index:ommatidia},metallicFactor:.15,roughnessFactor:.224},
    emissiveFactor:[0,0,0]};
const ocelli=part('ocelli',head.g.origin,head.id,3);
const pit=[.006,.002,.003],rust=[.179,.053,.024],edgeTint=[.57,.304,.115];
const tooth=(u,v)=>{
    const flute=clamp(.17+.55*v**1.5+.16*max(0,sin(TAU*3*u+v))**3);
    return mix([.068,.022,.013],[.906,.685,.391],flute);
};
const enamel=tooth;
const lacquer=(u,v)=>{
    const wear=clamp(.041+.054*sin(7*u+3*v)+.14*bell((v-.88)*16)+.049*patch(u*2,v));
    return mix(metal(u,v),edgeTint,wear);
};
// Short labrum, paired sockets and independent maxillary palps.
ellipsoid(head.g,[0,1.485,2.52],[.387,.19,.228],metal,9,16);
ellipsoid(head.g,[0,1.382,2.534],[.292,.13,.161],pit,6,12);
for(const [label,side] of [['l',-1],['r',1]]){
    const p=(x,y,z)=>[x*side,y,z];
    const C=p(.897,2.047,2.018),U=norm(p(.397,.021,-.918));
    const F=norm(p(.918,.047,.398)),V=scale(norm(cross(F,U)),side);
    const span=.336,depth=.262;
    const lens=(x,y,z)=>{
        const px=x*span,py=y*(1-.06*x)*depth;
        return add(C,add(scale(U,px),add(scale(V,py),scale(F,z-.051*x*x-.029*y*y))));
    };
    surface(ocelli.g,13,22,(u,v)=>{
        const a=u*2-1,b=v*2-1;
        const x=a*sqrt(1-b*b*.5),y=b*sqrt(1-a*a*.5);
        return lens(x,y,.041+.157*max(0,1-x*x-y*y)**.66);
    },()=>white,{flip:side<0});
    const socket=(u,v)=>{
        const a=TAU*u,x=cos(a),y=sin(a);
        const ridge=.023*bell((v-.42)*6)+.004*sin(23*a+v*3)*v;
        return lens(x*(.931+.54*v),y*(.904+.71*v),.049+ridge-.255*v*v);
    };
    surface(head.g,7,30,socket,(u,v)=>mix(pit,metal(u,v),clamp(.026+1.23*v)),{flip:side>0});
    for(const lip of [.14]){
        const rows=Array.from({length:29},(_,i)=>joint(socket(i/28,lip),.007+.004*sin(i*7.2)));
        tube(head.g,rows,(u,v)=>mix(pit,rust,.09+.17*cos(TAU*u)**8),4,28);
    }
    // Fine, irregularly spaced sensory hairs rooted on the head capsule.
    for(let i=0;i<38;i++){
        const u=.024+.334*((.61803399*i)%1), v=.165+.592*((.35231*i+.095*side+1)%1);
        const base=skull(u,v,-.009), hair=.06+.084*abs(sin(i*7+side));
        const axis=norm(sub(skull(u,v,.1),base));
        const tip=add(base,add(scale(axis,hair),[.011,-.014,-.74*hair]));
        line(head.g,p(...base),p(...tip),.008,.0003,mix(steel,bronze,.35),3);
    }
    const hook=part('maxilla_'+label,p(.264,1.476,2.464),head.id);
    tube(hook.g,[joint(hook.g.origin,.115),joint(p(.271,1.39,2.646),.099,.074),
        joint(p(.214,1.256,2.804),.067,.046),joint(p(.144,1.206,2.866),.036),
        joint(p(.119,1.272,2.881),.002)],lacquer,8,12,true);
    for(let i=0;i<2;i++){
        const x=.29+i*.116;
        const arc=[joint(p(.241,1.39,2.567),.047),joint(p(x,1.312,2.72),.04),
            joint(p(x+.127,1.199,2.816),.028),joint(p(x+.066,1.057+i*.09,2.99-i*.18),.018),
            joint(p(x+.019,1.045+i*.08,3.064-i*.16),.005)];
        tube(hook.g,arc,lacquer,6,11,true);
        for(let j=1;j<4;j++)ellipsoid(hook.g,arc[j].slice(0,3),Array(3).fill(arc[j][3]*1.17),metal,4,6);
    }
    for(let i=0;i<8;i++){
        const x=.038*i+.019, y=1.397+.018*sin(i*3),z=2.688-.56*x*x;
        line(head.g,p(x,y,z),p(x*1.28,y-.071-.045*abs(sin(4*i)),z+.094),.006,.0004,bronze,3);
    }
    const jaw = part('jaw_' + label, p(.64, 1.56, 2.22), head.id);
    const crease = [
        joint(jaw.g.origin, .205, .218), joint(p(.9, 1.44, 2.5), .315, .204),
        joint(p(1.17, 1.15, 2.78), .231, .188), joint(p(1.28, .84, 3.03), .204, .133),
        joint(p(1.24, .61, 3.31), .112, .076), joint(p(1.04, .46, 3.56), .065, .046),
        joint(p(.425, .46, 3.74), .003, .005),
    ];
    ellipsoid(jaw.g, jaw.g.origin, [.262, .26, .269], metal, 7, 10);
    tube(jaw.g, crease, (u, v) => {
        const flute = max(0, sin(TAU * (3 * u + .08 * v))) ** 10;
        return mix(metal(u,v),honey,.025+.182*flute+.46*v**5);
    }, 15, 23, true);
    for (let tooth = 0; tooth < 11; tooth++) {
        const t = .16 + tooth * .067;
        const [x, y, z, width] = catmull(crease, t);
        const length = (.227 + .167 * sin(PI * t)) * (1 - .45 * t) * (tooth%2 ? .55 : 1.06) * (1+.13*sin(tooth*8+side));
        tube(jaw.g, [
            [x - side * width * .59, y, z, width * .40, .1 * (1 - t)],
            [x - side * (width + length * .47), y - .02, z - .047, width * .25, .055 * (1 - t)],
            [x - side * (width + length), y - .094, z - .16, .002, .002],
        ], enamel, 6, 4);
        line(jaw.g, [x + side * width * .63, y, z], [x + side * (width + length * .81), y - .15, z - .12],
            width * .23, .002, mix(steel, bronze, .51), 4);
    }

    // Ridged cutting edges, broken by pits between the major serrations.
    for (const flank of [-1,1]) {
        const seam = Array.from({length:14}, (_,i) => {
            const t=.054+.874*i/13;
            const [x,y,z,r,h]=catmull(crease,t);
            return joint([x+side*flank*r*.584,y+h*.54,z+h*.66],.006+.026*sin(PI*t));
        });
        tube(jaw.g,seam,(u,v)=>mix(coal,bronze,.33+.38*sin(PI*u)+.19*sin(v*54)),5,14);
    }
    const antenna = part('antenna_' + label, p(.298, 2.207, 2.536), head.id);
    const arc = [
        joint(antenna.g.origin, .112), joint(p(.742, 2.716, 2.86), .075),
        joint(p(1.281, 3.31, 3.179), .071), joint(p(1.415, 3.373, 3.273), .079),
        joint(p(1.86, 3.17, 3.562), .064),
        joint(p(2.42, 2.97, 3.87), .052), joint(p(2.83, 2.73, 4.18), .043),
        joint(p(3.13, 2.29, 4.44), .032), joint(p(3.28, 1.84, 4.63), .004),
    ];
    ellipsoid(head.g, antenna.g.origin, [.146, .143, .143], lacquer);
    tube(antenna.g, arc, metal, 8, 32, true);
    for (let ring = 1; ring < 18; ring++) {
        const t = .328 + .672 * ring / 18;
        const search = catmull(arc, t);
        const center = search.slice(0, 3);
        const tangent = sub(catmull(arc, t + .001).slice(0, 3), center);
        collar(antenna.g, center, tangent, search[3] * 1.13, .016 + .005 * (1 - t));
        line(antenna.g, add(center, Y.map(a => a * search[3] * .61)), add(center, p(-.035, .12 * (1 - .55 * t), -.069)),
            .011, .001, bronze, 4);
    }
}

const legs = [
    ['front', [.86, 2.26, .78], [2.12, 2.52, 1.48], [3.25, .04, 2.72]],
    ['mid', [1.01, 2.36, -.18], [2.63, 3.06, -.53], [3.67, .04, -.05]],
    ['back', [.84, 2.23, -1.03], [2.64, 2.67, -2.36], [3.52, .04, -3.98]],
];
for (const [label, side] of [['l', -1], ['r', 1]]) {
    const mirror = ([x, y, z]) => [x * side, y, z];
    for (const [name, hp, kn, ft] of legs) {
        const hip = mirror(hp), knee = mirror(kn), foot = mirror(ft);
        const limb = 'leg_' + label + '_' + name;
        const upper = part(limb + '_upper', hip, thorax.id);
        const lower = part(limb + '_lower', knee, upper.id);
        const outer = mirror([1, 0, 0]);
        const path = [
            joint(hip, .233, .255), joint(add(mix(hip, knee, .22), [0, -.18, .01]), .289, .261),
            joint(add(mix(hip, knee, .5), [0, -.12, .02]), .239, .214),
            joint(add(mix(hip, knee, .8), [0, .035, .028]), .163, .164),
            joint(knee, .149, .134),
        ];
        tube(upper.g, path, metal, 9, 12, true);
        ellipsoid(upper.g, hip, [.30, .30, .31], metal, 6, 10);
        ellipsoid(lower.g, knee, [.20, .204, .199], metal, 6, 10);
        // Knees and shoulders have large backswept impact guards.
        tube(lower.g, [joint(add(knee, mirror([-.04,-.11,0])),.164),
            joint(add(knee, mirror([.054,.136,-.083])),.126),
            joint(add(knee, mirror([.149,.294,-.201])),.047),
            joint(add(knee, mirror([.237,.402,-.366])),.002)],horn,6,6,true);
        const shin = [
            joint(knee, .154, .145), joint(add(mix(knee, foot, .21), mirror([.085, .01, .035])), .196, .172),
            joint(add(mix(knee, foot, .5), mirror([.12, .04, -.08])), .143, .103),
            joint(add(mix(knee, foot, .77), mirror([.12, .04, -.06])), .100, .079),
            joint(add(mix(knee, foot, .94), mirror([.065, .04, -.022])), .065, .054),
            joint(foot, .023, .031),
        ];
        tube(lower.g, shin, metal, 9, 13, true);
        for (const [t, r] of [[.06, .175], [.38, .166], [.69, .129], [.87, .084]]) {
            const point = catmull(shin, t).slice(0, 3), delta = sub(foot, knee);
            collar(lower.g, point, delta, r, .038);
        }
        for (const [t, r] of [[.084, .271], [.65, .201], [.92, .172]]) {
            const point = catmull(path, t).slice(0, 3), delta = sub(knee, hip);
            collar(upper.g, point, delta, r, .038);
        }
        for (const [job, shape, spikes] of [[upper.g, path, 4], [lower.g, shin, 7]]) {
            for (let k = 0; k < spikes; k++) {
                const t = .19 + k * .65 / spikes;
                const [x, y, z, r] = catmull(shape, t);
                const anchor = add([x, y, z], scale(outer, r * .78));
                const reach = k % 2 ? .65 : 1.18;
                const tip = add(anchor, mirror([reach * (.165 + r * .72), reach * (.221 - t * .107), -.19 + t * .056]));
                tube(job, [joint(anchor, r * .48), joint(mix(anchor, tip, .47), r * .23), joint(tip, .002)],
                    (u, v) => mix(metal(u, v), gold, .32 + .3 * v), 5, 3);
                for (const slope of [-1, 1]) {
                    const spur = add([x, y, z], [0, 0, slope * r * .87]);
                    line(job, spur, add(spur, mirror([.075, .085, slope * .135])), .014, .001, bronze, 4);
                }
            }
        }
        for (const toe of [-1, 1]) {
            const outerToe = add(foot, mirror([.126, -.013, toe * .126]));
            tube(lower.g, [
                joint(add(foot, mirror([-.05, .091, -.035])), .046), joint(add(foot, mirror([.043, .034, toe * .048])), .066),
                joint(outerToe, .002),
            ], (u, v) => mix(metal(u, v), bronze, .23 + .38 * v), 7, 5);
        }
    }

    for (const front of [true, false]) {
        const pos = mirror(front ? [.57, 3.23, .09] : [.65, 3.12, -.72]);
        const name = 'wing_' + label + (front ? '_front' : '_back');
        const vein = part(name, pos, thorax.id);
        const membrane = part(name + '_membrane', pos, vein.id, 2);
        // Arched forewings envelope the dorsal ridge, shorter wings tuck against the flanks.
        const dorsal = front ? [
            [.57,3.23,.09],[.43,3.62,-.80],[.19,3.83,-1.80],[.06,3.99,-2.86],
            [.042,4.04,-3.93],[.042,3.96,-5.09],[.064,3.68,-6.12],[.098,3.22,-7.10],[.22,2.52,-7.77]
        ] : [
            [.65,3.12,-.72],[.97,3.21,-1.15],[1.29,3.32,-1.78],[1.54,3.36,-2.65],
            [1.71,3.23,-3.67],[1.84,3.11,-4.55],[1.79,2.97,-5.41],[1.67,2.64,-6.28],[1.11,2.01,-7.06]
        ];
        const edgeCurve = front ? [
            [.57,3.23,.09],[1.18,3.37,-.75],[1.78,3.42,-1.67],[2.06,3.26,-2.68],
            [2.26,3.03,-3.68],[2.31,2.92,-4.86],[2.06,2.69,-5.98],[1.25,2.46,-6.96],[.22,2.52,-7.77]
        ] : [
            [.65,3.12,-.72],[1.44,2.85,-1.13],[1.94,2.66,-1.65],[2.23,2.33,-2.30],
            [2.44,2.09,-3.16],[2.53,1.80,-4.25],[2.42,1.63,-5.21],[1.93,1.52,-6.07],[1.11,2.01,-7.06]
        ];
        const point = (u,v) => {
            const crest=catmull(dorsal,u),skirt=catmull(edgeCurve,u);
            const cut = sin(PI*(u*(front?9:7)+.09*sin(28*u+side)))**8;
            const fall = v-.085*cut*v**5;
            const curve = sin(PI*fall)*sin(PI*u);
            const p = mix(crest,skirt,fall);
            p[0]+=(front?.19:.24)*curve;
            p[1]+=(front?.24:.085)*curve;
            return mirror(p);
        };
        const gap = (u, v) => {
            const holes = front ? [[.69, .72, .089, .208], [.81, .55, .052, .148], [.51, .92, .06, .161],
                [.88, .91, .062, .16]] : [[.57, .81, .074, .11], [.77, .89, .054, .16], [.81, .58, .048, .11]];
            return holes.some(([x, y, w, h]) => ((u - x) / w) ** 2 + ((v - y) / h) ** 2 < 1);
        };
        surface(membrane.g, 14, 42, point, (u,v)=>mix([.11,.168,.23],[.96,.68,.33],.09+.18*v+.48*v**6+.23*u**3), { flip: side > 0, skip: gap });
        function strand(uv, start, end, steps, tint = gold) {
            const trace = Array.from({ length: steps + 1 }, (_, i) => {
                const t = i / steps;
                return joint(point(...uv(t)), lerp(start, end, t));
            });
            tube(vein.g, trace, (u, v) => mix(bronze, tint, .09 + .24 * cos(TAU * u) ** 6), 3, steps);
        }
        strand(t => [t, 0], .080, .012, 36, honey);
        strand(t => [t, 1], .034, .008, 47);
        for (const [span, chord, r] of [[1, .30, .036], [.91, .72, .028], [.75, .95, .023], [.51, .96, .019]]) {
            strand(t => [t * span, chord * sin(PI * t * .56) + .17 * sin(PI * t)], r, .007, 22, honey);
        }
        for (let j = 0; j < 9; j++) {
            const u = .19 + j * .077;
            strand(t => [u + .114 * t + .035 * sin(PI * t), t], .008, .004, 6);
            if (j % 2 === 0) {
                strand(t => [u + .05 + .069 * t, .36 + .61 * t], .008, .004, 5);
            }
        }
        // Hairlike trailing spurs.
        for (let j = 0; j < 16; j++) {
            const u = .19 + j * .048;
            const base = point(u, .975);
            line(vein.g, base, add(base, mirror([.033, -.079 - .213 * random(), -.032 - .065 * random()])),
                .017, .001, mix(bronze, honey, .45), 4);
        }
    }
}

for(const g of model)g.packedColor=true;
for (const node of nodes) if (!node.children.length) delete node.children;
for(const g of model)if(g.color.some(x=>x<0||x>1||!Number.isFinite(x)))throw Error('Vertex colour outside [0,1]'); const triangles = model.reduce((total, g) => total + g.indices.length / 3, 0);
if (model.length > 39 || triangles > 59_999) throw Error(`Queen budget exceeded: ${triangles} triangles in ${model.length} primitives`);
for (const { position, normal, indices } of model) {
    if (position.some(x => !Number.isFinite(x)) || normal.some(x => !Number.isFinite(x))
        || indices.some(i => i < 0 || i * 3 >= position.length)) throw Error('Invalid queen mesh');
}
writeGlb('amber-queen',model,materials,textures,{nodes,scenes:[{nodes:[0]}]});
console.log(`Amber Queen: ${triangles.toLocaleString('en-US')} triangles, ${model.length} rigid primitives, ${nodes.length} nodes`);
