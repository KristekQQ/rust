// Run node examples/thalassa/gear.mjs to regenerate the equipment and character models.
// Coordinates are meters, +Y up. Warden stands at the origin facing +Z,
// at 7 m to the halo. The rear weak spot is at [0, 5.55, -0.75].
// Hand models have their grip at the origin. Blades and pistol point down -Z.
// Shield outer face points -Z and its decorated inner face points +Z.
// The two infantry models stand at the origin facing +Z.
import { readFileSync,writeFileSync } from 'node:fs';
import {motionClips,swordAxis,swordSide} from './mocap.mjs';
import { PNG } from 'pngjs';
import {bladeFinish,shieldFinish} from './forge.mjs';

// Pack only the character's own tile in each GLB. Keep the original atlas for
// the HUD, and copy texels losslessly into the GLB with no remapping of colours.
const atlas=PNG.sync.read(readFileSync(new URL('portraits.png',import.meta.url)));
if(atlas.width!==2172 || atlas.height!==724)throw Error('Expected three 724px portrait tiles');
const bodies=PNG.sync.read(readFileSync(new URL('armour.png',import.meta.url)));
if(bodies.width!==1536||bodies.height!==1024)throw Error('Expected three 512x1024 armour tiles');
const tileWidth=1236,tileHeight=1024;
const tiles=[0,1,2].map(index=>{
    const tile=new PNG({width:tileWidth,height:tileHeight});
    PNG.bitblt(atlas,tile,index*724,0,724,724,0,0);
    PNG.bitblt(bodies,tile,index*512,0,512,1024,724,0);
    // Distant guards only need a small mip. Average in linear space to
    // preserve fine gold highlights. The throne can be approached, so it
    // retains the same full-resolution face as the standing king.
    const mip=new PNG({width:tileWidth/4,height:tileHeight/4});
    for(let y=0;y<mip.height;y++)for(let x=0;x<mip.width;x++){
        const dest=(y*mip.width+x)*4;
        for(let c=0;c<3;c++){
            let sum=0;
            for(let j=0;j<4;j++)for(let i=0;i<4;i++){
                sum+=(tile.data[((4*y+j)*tileWidth+4*x+i)*4+c]/255)**2.2;
            }
            mip.data[dest+c]=Math.round(255*(sum/16)**(1/2.2));
        }
        mip.data[dest+3]=255;
    }
    return {full:PNG.sync.write(tile,{colorType:2}),far:PNG.sync.write(mip,{colorType:2})};
});


const tau = Math.PI * 2;
const {sin, cos} = Math;
const steel = [0.105, 0.127, 0.15];
const dark = [0.038, 0.048, 0.062];
const silver = [0.45, 0.49, 0.53];
const gold = [0.61, 0.32, 0.105];
const brass = [0.31, 0.14, 0.065];
const bright = [0.89, 0.54, 0.21];
const burgundy = [0.29, 0.021, 0.042];
const leather = [0.071, 0.028, 0.022];
const amber = [1, 0.39, 0.024];
const hot = [1, 0.83, 0.37];
const red = [0.86, 0.018, 0.028];
const add = (a,b) => a.map((v,i)=>v+b[i]);
const sub = (a,b) => a.map((v,i)=>v-b[i]);
const scale = (v,s) => v.map(x=>x*s);
const dot = (a,b) => a.reduce((r,v,i)=>r+v*b[i],0);
const cross = (a,b) => [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const length = v => Math.hypot(...v);
const unit = v => scale(v,1/length(v));
const mix = (a,b,t) => add(scale(a,1-t),scale(b,t));

const metal = 0, cloth = 1, glow = 2;
let groups, bones, skinBinding;

const pelvis=1, chest=2, head=3;
const limbBones=[
    {hip:4,knee:5,ankle:6,shoulder:7,elbow:8,hand:9},
    {hip:10,knee:11,ankle:12,shoulder:13,elbow:14,hand:15}
];

function bone(index,name,parent,position){
    bones[index]={name:'Thalassa.'+name,parent,position};
}

function rigidSkin(joint){
    skinBinding={first:joint};
}

function blendSkin(first,second,start,end){
    const axis=sub(end,start);
    const extent=dot(axis,axis);
    skinBinding={first,second,weight(point){
        const t=Math.max(0,Math.min(1,dot(sub(point,start),axis)/extent));
        return t*t*(3-2*t);
    }};
}

function appendSkin(group,point){
    if(!skinBinding)return;
    const {first,second,weight}=skinBinding;
    const t=weight?weight(point):0;
    // Joint accessors index the skin's joint list, which starts at node 1.
    group.joints.push(first-1,second===undefined?0:second-1,0,0);
    group.weights.push(1-t,t,0,0);
}

function face(color, material, points, outward) {
    const raw = cross(sub(points[1],points[0]),sub(points[2],points[0]));
    if (length(raw)<1e-10) return;
    let normal = unit(raw);
    if (outward && dot(normal,outward)<0) {
        points = points.slice().reverse();
        normal = scale(normal,-1);
    }
    const group = groups[material];
    const start = group.positions.length/3;
    for (const point of points) {
        group.positions.push(...point);
        group.normals.push(...normal);
        group.colors.push(...color.map(v=>Math.max(0, Math.min(1, v))));
        appendSkin(group,point);
    }
    for (let i=2;i<points.length;i++) group.indices.push(start,start+i-1,start+i);
}

function shell(rings, color, sides=10, material=metal, spin=0) {
    // Each ring is an axis-aligned ellipse [x,y,z,rx,rz].
    const points = rings.map(([x,y,z,rx,rz])=>Array.from({length:sides},(_,i)=>{
        const angle=i*tau/sides+spin;
        return [x+sin(angle)*rx,y,z+cos(angle)*rz];
    }));
    const first=rings[0], last=rings.at(-1), direction=Math.sign(last[1]-first[1]);
    face(color,material,points[0],[0,-direction,0]);
    face(color,material,points.at(-1),[0,direction,0]);
    for (let r=1;r<rings.length;r++) for (let i=0;i<sides;i++) {
        const j=(i+1)%sides, angle=(i+.5)*tau/sides+spin;
        const shade=0.87+((i*3+r*5)%9)*0.024;
        face(scale(color,shade),material,[points[r-1][i],points[r-1][j],points[r][j],points[r][i]],
            [sin(angle),0,cos(angle)]);
    }
}

function rod(a,b,ra,rb,color,sides=8,material=metal,aspect=1,capped=true) {
    // Circular cross sections normal to the line from a to b.
    const axis=unit(sub(b,a));
    const u=unit(cross(Math.abs(axis[1])>.95?[0,0,1]:[0,1,0],axis));
    const v=cross(axis,u);
    const loop=(p,r)=>Array.from({length:sides},(_,i)=>{
        const angle=(i+.5)*tau/sides;
        return add(p,add(scale(u,r*cos(angle)),scale(v,r*sin(angle)*aspect)));
    });
    const first=loop(a,ra), last=loop(b,rb);
    if(capped){
        face(color,material,first,scale(axis,-1));
        face(color,material,last,axis);
    }
    for(let i=0;i<sides;i++) {
        const j=(i+1)%sides;
        const outward=sub(mix(first[i],first[j],.5),a);
        face(scale(color,.89+((i*5)%7)*.03),material,[first[i],first[j],last[j],last[i]],outward);
    }
}

function plate(outline,z,depth,color,edge=gold,material=metal,bevel=.13) {
    // Convex plate in XY, inset front and back to leave visible bevels.
    const center=scale(outline.reduce(add),1/outline.length);
    const edgeLoop=outline.map(([x,y])=>[x,y,z]);
    for(const side of [-1,1]) {
        const inset=outline.map(p=>[...mix(p,center,bevel),z+side*depth/2]);
        face(color,material,inset,[0,0,side]);
        for(let i=0;i<inset.length;i++) {
            const j=(i+1)%inset.length;
            face(edge,material,[edgeLoop[i],edgeLoop[j],inset[j],inset[i]],[0,0,side]);
        }
    }
}

function disc(x,y,z,r,depth,color,sides=16) {
    rod([x,y,z-depth/2],[x,y,z+depth/2],r,r,color,sides);
}

function circle(x,y,z,r,width,color,sides=20) {
    for(let i=0;i<sides;i++) {
        const point=(n,d)=>[x+sin(n*tau/sides)*d,y+cos(n*tau/sides)*d,z];
        face(color,metal,[point(i,r),point(i+1,r),point(i+1,r-width),point(i,r-width)],[0,0,1]);
    }
}

function sun(x,y,z,r,side=1) {
    disc(x,y,z,r*.27,r*.12,brass);
    disc(x,y,z+side*r*.06,r*.21,r*.095,bright,12);
    for(let i=0;i<16;i++) {
        const a=i*tau/16, len=i%2?r*.7:r;
        const point=(angle,d)=>[x+sin(angle)*d,y+cos(angle)*d,z];
        face(i%2?gold:bright,metal,[point(a-.11,r*.25),point(a+.11,r*.25),point(a,len)],[0,0,side]);
    }
}

function crack(points, width) {
    for(let i=1;i<points.length;i++) {
        rod(points[i-1],points[i],width,width*.82,amber,5,glow);
        const outer=[0,0,-width*.7];
        rod(add(points[i-1],outer),add(points[i],outer),width*.44,width*.31,hot,5,glow);
    }
}

function ridgeBlade(baseA, baseB, tip, spine, left, right, reverse=dark) {
    face(left,metal,[baseA,spine,tip],[0,0,1]);
    face(right,metal,[spine,baseB,tip],[0,0,1]);
    face(reverse,metal,[baseA,baseB,tip],[0,0,-1]);
    face(reverse,metal,[baseA,baseB,spine],[0,-1,0]);
}

function ironCrown(shift,far=false){
    const steps=far?6:14;
    const at=(u,v,d)=>[(u-373)*.00396,shift+6.11+(286-v)*.00392,d];
    shell([[0,5.48+shift,-.04,.45,.46],[0,6.12+shift,-.05,.708,.606],
        [0,6.48+shift,-.044,.736,.567],[0,6.82+shift,-.096,.46,.472]],
        [.013,.014,.021],far?8:14);
    armourPanel(at,[[140,207,546,.512,.125],[184,171,567,.629,.114],
        [222,187,571,.704,.173],[271,183,563,.698,.158],
        [318,213,536,.721,.193],[377,241,507,.772,.32],
        [426,290,469,.795,.471],[466,334,416,.846,.703],
        [520,371,376,.961,.934]],steps,.025);
    for(const s of [-1,1]){
        const side=(u,v,d)=>at(373+s*(u-373),v,d);
        armourPanel(side,[[155,520,529,.327,.218],[201,468,594,.448,.115],
            [254,491,591,.437,.116],[306,490,545,.414,.273],
            [380,468,493,.536,.409],[438,453,456,.634,.622]],far?3:6);
        for(const [u,v,w] of [[448,-40,30],[516,15,37],[568,62,28],[601,132,22]]){
            tine(side,[[u-42,208,.516,w,.091],[u-25,161,.512,w*.79,.09],
                [u-6,v+47,.428,w*.42,.056],[u+18,v,.31,1,.005]],far);
        }
        // Rear teeth keep the crown silhouette as the player grapples past it.
        for(let i=0;i<3;i++){
            const t=i*.18;
            ridgeBlade([s*(.23+t),6.31+shift,-.45],[s*(.46+t),6.32+shift,-.335],
                [s*(.39+t*1.67),7.31+shift-.58*t,-.55+t],[s*(.425+t),6.68+shift,-.33],gold,brass);
        }
    }
    tine(at,[[373,186,.651,32,.114],[373,131,.643,31,.103],[373,67,.581,18,.065],
        [373,3,.43,9,.025],[373,-51,.389,1,.002]],far);
}

const KING=3.36;
// Optional authoring mode for the separate attack showcase. Running with
// --staff and --sword each write only their respective showcase variants.
const duelistBuild=process.argv.includes('--duelist');
const separate=process.argv.includes('--separate');
const staffBuild=process.argv.includes('--staff');
const swordBuild=process.argv.includes('--sword');
const showcase=staffBuild||swordBuild||duelistBuild||separate;
if(staffBuild&&swordBuild)throw Error('Choose one attack showcase weapon');
function starscepter([a,b]){
    const up=unit(sub(b,a)),side=unit(cross(up,[0,0,1])),front=cross(side,up);
    const pos=(h,r=0,t=0)=>add(b,add(scale(up,h),add(scale(side,r*cos(t)),scale(front,r*sin(t)))));
    const foot=-Math.hypot(...sub(b,a))-.41;
    rod(pos(foot),pos(.48),.022,.028,dark,12);
    for(let i=0;i<17;i++){
        const d=foot+.045+(.39-foot)*i/16;
        rod(pos(d),pos(d+.018),.028,.027,i%3?brass:bright,9);
    }
    rod(pos(foot-.13),pos(foot),.002,.048,gold);
    rod(pos(.41),pos(.49),.046,.072,gold,9);
    for(let j=0;j<6;j++){
        const t=tau*j/6;
        const x=pos(.575,.147,t),y=pos(.7,.117,t+.35);
        rod(pos(.48),x,.04,.027,bright,6);
        rod(x,y,.026,.019,brass,6);
        rod(y,pos(.788,.052,t+.57),.019,.001,gold,6);
        rod(x,pos(.635,.173,t),.021,.001,silver,5);
    }
    rod(pos(.502),pos(.62),.001,.085,[.23,.9,1],7,glow);
    rod(pos(.62),pos(.745),.085,.001,[.8,1,1],7,glow);
}
function greatsword([left,right],hunter){
    const shaft=unit(sub(right,left));
    const edge=unit(cross(shaft,[0,0,1]));
    const normal=cross(edge,shaft);
    const point=(x,h,d=0)=>add(right,add(scale(edge,x),add(scale(shaft,h),scale(normal,d))));
    const trim=hunter?[.62,.49,.28]:bright;
    const enamel=hunter?[.03,.22,.24]:burgundy;
    const crystal=hunter?[.18,.79,.78]:[.86,.19,.09];
    const pommel=-length(sub(right,left))-.083;
    rod(point(0,pommel),point(0,.115),.029,.027,leather,12,cloth);
    // Flattened tang collar, wrapped grip and a fluted wheel pommel.
    for(let i=0;i<13;i++){
        const h=pommel+.024+i*(.07-pommel)/13;
        rod(point(0,h),point(0,h+.009),.033,.032,i%5===0?brass:enamel,10);
    }
    for(const h of [pommel+.006,.074,.119,.182]){
        rod(point(0,h-.008),point(0,h+.008),.041,.039,trim,10);
    }
    rod(point(0,pommel-.052),point(0,pommel-.036),.008,.044,brass,10);
    rod(point(0,pommel-.036),point(0,pommel-.01),.044,.052,trim,10);
    rod(point(0,pommel-.01),point(0,pommel+.008),.052,.035,brass,10);
    for(const side of [-1,1]){
        const quillon=[[.025,.123,.039],[.076,.125,.032],[.139,.112,.025],
            [.179,.123,.020],[.204,.155,.018],[.216,.181,.004]];
        for(let i=1;i<quillon.length;i++){
            const [a,h,ra]=quillon[i-1],[b,k,rb]=quillon[i];
            rod(point(side*a,h),point(side*b,k),ra,rb,i%2?trim:gold,8);
            for(const f of [-1,1]){
                const z0=f*(ra*.93),z1=f*(rb*.93);
                rod(point(side*a,h,z0),point(side*b,k,z1),.005,.004,brass,5);
            }
        }
        rod(point(side*.195,.145),point(side*.203,.16),.025,.023,trim,8);
        const dir=scale(normal,side);
        for(const [h,r,d] of [[.135,.045,.039],[pommel-.019,.028,.047]]){
            rod(point(0,h,side*d),point(0,h,side*(d+.009)),r,r*.75,brass,8);
            rod(point(0,h,side*(d+.009)),point(0,h,side*(d+.021)),r*.67,r*.24,crystal,6);
            const rays=[[0,.038],[-.022,0],[0,-.038],[.022,0]];
            for(let i=0;i<4;i++){
                const [x,y]=rays[i],[u,v]=rays[(i+1)%4];
                face(trim,metal,[point(x,h+y,side*(d+.012)),point(u,h+v,side*(d+.012)),
                    add(point(0,h,side*(d+.023)),scale(dir,.002))],dir);
            }
        }
    }

    // Seven points across each section form the hard bevels and recessed fuller.
    const sections=[[.171,.047,.024,.021],[.214,.073,.025,.021],[.258,.075,.025,.015],
        [.309,.062,.025,.013],[.74,.063,.021,.011],[.913,.053,.017,.012],
        [.979,.041,.013,.013],[1.16,0,0,0]];
    const shades=[silver,[.21,.26,.31],[.096,.125,.16],[.27,.32,.38],
        [.096,.125,.16],[.21,.26,.31],silver];
    for(const side of [-1,1]){
        const rings=sections.map(([h,w,d,groove])=>
            [[-1,0],[-.67,d],[-.24,d],[-.12,groove],[.12,groove],[.24,d],[.67,d],[1,0]]
                .map(([x,z])=>point(x*w,h,z*side)));
        for(let i=1;i<rings.length;i++)for(let j=0;j<7;j++){
            const a=rings[i-1],b=rings[i];
            const strip=[a[j],a[j+1],b[j+1]];
            // Adjacent vertices converge to a single tip on the standalone blade.
            if(!separate||i!==rings.length-1)strip.push(b[j]);
            face(shades[j],metal,strip,scale(normal,side));
        }
        // Inlaid lozenges between the ricasso and the fuller, on both faces.
        for(let i=0;i<6;i++){
            const h=.285+i*.055;
            const faceDepth=side*(.026-(h-.285)*.009);
            for(const x of [-1,1]){
                face(i%2?trim:brass,metal,[
                    point(x*.018,h-.013,faceDepth),point(x*.028,h,faceDepth),
                    point(x*.018,h+.018,faceDepth),point(x*.014,h,faceDepth),
                ],scale(normal,side));
            }
        }
    }
}
function royalAxe(hands,seated,far) {
    const dir=seated?[0,1,0]:unit(sub(hands[1],hands[0]));
    const a=seated?[hands[1][0],.02,hands[1][2]]:add(hands[0],scale(dir,-.26));
    const b=add(hands[1],scale(dir,.394));
    rod(a,b,.027,.028,leather,far?6:9);
    for(let i=0;i<8;i++){
        const t=i*.131;
        rod(mix(a,b,t),mix(a,b,t+.018),.032,.032,i%2?brass:gold,far?5:8);
    }
    const edge=unit(cross(dir,[0,0,1]));
    const axis=(t,x,z)=>add(add(add(b,scale(dir,t)),scale(edge,x)),[0,0,z]);
    rod(axis(-.14,0,0),axis(.148,0,0),.059,.033,gold,8);
    for(const sign of [-1,1]){
        const outline=[[.064,.113],[.166,.149],[.27,.222],[.332,.115],[.351,.014],[.31,-.129],[.23,-.241],[.126,-.286]];
        // Repeat the cuirass engraving inside the sharpened silver edge.
        for(const f of [-1,1])relief([0,1],outline.length-1,(q,t)=>{
            const [w,h]=outline[Math.round(t*(outline.length-1))];
            return [axis(-.02*(1-q)+h*.92*q,sign*w*.92*q,f*(.046-.028*q)),
                724+centres[2]-1024+q*w*161,310-q*h*210,.85];
        },1,true);
        for(let i=1;i<outline.length;i++){
            const vertex=(j,k,z)=>axis(outline[j][1]*k,sign*outline[j][0]*k,z);
            for(const f of [-1,1]){
                face(silver,metal,[vertex(i-1,1,0),vertex(i,1,0),vertex(i,.92,f*.018),vertex(i-1,.92,f*.018)],[0,0,f]);
                if(!far)rod(vertex(i-1,.79,f*.025),vertex(i,.79,f*.025),.006,.006,gold,4);
            }
        }
    }
    sun(b[0],b[1],b[2]+.065,.07);
}
// The leather core closes the ends of the overlapping finger plates. Coordinates are
// hand-local so all three grips use the same curled finger construction.
function gauntlet(side,slot){
    const shield=slot==='shield',pistol=slot==='pistol';
    const place=([x,y,z])=>shield?[z-.032,-side*x,.041+y]:
        pistol?[x,-.024-z,.059+y+.32*z]:[side*x,y,z];
    const leatherBlack=[.018,.012,.017],knuckle=[.081,.095,.135];
    const segment=(a,b,r,t,c,n=7,capped=false)=>rod(place(a),place(b),r,t,c,n,metal,1,capped);
    segment([-.021,-.021,-.013],[-.021,-.027,.085],.043,.044,leatherBlack,10,true);
    for(let i=0;i<4;i++){
        const z=-.009+i*.024, lift=.006*sin((i+1)*.84);
        const a=[-.036,.018,z],b=[-.013,.038+lift,z-.002],c=[.022,.035+lift,z];
        const d=[.042,.016,z+.001],e=[.038,-.012,z+.003],f=[.018,-.028,z+.005];
        for(const [u,v] of [[a,b],[b,c],[c,d],[d,e],[e,f]])segment(u,v,.013,.012,leatherBlack,6,v===f);
        segment(mix(a,b,.14),b,.014,.016,blued);
        segment(b,c,.016,.014,knuckle);
        segment(c,d,.014,.012,blued);
        segment(mix(d,e,.06),mix(d,e,.87),.013,.012,knuckle);
        segment(e,f,.011,.01,blued,6,true);
        // Rolled cuffs across the fingers, with black seams between plates.
        segment(mix(a,b,.78),b,.0165,.0165,aged,7);
        segment(mix(b,c,.79),mix(b,c,.91),.015,.015,bright,7);
        const ridge=[.001,.055+lift,z];
        segment([-.017,.051+lift,z-.004],ridge,.0026,.003,gold,5);
        segment(ridge,[.019,.048+lift,z-.004],.003,.0026,gilt,5);
    }
    // Thumb folds back over the forefinger. The wrist follows the grip,
    // leaving the housing and the muzzle sight unobstructed.
    const thumb=[[-.04,-.015,.072],[-.051,.012,.042],[-.04,.048,.009],[-.013,.054,-.009]];
    for(let i=1;i<thumb.length;i++){
        const a=thumb[i-1],b=thumb[i];
        segment(a,b,.022,.019,leatherBlack,7,true);
        segment(mix(a,b,.08),mix(a,b,.87),.023,.021,i===2?knuckle:blued);
        segment(mix(a,b,.71),mix(a,b,.83),.023,.022,brass);
    }
    const a=shield?[-.035,-.028,.105]:pistol?[.012,-.056,.127]:[side*.009,-.038,.1];
    const b=shield?[-.169,-.224,.218]:pistol?[.076,-.294,.213]:[side*.045,-.061,.36];
    const palm=place([-.007,-.027,.068]);
    rod(palm,a,.046,.054,leatherBlack,10);
    rod(a,b,.053,.069,burgundy,10,cloth,1.05);
    // Overlap four vambrace lames. The exposed lip dips over the next
    // plate at the centre, with a bright edge and a recessed black channel.
    const axis=unit(sub(b,a));
    const across=unit(cross(axis,shield||pistol?[0,0,1]:[0,1,0]));
    const out=cross(across,axis);
    const count=16;
    const ring=(i,t,r,drop)=>{
        const angle=i*tau/count;
        const crest=Math.max(0,cos(angle));
        const shape=1+.088*crest**12;
        const path=add(scale(across,sin(angle)),scale(out,cos(angle)));
        return add(mix(a,b,t+drop*crest**6),scale(path,r*shape));
    };
    for(let i=0;i<4;i++){
        const t=i*.211,u=.055+i*.004;
        const profile=[[0,u,.005],[.027,u+.003,.006],[.112,u+.005,.022],
            [.133,u+.006,.036],[.148,u+.009,.042],[.173,u+.009,.046],[.181,u+.001,.05]];
        const finish=[steel,blued,dark,aged,i%2?brass:gold,leatherBlack];
        for(let k=1;k<profile.length;k++)for(let j=0;j<count;j++){
            const p=(which,n)=>{
                const [f,r,d]=profile[which];
                return ring(n,t+f,r,d);
            };
            const quad=[p(k-1,j),p(k-1,j+1),p(k,j+1),p(k,j)];
            const shade=.68+.29*cos(j*2.7)+.23*sin(j*4);
            face(scale(finish[k-1],shade+.19),metal,quad,sub(quad[0],mix(a,b,t)));
        }
        for(const s of [-1,1]){
            const p=ring(s,t+.045,u+.005,0);
            rod(p,add(p,scale(out,.003)),.004,.003,gilt,5);
        }
    }
    if(shield){
        // Raised backplate over the palm and knuckles of the shield hand.
        const crown=[-.018,-.003,.146];
        const outline=[[-.067,-.024,.122],[-.046,.009,.126],[-.016,.031,.123],
            [.026,.02,.095],[.051,-.017,.084],[.012,-.054,.103],[-.037,-.055,.128]];
        for(let i=0;i<outline.length;i++){
            const p=outline[i],q=outline[(i+1)%outline.length];
            face(i%2?steel:blued,metal,[p,q,crown],[0,0,1]);
            rod(p,q,.003,.003,brass,5);
        }
        jewel(crown,[1,0,0],[0,1,0],.012,ruby);
    }

}

function shield(){
    const sides=32;
    const ring=(r,z,i)=>[sin(i*tau/sides)*r,cos(i*tau/sides)*r,z];
    const profile=[[0,-.084],[.072,-.075],[.173,-.053],[.208,-.033],[.22,-.019],
        [.22,-.003],[.214,.008],[.208,.011],[.201,.008],[.198,.001],[.184,-.006],[.088,-.032],[0,-.039]];
    const colors=[steel,blued,burgundy,brass,aged,gold,gilt,blued,gold];
    for(let p=1;p<profile.length;p++)for(let i=0;i<sides;i++){
        const [r0,z0]=profile[p-1], [r1,z1]=profile[p];
        const points=[ring(r0,z0,i),ring(r1,z1,i),ring(r1,z1,i+1),ring(r0,z0,i+1)];
        const a=r0===0?points.slice(0,3):r1===0?[points[0],points[1],points[3]]:points;
        if(p<=colors.length){
            face(scale(colors[p-1],.86+(i%5)*.04),metal,a,[0,0,p>5?1:-1]);
        }else{
            const g=groups[paint],first=g.positions.length;
            face([1,1,1],paint,a,[0,0,1]);
            for(let k=first;k<g.positions.length;k+=3)g.uv.push(.5+g.positions[k]/.44,.5+g.positions[k+1]/.44);
        }
    }
    sun(0,0,-.088,.142,-1);
    circle(0,0,-.098,.097,.007,brass,sides);
    for(let i=0;i<sides;i+=2){
        const p=ring(.205,.012,i);
        disc(...p,.005,.006,bright,6);
        if(i%8===0){
            const r=ring(.17,.001,i),a=tau*i/sides;
            jewel(r,[cos(a),-sin(a),0],[sin(a),cos(a),0],.014,ruby);
        }
    }
    for(const x of [-.076,.076]){
        disc(x,0,-.019,.025,.026,brass,10);
        rod([x,0,-.007],[x,0,.041],.015,.012,steel,8);
    }
    rod([-.081,0,.041],[.081,0,.041],.015,.015,leather,8);
    for(const s of [-1,1])rod([s*.081,0,.041],[s*.054,0,.041],.019,.018,gold,10);
    gauntlet(-1,'shield');
}

const blued=[.035,.051,.081],aged=[.31,.135,.037],gilt=[.98,.65,.251];
const ruby=[1,.041,.013],frost=[.026,.722,1];

// Faceted cabochon and gold bezel. The front follows the socket normal.
function jewel(origin,right,up,r,gem){
    const normal=unit(cross(right,up));
    const at=(a,d,h)=>add(origin,scale(add(add(scale(right,sin(a)*d),scale(up,cos(a)*d*1.35)),scale(normal,h)),r));
    const rings=[[1.24,0],[1.08,.22],[.91,.2],[.59,.52],[0,.76]];
    for(let i=0;i<8;i++){
        const a=tau*i/8,b=tau*(i+1)/8;
        for(let j=1;j<rings.length;j++){
            const v=rings[j-1],w=rings[j];
            const color=j<3?(j===1?aged:gilt):fadeGem(gem,i,j);
            const quad=[at(a,...v),at(b,...v),at(b,...w)];
            if(w[0])quad.push(at(a,...w));
            face(color,j<3?metal:glow,quad,normal);
        }
    }
}
function fadeGem(gem,i,j){
    if(j===4&&i===7)return mix(gem,[1,.97,.85],.76);
    return scale(gem,(j===3?.46:.87)+.27*cos(i*2.35));
}

// A pair of swept, fluted quillons. The outer one is longer, the inner
// one leaves the central sight line clear. Each section is closed below.
function guardWing(side,outside,gem){
    const sign=outside?side:-side;
    const length=outside?1:.78;
    const rows=[[.016,-.126,.034,.027],[.049,-.128,.027,.025],
        [.086,-.14,.021,.022],[.112,-.17,.016,.018],
        [.128,-.203,.011,.013],[.143,-.236,.001,.002]];
    const p=([x,z,w,d],u,h)=>[sign*x*length,d*h,z+w*u+(outside?0:(-.126-z)*.33)];
    const cuts=[[-1,0],[-.81,.67],[-.54,.8],[-.38,.69],[.32,.78],[.51,1],[.78,.74],[1,0]];
    const colors=[gilt,aged,bright,blued,gold,brass,gilt];
    for(let i=1;i<rows.length;i++){
        const a=rows[i-1],b=rows[i];
        for(const y of [-1,1])for(let j=1;j<cuts.length;j++){
            const [u,h]=cuts[j-1],[v,k]=cuts[j];
            face(colors[j-1],metal,[p(a,u,h*y),p(a,v,k*y),p(b,v,k*y),p(b,u,h*y)],[0,y,0]);
        }
        if(i<5)for(const y of [-1,1]){
            face(gem,glow,[p(a,-.2,.82*y),p(a,-.09,.84*y),p(b,-.09,.84*y),p(b,-.2,.82*y)],[0,y,0]);
        }
    }
    // A shorter, separate feather curls around the first.
    const tip=[sign*.119*length,.002,-.092];
    for(const y of [-1,1]){
        const a=[sign*.021,.012*y,-.128],b=[sign*.092*length,.012*y,-.13];
        const c=[sign*.066*length,.021*y,-.105],d=[sign*.034,.012*y,-.091];
        const spine=[sign*.077*length,.024*y,-.117];
        for(const [f,g,col] of [[a,b,brass],[b,tip,gilt],[tip,c,aged],[c,d,gold],[d,a,blued]]){
            face(col,metal,[f,g,spine],[0,y,0]);
        }
    }
}

function blade(side) {
    const crimson=side<0,gem=crimson?ruby:frost;
    rod([0,0,-.139],[0,0,.219],.025,.024,leather,12);
    for(let i=0;i<8;i++){
        const z=.079+i*.018;
        rod([0,0,z],[0,0,z+.012],.026,.027,i%3?burgundy:aged,10);
    }
    rod([0,0,.213],[0,0,.247],.036,.025,gold,10);
    for(const outside of [true,false])guardWing(side,outside,gem);
    // Tapered ferrule and stacked rosette beside the base of the blade.
    for(const [a,b,r,t,color] of [[-.096,-.11,.029,.037,gold],[-.11,-.145,.037,.039,blued],
        [-.145,-.158,.039,.037,bright],[-.158,-.19,.037,.034,aged],[-.19,-.198,.035,.034,gilt]]){
        rod([0,0,a],[0,0,b],r,t,color,12,metal,.78);
    }
    for(const y of [-1,1]){
        const center=[0,y*.035,-.134];
        for(let i=0;i<10;i++){
            const a=tau*i/10;
            const at=(angle,r,h)=>[sin(angle)*r,h*y,-.134+cos(angle)*r*1.22];
            const t=at(a,i%2?.04:.053,.028);
            face(i%2?aged:gold,metal,[at(a-.28,.021,.037),at(a,.026,.041),t],[0,y,0]);
            face(gilt,metal,[at(a,.026,.041),at(a+.28,.021,.037),t],[0,y,0]);
        }
        jewel(center,[1,0,0],[0,0,-y],.021,gem);
    }
    // [local Z, half width, ridge height, lateral offset]. The tip and
    // pivot keep their original reach in the game's metre-based space.
    const sections=crimson?[[-.17,.032,.011,0],[-.225,.044,.012,0],[-.3,.039,.011,-.001],
        [-.53,.036,.01,-.007],[-.74,.032,.009,-.018],[-.9,.026,.007,-.034],
        [-.98,.016,.004,-.046],[-1.038,.0005,.0003,-.059]]:
        [[-.17,.032,.011,0],[-.225,.044,.012,0],[-.3,.038,.011,0],[-.54,.037,.01,0],
         [-.77,.032,.009,0],[-.93,.023,.006,0],[-1.052,.0005,.0003,0]];
    const cuts=[[-1,0],[-.72,.72],[-.24,1],[0,.84],[.24,1],[.72,.72],[1,0]];
    const vertex=([z,w,h,x],[u,k],y)=>[x+w*u,y*h*k,z];
    const group=groups[paint];
    for(let i=1;i<sections.length;i++)for(const y of [-1,1])for(let j=1;j<cuts.length;j++){
        const a=sections[i-1],b=sections[i],l=cuts[j-1],r=cuts[j];
        const start=group.positions.length;
        face([1,1,1],paint,[vertex(a,l,y),vertex(a,r,y),vertex(b,r,y),vertex(b,l,y)],[0,y,0]);
        for(let k=start;k<group.positions.length;k+=3){
            const x=group.positions[k],z=group.positions[k+2];
            const row=z===a[0]?a:b;
            group.uv.push(.5+.498*(x-row[3])/row[1],(z-sections[0][0])/(sections.at(-1)[0]-sections[0][0]));
        }
    }
    gauntlet(side);
}

function pistol(){
    // A fluted hand cannon with an inset bore, stepped muzzle and twin
    // brass sight ears. Keep the top channel clear to the front sight.
    const barrel=(a,b,r,t,c,n=12)=>rod([0,.045,a],[0,.045,b],r,t,c,n);
    barrel(.034,-.205,.047,.044,blued);
    barrel(-.201,-.442,.035,.029,steel);
    for(const z of [-.214,-.255,-.362,-.41])barrel(z,z-.009,.038,.038,gold);
    barrel(-.419,-.464,.038,.043,blued);
    barrel(-.457,-.472,.044,.044,gold);
    barrel(-.472,-.482,.042,.037,steel);
    barrel(-.482,-.484,.027,.027,[.008,.007,.012]);
    for(let i=0;i<8;i++){
        const a=tau*(i+.5)/8;
        const at=(d,z)=>[d*sin(a),.045+d*cos(a),z];
        rod(at(.034,-.216),at(.028,-.419),.003,.002,i%2?aged:bright,5);
    }
    rod([0,.076,-.396],[0,.097,-.396],.006,.005,frost,6,glow);
    // Breech and guard for the firing hand.
    rod([0,.008,.047],[0,-.122,.087],.032,.029,leather,10,metal,1.12);
    rod([0,-.115,.085],[0,-.128,.089],.036,.032,brass,10);
    const guard=[[0,-.004,-.091],[0,-.054,-.097],[0,-.084,-.067],[0,-.077,.018],[0,-.047,.042]];
    for(let i=1;i<guard.length;i++)rod(guard[i-1],guard[i],.006,.006,gold,7);
    rod([0,-.008,-.029],[0,-.052,-.015],.007,.006,brass,7);
    barrel(.064,-.105,.056,.059,blued,16);
    for(const z of [.049,-.008,-.1,-.164,-.195])barrel(z,z-.008,z>-.11?.061:.049,z>-.11?.06:.048,gold);
    for(const s of [-1,1]){
        const at=(x,y,z)=>[s*x,y,z];
        rod(at(.046,.032,.036),at(.046,.032,-.156),.018,.012,brass);
        rod(at(.054,.039,.037),at(.054,.039,-.136),.011,.008,blued);
        rod(at(.056,.05,.028),at(.056,.05,-.141),.004,.003,gilt,6);
        rod(at(.039,.086,.049),at(.027,.09,-.182),.006,.004,gold,7);
        rod(at(.023,.1,.049),at(.016,.095,-.103),.003,.002,frost,5,glow);
        rod(at(.036,.086,.041),at(.029,.119,.068),.012,.007,aged);
        rod(at(.029,.116,.066),at(.023,.129,.058),.008,.003,gilt);
        for(let i=0;i<4;i++){
            const z=-.014-i*.023;
            rod(at(.035,.087,z),at(.047,.071,z-.009),.004,.003,bright,5);
        }
    }
    // The rear cap is the dominant close-up surface in first person.
    barrel(.064,.073,.053,.05,aged,16);
    barrel(.073,.075,.05,.046,gilt,16);
    barrel(.075,.078,.043,.04,blued,16);
    circle(0,.045,.079,.036,.0025,gold,24);
    for(let i=0;i<12;i++){
        const a=tau*i/12;
        const at=(angle,r)=>[sin(angle)*r,.045+cos(angle)*r,.08];
        face(i%2?gold:gilt,metal,[at(a-.17,.018),at(a+.17,.018),at(a,i%2?.027:.034)],[0,0,1]);
    }
    jewel([0,.045,.081],[1,0,0],[0,1,0],.014,frost);
    gauntlet(1,'pistol');
}

const scarlet = [.55,.029,.053];
const teal = [.035,.30,.29];
const patina = [.12,.51,.43];

const icyShade=[.46,.54,.56];
// The three portraits are also our source texture atlas. Work in each
// 724x724 tile's pixel coordinates to place anatomical and armour landmarks.
// A loft follows a centreline in 3D; the UVs stay on the painted features.
const paint = 3;
function relief(rows, segments, vertex, tint=1,body=false) {
    const group=groups[paint];
    let last;
    for(const row of rows){
        const strip=[];
        for(let i=0;i<=segments;i++){
            const t=i/segments;
            const [p,u,v,k=1]=vertex(row,t);
            strip.push([p,u,v,Math.min(1,tint*k)]);
        }
        if(last)for(let i=0;i<segments;i++){
            const quad=[last[i],strip[i],strip[i+1],last[i+1]];
            // At a pointed end the two samples meet. Emit a single triangle.
            if(length(sub(quad[1][0],quad[2][0]))<1e-9)quad.splice(2,1);
            else if(length(sub(quad[0][0],quad[3][0]))<1e-9)quad.pop();
            const [a,b,c]=quad.map(q=>q[0]);
            const raw=cross(sub(b,a),sub(c,a));
            if(length(raw)<1e-10)continue;
            const n=unit(raw),base=group.positions.length/3;
            for(const [p,u,v,k] of quad){
                group.positions.push(...p);
                group.normals.push(...n);
                group.colors.push(k,k,k);
                group.uv.push((Math.max(body?725:1,Math.min(body?tileWidth-2:722,u))+.5)/tileWidth,
                    (Math.max(1,Math.min(body?1022:722,v))+.5)/tileHeight);
                appendSkin(group,p);
            }
            group.indices.push(base,base+1,base+2);
            if(quad.length===4)group.indices.push(base,base+2,base+3);
        }
        last=strip;
    }
}
// Horizontal sections: texture Y, left/right contour, centre and rim depth,
// additional central ridge (nose, beak, brow or folded fabric).
function armourPanel(at,rows,segments=8,back=null){
    relief(rows,segments,([v,l,r,d,e,ridge=0],t)=>{
        const u=l+(r-l)*t,f=2*t-1;
        const z=d+(e-d)*f*f+ridge*Math.max(0,1-Math.abs(f)*3.3);
        return [at(u,v,z),u,v,1-.21*f*f];
    });
    if(back!==null){
        // Close cheek and jaw silhouettes into the helmet when viewed in profile.
        for(const side of [1,2]){
            const rim=([v,l,r,d,e])=>at(side===1?l:r,v,e);
            const rear=([v,l,r])=>at((l+r)*.5+(side===1?-1:1)*(r-l)*.29,v,back);
            for(let i=1;i<rows.length;i++){
                const a=rows[i-1],b=rows[i];
                face([.022,.018,.023],metal,[rim(a),rim(b),rear(b),rear(a)],[side===1?-1:1,0,0]);
            }
        }
    }
}
// Tubular, recurved horns and tines with a painted front and a shaded back.
function tine(at,path,far){
    const sides=far?4:8;
    relief(path,sides,([u,v,depth,w,thickness],t)=>{
        const a=t*tau-Math.PI/2,rx=sin(a)*w;
        return [at(u+rx,v,depth+cos(a)*thickness),u+rx,v,.61+.39*cos(a)];
    });
}
function guardHead(pose,hunter,far=false){
    const {x,headY:h}=pose,z=pose.z+.08;
    const steps=far?4:10;
    const black=[.014,.012,.02];
    shell([[x,h-.15,z-.045,.107,.116],[x,h+.075,z-.036,.174,.159],
        [x,h+.235,z-.062,.161,.148],[x,h+.34,z-.073,.101,.091],
        [x,h+.37,z-.081,.054,.043]],hunter?[.019,.024,.034]:black,far?7:12);
    if(!hunter){
        const at=(u,v,d)=>[x+(u-385)*.00119,h+(384-v)*.001065,z+d];
        // Domed kabuto, flared ear guards and the ridged face below the brim.
        armourPanel(at,[[14,350,420,.042,-.01],[34,306,464,.096,-.026],
            [78,254,514,.145,-.028],[145,225,547,.177,-.018],[196,204,561,.192,-.006],
            [240,232,538,.205,.048],[274,313,462,.205,.163,.012]],steps);
        armourPanel(at,[[216,238,534,.167,.037],[263,252,520,.182,.047],
            [301,253,516,.168,.045,.02],[333,269,506,.184,.076,.026],
            [370,291,485,.183,.076,.052],[408,301,469,.174,.063,.068],
            [439,313,458,.144,.067,.024],[468,339,437,.176,.094,.023],
            [501,366,408,.169,.138,.027],[532,385,390,.179,.172]],steps,-.026);
        for(const s of [-1,1]){
            const mirror=(u,v,d)=>at(385+s*(u-385),v,d);
            // Braided cheek guards connect the flared helmet to the neck.
            armourPanel(mirror,[[207,509,553,.067,-.023],[260,515,601,.055,-.042],
                [325,485,588,.046,-.037],[410,480,555,.017,-.052],
                [492,485,541,.003,-.079]],far?2:5);
            armourPanel(mirror,[[156,564,626,.025,-.027],[207,541,663,.044,-.033],
                [259,553,691,.064,-.014],[299,576,644,.025,-.037]],far?3:6);
            armourPanel(mirror,[[277,535,594,-.01,-.076],[356,561,654,-.037,-.102],
                [423,591,692,-.063,-.152],[454,641,695,-.093,-.159]],far?2:4);
            // Sweep the kabuto horns up and back while retaining the painted UVs.
            const horn=(u,v,d)=>{
                const tip=Math.max(0,(142-v)/194);
                return add(mirror(u,v,d),[s*.057*tip,.116*tip,-.085*tip*tip]);
            };
            tine(horn,[[297,191,.146,32,.039],[272,139,.155,40,.063],
                [236,95,.114,27,.041],[215,47,.076,17,.025],[211,2,.021,7,.009],[218,-52,-.024,1,.002]],far);
            // Vertical cheek fangs stand proud of the jaw.
            tine(mirror,[[330,373,.175,11,.011],[329,402,.186,9,.012],
                [323,439,.207,6,.007],[311,467,.223,1,.002]],true);
        }
        return;
    }
    const at=(u,v,d)=>[x+(u-374)*.00113,h+(368-v)*.001025,z+d];
    // The swept hair wraps behind the temples and trails past the shoulders.
    armourPanel(at,[[2,295,403,.022,-.04],[29,238,477,.108,-.052],
        [83,196,513,.161,-.058],[139,182,529,.164,-.04],
        [215,169,549,.142,-.03],[280,181,530,.073,-.055]],steps);
    for(const s of [-1,1]){
        const side=(u,v,d)=>at(374+s*(u-374),v,d);
        armourPanel(side,[[90,206,293,.094,.045],[148,132,260,.124,-.031],
            [225,92,245,.098,-.067],[284,64,203,.045,-.1],[347,25,135,-.007,-.112],
            [375,16,35,-.061,-.133]],far?3:6);
        armourPanel(side,[[214,218,272,.091,.064],[317,166,265,.099,.037],
            [409,126,209,.108,.006],[510,83,166,.089,-.04],
            [623,24,71,-.156,-.24],[667,6,10,-.247,-.254]],far?2:5);
        for(let i=0;i<(far?2:5);i++){
            const p=(u,v,d)=>side(u-19*i,v-4*i,d-.058*i);
            armourPanel(p,[[112,218,242,.063,.026],[161,171,228,.083,.01],
                [205,97,177,.041,-.027],[208+i*8,6,10,-.079,-.112]],2);
        }
        // Inner locks fall all the way to the mantle.
        armourPanel(side,[[255,213,240,.102,.056],[333,160,262,.114,.046],
            [407,144,236,.124,.086],[465,137,202,.13,.083],
            [554,115,157,.147,.116],[623,78,87,.195,.162]],far?3:6);
        // Brass earrings and long tassels.
        if(!far){
            const [ex,ey,ez]=side(245,357,.115);
            circle(ex,ey,ez,.024,.004,gold,10);
            rod([ex,ey-.025,ez],[ex-s*.017,ey-.166,ez+.012],.006,.012,teal,5);
        }
    }
    armourPanel(at,[[132,369,375,.167,.16],[175,297,451,.186,.113,.012],
        [228,258,488,.192,.087,.015],[263,250,503,.18,.062,.025],
        [291,262,492,.168,.079,.049],[322,267,477,.182,.083,.059],
        [346,294,453,.171,.089,.092],[385,320,428,.157,.081,.123],
        [443,353,404,.19,.132,.137],[489,370,392,.245,.201,.105],
        [518,379,383,.329,.32]],steps,.015);
}
// The model is posed in metres first, then uniformly scaled for the giant.
// UV landmarks are offsets from each figure's centre on the armour sheet.
// Each limb is a closed sequence of elliptical sections normal to its bone,
// with a wider muscle belly, inset joints and a separate cuff or knee cop.
const centres=[273,769,1267];
const gear=[
    {chest:[60,84,95,82,72,76,80], arm:[108,145,112,150,133,193], leg:[44,119,63,131], boot:[72,126,97,125]},
    {chest:[39,60,78,72,62,69,72], arm:[78,132,111,144,119,166],leg:[42,97,57,110],boot:[69,106,86,114]},
    {chest:[58,84,108,87,68,82,90],arm:[108,151,121,160,132,192],leg:[53,124,70,126],boot:[74,118,99,136]}
];
function character(kind,far=false,seated=false){
    const king=kind===2, raven=kind===1, oni=kind===0;
    const g=gear[kind], cx=centres[kind], sides=far?8:16;
    const offset=seated?-.456:0;
    const chestZ=seated?-.015:.038;
    const pt=(x,y,z)=>[x,y+offset,z];
    bone(pelvis,'Pelvis',0,pt(0,.963,0));
    bone(chest,'Chest',pelvis,pt(0,1.19,.021));
    bone(head,'Head',chest,pt(0,1.69,chestZ+.02));
    // A sword is guided by the right fist against the guard and levered
    // by the left near the pommel. Do not inherit the axe's haft length.
    const hands=swordBuild?[[-.035,1.202,.414],[.035,1.337,.518]]:seated?[[-.458,.715,.384],[.47,.833,.436]]:king?
        [[-.116,1.173,.418],[.396,1.505,.521]] : raven?
        [[-.285,1.387,.474],[.187,1.094,.455]] :
        [[-.302,1.322,.467],[.322,1.002,.224]];
    // Profile coordinates [fraction along bone, width radius, depth radius,
    // UV row, UV left and right offsets, optional forward displacement].
    function section(a,b,rows,count=sides){
        const down=unit(sub(b,a));
        const right=unit(cross(Math.abs(down[2])>.94?[0,1,0]:[0,0,1],down));
        const front=unit(cross(down,right));
        const point=([t,w,d,v,left,rightU,dz=0],f)=>{
            const angle=tau*f-Math.PI/2, u=sin(angle), z=cos(angle);
            const p=add(mix(a,b,t),add(scale(right,u*w),scale(front,d*z+dz)));
            const offset=(left+rightU)*.5+(rightU-left)*u*.5;
            // Keep bilateral pieces on the clean side of the source sheet.
            const sample=cx+(left*rightU>0 ? Math.abs(offset) : offset);
            return [p,sample-kind*512+724,v,.56+.44*Math.max(0,z)];
        };
        relief(rows,count,point,1,true);
        for(const [row,sign] of [[rows[0],-1],[rows.at(-1),1]]){
            face([.027,.023,.032],cloth,Array.from({length:count},(_,i)=>point(row,i/count)[0]),scale(down,sign));
        }
    }
    const width=king?1.12:raven?.9:1;
    const chestRows=[[0,.114,.103,168],[.115,.209,.154,207],[.249,.243,.174,246],
        [.418,.225,.161,302],[.603,.176,.126,352],[.724,.18,.135,386],[1,.198,.142,465]];
    blendSkin(pelvis,chest,pt(0,1.04,0),pt(0,1.32,0));
    section(pt(0,1.695,chestZ),pt(0,.92,0),chestRows.map(([t,w,d,v],i)=>
        [t,w*width,d*width,v,-g.chest[i],g.chest[i],.023*sin(t*Math.PI)]),far?10:22);
    // Protective scarf, breastplate collar and articulated waist belt.
    rigidSkin(chest);
    section(pt(0,1.727,chestZ+.02),pt(0,1.513,chestZ+.018),[
        [0,.092,.098,164,-43,43],[.38,.16,.154,191,-64,64],
        [.69,.21*width,.174,214,-81,81],[1,.19*width,.177,234,-81,81]],sides);
    blendSkin(pelvis,chest,pt(0,1.04,0),pt(0,1.32,0));
    section(pt(0,1.21,.021),pt(0,1.063,.018),[
        [0,.189*width,.155,352,-67,67],[.13,.195*width,.161,365,-69,69],
        [.61,.192*width,.155,389,-72,72],[.93,.202*width,.163,412,-76,76],
        [1,.189*width,.15,418,-73,73]]);
    // Tabard, segmented skirt and a train behind the legs. Use the same
    // pose-space dimensions on both detail levels so changes don't pop.
    function drape(side,rows,count=far?4:9){
        relief(rows,count,([v,u0,u1,x0,x1,y,z,bend,drop=0],t)=>{
            const f=2*t-1;
            return [[side*(x0+(x1-x0)*t),y+offset-drop*t*t,
                z+bend*(1-f*f)+.012*sin(t*4*Math.PI)],
                724+cx-kind*512+(u0+(u1-u0)*t),v,.84+.14*cos(t*4*Math.PI)];
        },1,true);
    }
    const hem=seated?.695:king?.22:raven?.375:.46;
    const base=seated?.56:.223;
    const flap=king?48:raven?26:29;
    blendSkin(pelvis,chest,pt(0,1.04,0),pt(0,1.32,0));
    drape(1,[[391,-flap,flap,-.101,.101,1.157,.19,.021],
        [459,-flap,flap,-.097,.097,1.016,seated?.385:.195,.031],
        [575,-flap+3,flap-3,-.081,.091,.868,seated?.49:.217,.025],
        [king?752:692,-flap+9,flap-7,-.064,.079,(hem+.83)/2,base,.022],
        [king?848:raven?799:821,-10,11,-.023,.024,hem,base+.029,.01]]);
    for(const s of [-1,1]){
        const left=s<0;
        const limb=limbBones[left?0:1];
        const side=left?'Left':'Right';
        const legLead=king?(left?.108:-.106):raven?(left?-.129:.151):(left?.182:-.122);
        const hip=pt(.116*s,.963,0);
        const knee=seated?[s*.208,.512,.383]:[s*(raven?.174:.214),.526,legLead*.76+.061];
        const ankle=[s*(raven?.201:.238),.127,seated?.384:legLead];
        bone(limb.hip,side+'Hip',pelvis,hip);
        bone(limb.knee,side+'Knee',limb.hip,knee);
        bone(limb.ankle,side+'Ankle',limb.knee,ankle);
        const [u0,u1,u2,u3]=g.leg;
        const r=king?1.09:raven?.9:1;
        blendSkin(limb.hip,limb.knee,mix(hip,knee,.78),mix(hip,knee,1.08));
        section(hip,knee,[[0,.106*r,.112,491,s*u0,s*u1],
            [.26,.131*r,.132,563,s*u0,s*u1],[.56,.116*r,.125,631,s*u0,s*u1],
            [.94,.086*r,.092,695,s*u2,s*u3],[1.08,.078*r,.082,725,s*u2,s*u3]]);
        const [i0,i1,i2,i3]=g.boot;
        blendSkin(limb.knee,limb.ankle,mix(knee,ankle,.77),mix(knee,ankle,1.08));
        section(knee,ankle,[[-.072,.081*r,.085,king?668:704,s*u2,s*u3],
            [.22,.101*r,.102,754,s*i0,s*i1],[.44,.095*r,.099,798,s*i0,s*i1],
            [.75,.064*r,.077,862,s*i2,s*i3],[1.12,.068*r,.069,914,s*i2,s*i3]]);
        const ky=king?665:raven?681:735;
        rigidSkin(limb.knee);
        section(add(knee,[0,.112,.028]),add(knee,[0,-.116,.046]),[
            [0,.034*r,.061,ky-50,s*(u2+9),s*(u3-13)],
            [.33,.097*r,.098,ky-13,s*u2,s*u3],[.58,.095*r,.104,ky+8,s*u2,s*u3],
            [1,.054*r,.071,ky+46,s*(u2+7),s*(u3-11)]],far?8:12);
        const bootU=oni?112:raven?104:118;
        rigidSkin(limb.ankle);
        section(add(ankle,[0,.079,0]),add(ankle,[0,-.127,0]),[
            [0,.068,.071,884,s*(bootU-16),s*(bootU+12)],
            [.29,.08,.102,920,s*(bootU-17),s*(bootU+15),.02],
            [.65,.091,.157,966,s*(bootU-16),s*(bootU+26),.076],
            [.89,.094,.164,990,s*(bootU-15),s*(bootU+32),.081],
            [1,.092,.162,1000,s*(bootU-14),s*(bootU+30),.081]],far?8:14);
        const skirtU=king?57:raven?32:42;
        blendSkin(pelvis,limb.hip,pt(0,1.1,0),pt(0,.72,0));
        drape(s,[[394,skirtU,77,.072,.191,1.136,.122,.054,.03],
            [447,skirtU,100,.076,.24,1.028,seated?.316:.134,.052,.025],
            [550,skirtU+7,raven?104:132,.084,.307,.87,seated?.476:.133+legLead*.49,.067,.039],
            [king?623:raven?610:667,skirtU+16,raven?114:164,.109,.342,seated?.772:raven?.636:.711,
                seated?.503:.133+legLead*.71,.051,.035]]);
        // Flaring split cloak leaves the seal on the back of the neck exposed.
        const endY=seated?.561:king?.115:raven?.139:.433;
        blendSkin(pelvis,chest,pt(0,.76,0),pt(0,1.52,0));
        drape(s,[[oni?207:king?201:235,oni?5:king?8:71,oni?58:king?65:132,-.01,.26,1.562,-.127,-.04,.037],
            [oni?229:king?491:556,oni?26:king?6:90,oni?85:king?43:113,-.01,.277,1.215,-.148,-.07,.04],
            [oni?646:king?704:695,oni?5:king?7:130,oni?28:king?42:151,.008,.365,.779,-.211,-.075,.058],
            [oni?715:king?791:807,oni?3:king?4:150,oni?21:king?38:181,.041,.448,endY+.26,-.321,-.063,.063],
            [oni?779:king?853:851,oni?2:king?2:163,oni?12:king?27:179,.135,.424,endY+.115,-.41,-.09,.113]]);
        if(raven || king){
            blendSkin(pelvis,limb.hip,pt(0,1.11,0),pt(0,.71,0));
            for(let k=0;k<(far?2:5);k++){
                const v=k*.034;
                drape(s,[[531,82,107,.198,.259,1.019,-.034-v,.017],
                    [635,119,136,.24,.347,.791,-.012-v,.03],[745,131,151,.268,.412,.527,-.042-v,.036],
                    [836,164,179,.321+v,.336+v,.176+.043*(k%3),-.143-v,.008]],far?2:4);
            }
        }
        const shoulder=pt(s*.245*width,1.552,chestZ);
        const hand=hands[left?0:1];
        function swordElbow(){
            const axis=unit(sub(hand,shoulder)), pole=[s*.75,-1,-.38];
            const bend=unit(sub(pole,scale(axis,dot(pole,axis))));
            const boneLength=king?.355:.345;
            return add(mix(shoulder,hand,.5),scale(bend,
                Math.sqrt(boneLength**2-dot(sub(hand,shoulder),sub(hand,shoulder))*.25)));
        }
        const elbow=swordBuild?swordElbow():seated? [s*.424,.812,.126] : king ?
            (left?[-.371,1.236,.115]:[.415,1.383,.231]) : raven ?
            (left?[-.36,1.283,.182]:[.325,1.224,.145]) :
            (left?[-.376,1.257,.16]:[.368,1.219,-.01]);
        bone(limb.shoulder,side+'Shoulder',chest,shoulder);
        bone(limb.elbow,side+'Elbow',limb.shoulder,elbow);
        bone(limb.hand,side+'Hand',limb.elbow,hand);
        const [a0,a1,b0,b1,c0,c1]=g.arm;
        const arm=king?1.16:raven?.98:1.04;
        blendSkin(limb.shoulder,limb.elbow,mix(shoulder,elbow,.72),mix(shoulder,elbow,1.1));
        section(shoulder,elbow,[[-.08,.101*arm,.109,230,a0*s,a1*s],
            [.31,.119*arm,.123,278,s*a0,s*a1],[.58,.107*arm,.108,318,s*b0,s*b1],
            [.89,.084*arm,.087,347,s*b0,s*b1],[1.1,.073*arm,.075,367,s*c0,s*c1]]);
        // Tapering vambrace, rolled cuff and armoured fist. The knuckles
        // close around the same 3D axis as the weapon's actual handle.
        const [bu,eu]=oni?[151,199]:raven?[138,181]:[157,204];
        blendSkin(limb.elbow,limb.hand,mix(elbow,hand,.77),hand);
        section(elbow,hand,[[-.108,.066*arm,.071,342,s*b0,s*b1],
            [.112,.091*arm,.099,368,s*c0,s*c1],[.215,.1*arm,.107,390,s*(bu-6),s*(eu-2)],
            [.42,.089*arm,.094,421,s*bu,s*eu],[.702,.061*arm,.066,455,s*(eu-22),s*eu],
            [.801,.071*arm,.076,472,s*(eu-17),s*(eu+6)],[.939,.052*arm,.061,493,s*(eu-13),s*eu]]);
        const [pa,pb]=king?[72,162]:raven?[47,147]:[76,155];
        const p=add(shoulder,[s*.035,.02,0]);
        rigidSkin(limb.shoulder);
        section(add(p,[0,.13,0]),add(p,[s*.062,-.164,.036]),[
            [0,.047*arm,.061,king?197:raven?194:190,s*(pa+15),s*(pa+46)],
            [.176,.115*arm,.118,202,s*pa,s*(pb-27)],
            [.422,.149*arm,.142,232,s*(pa+17),s*(pb-12)],
            [.731,.145*arm,.149,267,s*(pa+19),s*(pb+4)],
            [.936,.132*arm,.136,293,s*(pa+36),s*(pb+11)],
            [1,.124*arm,.131,king?301:302,s*(pa+37),s*(pb+3)]],far?8:16);
        if(king||raven){
            const n=raven?(far?4:10):3;
            for(let j=0;j<n;j++){
                const t=j/(n-1), f=(dx,dy,dz)=>add(p,[s*dx,dy,dz]);
                if(king){
                    const root=add(p,[s*(-.054+.11*t),.061-.048*t,.053]);
                    const top=add(p,[s*(-.03+.22*t),.273-.124*t,-.041]);
                    const spike=unit(sub(top,root));
                    const hull=add(mix(root,top,.26),[-s*.016,0,.026]);
                    rod(root,hull,.052,.04,brass,far?5:8);
                    rod(hull,add(hull,scale(spike,.02)),.041,.039,bright,far?5:8);
                    rod(add(hull,scale(spike,.02)),top,.039,.001,gold,far?5:8);
                }else{
                    const a=f(-.091+t*.117,.075-.13*t,.091);
                    const b=f(.032+.092*t,.12-.192*t,.134);
                    const tip=f(.156+.081*sin(t*Math.PI),.18-.457*t,.024-.071*t);
                    relief([0,.36,.78,1],far?2:4,(u,v)=>{
                        const feather=mix(mix(a,b,v),tip,u);
                        feather[2]+=.022*(1-u)*sin(v*Math.PI);
                        return [feather,724+cx-kind*512+s*(59+u*75+v*16),196+t*67-18*u+11*v];
                    },1,true);
                }
            }
        }
        // Each separate duelist blade already includes the gauntlet.
        if(!duelistBuild){
            const gripDir=oni?swordAxis:seated?[0,1,0]:unit(sub(hands[1],hands[0]));
            const power=king?1.16:1.04;
            const along=unit(cross(gripDir,[0,0,1]));
            const knuckles=swordBuild?cross(along,gripDir):[0,0,1];
            const finger=(j,t,d)=>add(hand,scale(add(scale(gripDir,j),add(scale(along,t),scale(knuckles,d))),power));
            rigidSkin(limb.hand);
            section(finger(-.061,0,0),finger(.062,0,0),[
                [0,.039,.037,493,s*(eu-10),s*(eu+4)],[.22,.058,.052,506,s*(eu-7),s*(eu+8)],
                [.73,.061,.056,525,s*(eu-10),s*(eu+7)],[1,.046,.039,544,s*(eu-10),s*(eu+2)]],far?6:10);
            if(!far){
                for(let j=0;j<4;j++){
                    const at=(t,d)=>finger((j-1.5)*.026,t*s,d);
                    const k=at(-.019,.051);
                    rod(at(.041,.032),k,.016*power,.014*power,steel,6);
                    rod(at(.014,.046),at(.003,.051),.017*power,.016*power,j%2?brass:gold,6);
                    rod(k,at(-.046,.017),.015*power,.012*power,j===0?brass:steel,6);
                }
                rod(finger(.055,-.03*s,-.022),finger(.034,-.047*s,.044),.019,.017,brass,7);
                rod(finger(.034,-.047*s,.044),finger(.007,-.021*s,.061),.018,.014,dark,7);
            }
        }
        // Keep the entire two-hand weapon rigid under the dominant hand.
        // Emit it here to preserve the established primitive/vertex order.
        if(left&&!duelistBuild&&!separate){
            rigidSkin(limbBones[oni?0:1].hand);
            if(staffBuild) starscepter(hands);
            else if(swordBuild) greatsword(hands,raven);
            else if(oni) sentrySword(hand,far);
            else if(raven) hunterAxe(...hands,far);
            else royalAxe(hands,seated,far);
        }
    }
    // Preserve the individually sculpted masks and their portrait UVs, with
    // the chin seated on the gorget and the eyes above the clavicles.
    rigidSkin(head);
    const start=groups.map(g=>g.positions.length);
    if(king) ironCrown(0,far);else guardHead({x:0,headY:0,z:-.08},raven,far);
    const headScale=king?.16:raven?.56:.528;
    for(const [idx,group] of groups.entries()){
        const pos=group.positions;
        for(let i=start[idx];i<pos.length;i+=3){
            pos[i]*=headScale;
            pos[i+1]=(pos[i+1]-(king?6.11:.093))*headScale+1.815+offset;
            pos[i+2]=pos[i+2]*headScale+chestZ+.032;
        }
    }
    if(oni){
        // The forked scarf streams away from the sword, behind the free arm.
        blendSkin(chest,head,pt(.78,0,0),pt(.065,0,0));
        const folds=far?7:16;
        const rows=Array.from({length:folds+1},(_,i)=>i/folds);
        for(let k=0;k<2;k++){
            relief(rows,far?2:5,(u,v)=>[
                [.075+u*(.87+.22*k)-u**4*(.091*sin(v*Math.PI)+.028*v),
                    1.65+.083*sin(u*6.7+k*.73)-.14*v-.18*k*u+.051*u*v+.043*sin(u*11)*u,
                    -.106-.51*u+.045*sin(v*Math.PI)-.08*sin(u*4.2)],
                724+cx-64+u*89,200+40*v,.89+.1*cos(v*5)
            ],1,true);
        }
    }
    // Only the original arena uses the raised clasp. The showcase anchors
    // its dynamic weak point directly to the scarf, like the other rigs.
    if(king && !seated && !showcase){
        rigidSkin(chest);
        const nape=5.55/KING;
        rod([0,nape,-.106],[0,nape,-.232],.098,.089,brass,10);
        rod([0,nape,-.233],[0,nape,-.238],.077,.077,dark,10);
        crack([[-.036,nape-.054,-.24],[-.012,nape-.013,-.241],[-.019,nape+.012,-.24],[.035,nape+.057,-.24]],.009);
    }
}

function sentrySword(hand,far=false) {
    // All parts share a perpendicular frame, from the wrapped hilt to the tip.
    const axis=swordAxis,side=swordSide,normal=unit(cross(axis,side));
    const point=(d,w=0,z=0)=>add(hand,add(scale(axis,d),add(scale(side,w),scale(normal,z))));
    const band=(a,b,r,t,color,n=far?6:10)=>rod(point(a),point(b),r,t,color,n);
    band(-.258,.13,.025,.031,[.032,.012,.021]);
    band(-.271,-.242,.031,.034,gold);
    band(-.242,-.224,.032,.03,scarlet);
    band(.087,.114,.036,.039,gold);
    band(.114,.141,.095,.095,dark,far?8:16);
    band(.121,.131,.098,.098,bright,far?8:16);
    band(.141,.188,.053,.045,gold);
    if(!far){
        // Eight gold petals on the inner guard, visible over the knuckles.
        for(let i=0;i<8;i++){
            const angle=tau*i/8;
            const petal=(r,a)=>point(.113,r*cos(angle+a),r*sin(angle+a));
            face(gold,metal,[petal(.044,0),petal(.066,-.15),petal(.086,0),petal(.066,.15)],scale(axis,-1));
        }
        // Crossed scarlet cord over black lacquer, on each face of the hilt.
        for(const s of [-1,1]) for(let i=0;i<8;i++){
            const d=-.222+i*.039;
            for(const sign of [-1,1]) {
                const end=d+.039;
                face(scarlet,cloth,[point(d,-.018*sign,.026*s),point(d+.011,-.018*sign,.027*s),
                    point(end,.018*sign,.027*s),point(end-.011,.018*sign,.026*s)],scale(normal,s));
            }
        }
    }
    // Cupped spine down on the shoulder. The convex sharpened edge faces up.
    // The last two sections sweep back to the point on the spine.
    const parts=[[.16,.045,0],[.41,.048,-.008],[.73,.045,-.038],
        [1.01,.042,-.086],[1.25,.037,-.146],[1.39,.032,-.19],[1.49,0,-.254]];
    const slab=([d,w,k],u,h,s)=>point(d,k+w*u,h*s*(w>0?1:0));
    const facets=far?[[ -1,0,.26,.012,steel],[.26,.012,1,0,[.84,.89,.98]]]:
        [[-1,0,-.75,.012,[.32,.37,.45]],[-.75,.012,-.54,.014,[.026,.018,.024]],
         [-.54,.014,-.425,.014,[.95,.025,.008]],[-.425,.014,.34,.016,[.075,.097,.14]],
         [.34,.016,.69,.01,[.41,.52,.65]],[.69,.01,1,0,[.92,.96,1]]];
    for(let i=1;i<parts.length;i++){
        const a=parts[i-1],b=parts[i];
        for(const s of far?[1]:[-1,1]) for(const [u,h,v,k,color] of facets){
            const quad=[slab(a,u,h,s),slab(a,v,k,s),slab(b,v,k,s)];
            if(b[1])quad.push(slab(b,u,h,s));
            face(color,u===-.54?glow:metal,quad,scale(normal,s));
        }
    }
}

function hunterAxe(left,right,far=false) {
    const shaft=unit(sub(left,right));
    const a=add(right,scale(shaft,-.293)), b=add(left,scale(shaft,.286));
    const axis=unit(sub(b,a)), across=unit(cross([0,0,1],axis));
    const anchor=mix(a,b,.99);
    const point=(x,y,z=0)=>add(add(add(anchor,scale(across,x*.55)),scale(axis,y*.64)),[0,0,z]);
    rod(a,b,.033,.031,leather,far?5:8);
    for(let i=0;i<(far?2:6);i++) {
        const t=far?i*.88:i*.18;
        rod(mix(a,b,t),mix(a,b,t+.026),.039,.038,brass,far?5:7);
    }
    rod(point(0,-.16),point(0,.15),.067,.06,teal,far?5:8);
    // Outer and inner arcs leave the beard and upper hook distinct at a distance.
    const edge=[[.275,.56],[.46,.46],[.575,.28],[.614,.054],[.562,-.215],[.411,-.455],[.20,-.556]];
    const inside=[[.274,.558],[.245,.314],[.07,.15],[.026,-.036],[.093,-.159],[.207,-.272],[.20,-.553]];
    for(const f of [-1,1])relief([0,.85],edge.length-1,(q,t)=>{
        const j=Math.round(t*(edge.length-1)), [x,y]=mix(inside[j],edge[j],q);
        return [point(x,y,f*(.035+.005*q/.85)),724+centres[1]-512+(x-.29)*158,307-y*121,.86];
    },1,true);
    for(const f of far?[1]:[-1,1]) for(let i=1;i<edge.length;i++) {
        const at=(path,n,d)=>point(path[n][0],path[n][1],d);
        const lip=(n)=>point(inside[n][0]*.15+edge[n][0]*.85,inside[n][1]*.15+edge[n][1]*.85,
            f*.04);
        face(i%2?silver:icyShade,metal,[lip(i-1),at(edge,i-1,0),at(edge,i,0),lip(i)],[0,0,f]);
        if (!far) rod(at(inside,i-1,f*.038),at(inside,i,f*.038),.015,.013,patina,6);
    }
    if (!far) for(const [x,y] of [[.25,.25],[.3,.12],[.34,-.03],[.33,-.18]]) {
        const center=point(x,y,.045), tip=point(x+.045,y-.015,.046);
        face(teal,glow,[point(x-.04,y-.026,.043),center,tip,point(x,y-.05,.043)],[0,0,1]);
    }
}

function writeModel(name,build,size=1) {
    groups=Array.from({length:4},()=>({
        positions:[],normals:[],colors:[],indices:[],uv:[],joints:[],weights:[]
    }));
    bones=[];
    skinBinding=null;
    build();
    if(separate&&!bones.length&&groups[paint].indices.length){
        // No entire body atlas for a small piece of steel inlay.
        const inlay=groups[paint],base=groups[metal].positions.length/3;
        const g=groups[metal];
        g.positions.push(...inlay.positions);g.normals.push(...inlay.normals);
        g.colors.push(...inlay.colors.map((v,k)=>v*[.047,.139,.176][k%3]));
        g.indices.push(...inlay.indices.map(i=>i+base));inlay.indices=[];
    }
    if(size!==1)for(const group of groups) {
        for(let i=0;i<group.positions.length;i++)group.positions[i]*=size;
    }
    const views=[],accessors=[],parts=[];
    let bytes=0;
    function accessor(data, components, bounds=false, jointIndices=false) {
        const isIndex=components===1&&!bounds;
        const wide=isIndex && data.some(i=>i>65535);
        const arrayType=jointIndices?Uint8Array:isIndex?(wide?Uint32Array:Uint16Array):Float32Array;
        const array=new arrayType(data);
        const view=views.push({buffer:0,byteOffset:bytes,byteLength:array.byteLength})-1;
        const padded=Buffer.alloc((array.byteLength+3)&~3);
        Buffer.from(array.buffer).copy(padded);
        parts.push(padded);
        bytes+=padded.length;
        const type={1:'SCALAR',2:'VEC2',3:'VEC3',4:'VEC4',16:'MAT4'}[components];
        const componentType=jointIndices?5121:isIndex?(wide?5125:5123):5126;
        const info={bufferView:view,type,componentType,count:data.length/components};
        if (bounds) {
            info.min=Array(components).fill(Infinity);
            info.max=Array(components).fill(-Infinity);
            array.forEach((value,i)=>{
                const axis=i%components;
                info.min[axis]=Math.min(info.min[axis],value);
                info.max[axis]=Math.max(info.max[axis],value);
            });
        }
        return accessors.push(info)-1;
    }

    const materials=[
        {name:'Forged steel and brass',doubleSided:true,pbrMetallicRoughness:{metallicFactor:.42,roughnessFactor:.48}},
        {name:'Dyed fabric',doubleSided:true,pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:.93}},
        {name:'Fire and runes',doubleSided:true,extensions:{KHR_materials_unlit:{}}}
    ];
    const primitives=groups.flatMap((group,material)=>group.indices.length ? [{
        attributes:{POSITION:accessor(group.positions,3,true),NORMAL:accessor(group.normals,3),COLOR_0:accessor(group.colors,3),
            ...(group.uv.length?{TEXCOORD_0:accessor(group.uv,2)}:{}),
            ...(bones.length?{JOINTS_0:accessor(group.joints,4,false,true),WEIGHTS_0:accessor(group.weights,4)}:{})},
        indices:accessor(group.indices,1),material
    }] : []);
    const nodes=[{name,mesh:0}];
    let skins;
    if(bones.length){
        const inverseBind=[];
        const joints=[];
        nodes[0].skin=0;
        for(let index=1;index<bones.length;index++){
            const joint=bones[index];
            const parentPosition=bones[joint.parent]?.position??[0,0,0];
            nodes.push({name:joint.name,translation:scale(sub(joint.position,parentPosition),size)});
            (nodes[joint.parent].children??=[]).push(index);
            joints.push(index);
            inverseBind.push(1,0,0,0, 0,1,0,0, 0,0,1,0, ...scale(joint.position,-size),1);
        }
        skins=[{joints,skeleton:pelvis,inverseBindMatrices:accessor(inverseBind,16)}];
    }
    const animations=motionClips(nodes,accessor,name);
    const model={animations,asset:{version:'2.0',generator:'Thalassa equipment'},scene:0,
        scenes:[{nodes:[0]}],nodes,meshes:[{primitives}],...(skins?{skins}:{}),
        materials,extensionsUsed:['KHR_materials_unlit'],bufferViews:views,accessors,buffers:[{byteLength:bytes}]};
    if(groups[paint].indices.length){
        const png=name==='shield'?shieldFinish():name.startsWith('blade-')?bladeFinish(name==='blade-left'):tiles[name.startsWith('sentry')||duelistBuild?0:name.startsWith('hunter')?1:2][name.endsWith('-far')?'far':'full'];
        if(name==='warden'||name==='warden-seated'){
            // Both poses reference the same high-resolution helmet and cloak.
            if(name==='warden')writeFileSync(new URL('regalia.png',import.meta.url),png);
            model.images=[{uri:'regalia.png'}];
        }else{
            const view=views.push({buffer:0,byteOffset:bytes,byteLength:png.length})-1;
            const data=Buffer.alloc((png.length+3)&~3);
            png.copy(data);parts.push(data);bytes+=data.length;
            model.buffers[0].byteLength=bytes;
            model.images=[{bufferView:view,mimeType:'image/png'}];
        }
        model.samplers=[{wrapS:33071,wrapT:33071,minFilter:9987,magFilter:9729}];
        model.textures=[{source:0,sampler:0}];
        materials.push({name:name==='shield'?'Chased shield':name.startsWith('blade-')?'Folded steel':'Painted regalia',doubleSided:true,extensions:{KHR_materials_unlit:{}},
            pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:1,baseColorTexture:{index:0}}});
    }
    const json=Buffer.from(JSON.stringify(model));
    const chunk=Buffer.alloc((json.length+3)&~3,32);
    json.copy(chunk);
    const u32=(...values)=>Buffer.from(new Uint32Array(values).buffer);
    const glb=Buffer.concat([u32(0x46546c67,2,28+chunk.length+bytes,chunk.length,0x4e4f534a),
        chunk,u32(bytes,0x004e4942),...parts]);
    writeFileSync(new URL((showcase?'../thalassa-attacks/':'')+name+'.glb',import.meta.url),glb);
    const triangles=groups.reduce((sum,g)=>sum+g.indices.length/3,0);
    console.log(`${name}  ${triangles} triangles  ${glb.length} bytes`);
}

if(separate){
    writeModel('warden-body',()=>character(2),KING);
    writeModel('hunter-body',()=>character(1));
    const grip=span=>[[0,-span,0],[0,0,0]];
    writeModel('star-staff',()=>starscepter(grip(.556)));
    writeModel('court-axe',()=>royalAxe(grip(.556),false,false));
    writeModel('court-sword',()=>greatsword(grip(Math.hypot(.07,.135,.104)),true));
}else if(duelistBuild){
    writeModel('duelist',()=>character(0),.94);
}else if(staffBuild){
    writeModel('warden-staff',()=>character(2),KING);
    writeModel('hunter-staff',()=>character(1));
}else if(swordBuild){
    writeModel('warden-sword',()=>character(2),KING);
    writeModel('hunter-sword',()=>character(1));
}else{
    writeModel('shield',shield);
    writeModel('pistol',pistol);
    writeModel('blade-left',()=>blade(-1));
    writeModel('blade-right',()=>blade(1));
    for(const [kind,name] of ['sentry','hunter','warden'].entries()){
        const size=kind===2?KING:1;
        writeModel(name,()=>character(kind),size);
        writeModel(name+'-far',()=>character(kind,true),size);
    }
    writeModel('warden-seated',()=>character(2,true,true),KING);
}
