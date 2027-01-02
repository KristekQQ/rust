// Regenerate the standalone Thalassa courier with node examples/thalassa/courier.mjs.
// The bind pose and joint order match gear.mjs's sentry. +Y up, +Z forward.
import { mkdirSync, writeFileSync } from 'node:fs';

const tau = Math.PI * 2;
const {sin, cos} = Math;
const add = (a,b) => a.map((v,i)=>v+b[i]);
const sub = (a,b) => a.map((v,i)=>v-b[i]);
const scale = (v,s) => v.map(x=>x*s);
const dot = (a,b) => a.reduce((r,v,i)=>r+v*b[i],0);
const cross = (a,b) => [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const length = v => Math.hypot(...v);
const unit = v => scale(v,1/length(v));
const mix = (a,b,t) => add(scale(a,1-t),scale(b,t));

const metal = 0, cloth = 1;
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

function plate(outline,z,depth,color,edge=bronze,material=metal,bevel=.13) {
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

const ivory = [.78,.73,.60], enamel = [.90,.85,.68], bronze = [.51,.28,.10];
const teal = [.021,.135,.145], deep = [.014,.047,.061], ink = [.012,.022,.029];
const red = [.72,.049,.025], scarlet = [.91,.097,.039], shade = [.34,.020,.023];
const light = [.19,.89,.73];

// Closed tapered sections around arbitrary joints. Rows describe longitudinal
// position, width, depth and an optional displacement toward the front.
function section(a, b, rows, color, material=metal, sides=14) {
    const axis = unit(sub(b,a));
    const right = unit(cross(Math.abs(axis[2])>.94 ? [0,1,0] : [0,0,1], axis));
    const front = cross(axis,right);
    const rings = rows.map(([t,w,d,z=0]) => Array.from({length:sides}, (_, i) => {
        const angle = i*tau/sides;
        return add(mix(a,b,t), add(scale(right,w*sin(angle)),scale(front,z+d*cos(angle))));
    }));
    face(color,material,rings[0],scale(axis,-1));
    face(color,material,rings.at(-1),axis);
    for(let i=0;i<rings.length-1;i++) for(let j=0;j<sides;j++){
        const next=(j+1)%sides, angle=(j+.5)*tau/sides;
        const outward=add(scale(right,sin(angle)),scale(front,cos(angle)));
        face(scale(color,.85+.15*Math.max(0,cos(angle))),material,
            [rings[i][j],rings[i][next],rings[i+1][next],rings[i+1][j]],outward);
    }
}

// Corrugated cloth ribbons with underside and narrow selvedges. The swept
// silhouette is authored in the rig's space so it reads in any flight pose.
function ribbon(rows,widthAxis,color){
    const steps=6;
    const points=rows.map(([x,y,z,width],i)=>Array.from({length:steps+1},(_,j)=>{
        const u=(j/steps)*2-1;
        return add([x,y,z],add(scale(widthAxis,u*width),
            [0,.025*cos(4*u+i*.61)*(1-u*u),.011*cos(6*u+i*.53)]));
    }));
    for(let i=0;i<rows.length-1;i++) for(let j=0;j<steps;j++){
        const quad=[points[i][j],points[i][j+1],points[i+1][j+1],points[i+1][j]];
        const edge=j===0||j===steps-1;
        face(edge?scarlet:scale(color,.78+(.20*(1+sin(j*1.77+i*.62)))/2),cloth,quad);
        face(edge?red:shade,cloth,quad.map(p=>add(p,[0,-.006,-.007])).reverse());
    }
}

function courier(){
    bone(pelvis,'Pelvis',0,[0,.963,0]);
    bone(chest,'Chest',pelvis,[0,1.19,.021]);
    bone(head,'Head',chest,[0,1.69,.058]);
    blendSkin(pelvis,chest,[0,1.04,0],[0,1.32,0]);
    section([0,1.69,.038],[0,.91,0],[
        [0,.102,.091],[.14,.186,.121],[.27,.216,.144],[.50,.174,.133],[.73,.142,.118],[.91,.176,.141],[1,.155,.132]
    ],deep,cloth);
    rigidSkin(chest);
    // Fitted enamel cuirass, copper cord and a teardrop badge.
    for(const s of [-1,1]){
        const reflect = outline => outline.map(([x,y])=>[s*x,y]);
        plate(reflect([[.010,1.528],[.129,1.545],[.205,1.455],[.165,1.317],[.048,1.270],[.010,1.366]]),.143,.100,ivory,bronze);
        plate(reflect([[.028,1.485],[.106,1.495],[.162,1.458],[.103,1.414],[.042,1.414]]),.196,.012,teal,teal);
        rod([s*.034,1.287,.165],[s*.138,1.325,.159],.009,.008,bronze,8);
        plate(reflect([[.026,1.547],[.157,1.573],[.198,1.48],[.145,1.371],[.039,1.40]]),-.089,.09,teal,bronze);
    }
    plate([[0,1.505],[.028,1.450],[0,1.412],[-.028,1.450]],.209,.011,light,bronze);
    rod([0,1.38,-.144],[0,1.53,-.147],.028,.034,ivory,8);
    rod([0,1.45,-.160],[0,1.50,-.166],.013,.018,light,8);
    section([0,1.716,.045],[0,1.551,.040],[
        [0,.091,.100],[.24,.124,.121],[.63,.151,.139],[1,.137,.129]
    ],red,cloth);
    rod([-.095,1.648,-.065],[-.132,1.618,-.101],.049,.030,scarlet,10,cloth);
    ribbon([
        [-.115,1.641,-.070,.044],[-.187,1.633,-.184,.061],[-.278,1.684,-.330,.055],
        [-.359,1.731,-.475,.045],[-.491,1.752,-.560,.040],[-.573,1.723,-.628,.007]
    ],[.29,.94,-.09],red);
    ribbon([
        [-.103,1.625,-.080,.039],[-.162,1.594,-.222,.047],[-.228,1.560,-.377,.046],
        [-.269,1.585,-.510,.035],[-.339,1.633,-.617,.023],[-.438,1.669,-.671,.005]
    ],[.39,.92,.06],scarlet);

    rigidSkin(pelvis);
    section([0,1.122,.013],[0,.947,0],[
        [0,.147,.124],[.20,.174,.149],[.60,.187,.153],[.85,.181,.145],[1,.158,.131]
    ],ink,cloth);
    section([0,1.094,.013],[0,1.003,.008],[
        [0,.173,.151],[.14,.193,.162],[.85,.195,.161],[1,.179,.146]
    ],teal);
    plate([[0,1.123],[.063,1.075],[.050,1.015],[-.050,1.015],[-.063,1.075]],.167,.038,ivory,bronze);
    plate([[0,1.099],[.024,1.065],[0,1.029],[-.024,1.065]],.191,.012,red,bronze);
    for(const s of [-1,1]){
        const x=s*.20, y=1.054, z=-.025;
        const point = (ox,oy=0,oz=0)=>[x+s*ox,y+oy,z+oz];
        rod(point(-.034),point(.082),.099,.089,ink,18);
        rod(point(.005),point(.086),.079,.077,bronze,20);
        for(let i=0;i<5;i++) rod(point(.014+i*.013),point(.020+i*.013),.083,.084,teal,20);
        rod(point(.070),point(.098),.096,.092,ivory,20);
        rod(point(.098),point(.109),.066,.061,deep,18);
        rod(point(.110),point(.124),.028,.024,light,14);
        for(let i=0;i<8;i++){
            const angle=i*tau/8, uy=sin(angle)*.044, uz=cos(angle)*.044;
            rod(point(.106,uy,uz),point(.114,uy,uz),.009,.008,bronze,7);
        }
        rod(point(.021,-.077,-.032),point(.039,-.111,-.074),.029,.018,bronze,10);
        ribbon([[s*.113,1.075,-.104,.059],[s*.149,.972,-.202,.074],
            [s*.195,.831,-.328,.064],[s*.235,.790,-.488,.053],
            [s*.285,.775,-.626,.042],[s*.343,.803,-.718,.006]],[s*.95,.18,.22],s<0?red:scarlet);
    }

    for(const s of [-1,1]){
        const left=s<0, b=limbBones[left?0:1], side=left?'Left':'Right';
        const lead=left?.182:-.122;
        const hip=[.116*s,.963,0], knee=[.214*s,.526,lead*.76+.061], ankle=[.238*s,.127,lead];
        const shoulder=[s*.245,1.552,.038];
        const elbow=left?[-.376,1.257,.16]:[.368,1.219,-.01];
        const hand=left?[-.302,1.322,.467]:[.322,1.002,.224];
        bone(b.hip,side+'Hip',pelvis,hip);
        bone(b.knee,side+'Knee',b.hip,knee);
        bone(b.ankle,side+'Ankle',b.knee,ankle);
        bone(b.shoulder,side+'Shoulder',chest,shoulder);
        bone(b.elbow,side+'Elbow',b.shoulder,elbow);
        bone(b.hand,side+'Hand',b.elbow,hand);

        blendSkin(b.hip,b.knee,mix(hip,knee,.75),mix(hip,knee,1.07));
        section(hip,knee,[[0,.100,.102],[.24,.107,.116],[.60,.094,.095],[1.09,.067,.077]],deep,cloth);
        section(hip,knee,[[.13,.089,.045,.089],[.29,.095,.047,.095],[.59,.061,.041,.087],[.68,.041,.029,.074]],teal);
        rigidSkin(b.knee);
        section(add(knee,[0,.092,.064]),add(knee,[0,-.104,.065]),[
            [0,.030,.037],[.22,.079,.049],[.53,.083,.061],[.89,.048,.042],[1,.026,.031]
        ],ivory);
        blendSkin(b.knee,b.ankle,mix(knee,ankle,.77),mix(knee,ankle,1.08));
        section(knee,ankle,[[.02,.067,.072],[.24,.088,.083],[.45,.077,.082],[.79,.054,.062],[1.07,.062,.060]],deep,cloth);
        section(knee,ankle,[[.21,.058,.030,.073],[.36,.068,.035,.080],[.72,.043,.028,.064],[.87,.028,.021,.055]],ivory);
        section(knee,ankle,[[.33,.048,.016,.112],[.48,.051,.022,.107],[.75,.026,.012,.088]],teal);
        rigidSkin(b.ankle);
        section(add(ankle,[0,.073,0]),add(ankle,[0,-.127,0]),[
            [0,.063,.071],[.34,.073,.093,.017],[.61,.081,.127,.067],
            [.87,.082,.141,.069],[.94,.087,.148,.073],[1,.085,.141,.072]
        ],teal);
        section(add(ankle,[0,-.100,0]),add(ankle,[0,-.127,0]),[
            [0,.087,.147,.072],[.74,.087,.148,.073],[1,.085,.141,.072]
        ],ink,cloth);
        for(let i=0;i<3;i++) rod(add(ankle,[-.047,-.050+i*.012,.155-i*.025]),
            add(ankle,[.047,-.050+i*.012,.158-i*.025]),.008,.008,bronze,7);

        blendSkin(b.shoulder,b.elbow,mix(shoulder,elbow,.72),mix(shoulder,elbow,1.10));
        section(shoulder,elbow,[[-.08,.087,.093],[.25,.100,.107],[.60,.081,.087],[1.10,.058,.064]],deep,cloth);
        rigidSkin(b.shoulder);
        for(let i=0;i<3;i++){
            const t=i*.18, a=add(mix(shoulder,elbow,t),[s*.032,.053-i*.017,.011]);
            const z=add(a,[s*.049,-.129,.017]);
            section(a,z,[[0,.056,.091],[.28,.114,.120],[.73,.111,.113],[1,.091,.094]],i===0?ivory:i===1?teal:bronze);
        }
        blendSkin(b.elbow,b.hand,mix(elbow,hand,.74),hand);
        section(elbow,hand,[[-.07,.058,.062],[.22,.079,.081],[.51,.062,.066],[.94,.047,.051]],deep,cloth);
        section(elbow,hand,[[.18,.056,.043,.046],[.30,.078,.050,.044],[.70,.052,.044,.034],[.80,.039,.033,.031]],ivory);
        section(elbow,hand,[[.76,.054,.062],[.83,.061,.067],[.92,.057,.063]],bronze);
        rigidSkin(b.hand);
        const gripDir=unit([-.62,.653,.439]), along=unit(cross(gripDir,[0,0,1]));
        const finger=(j,t,d)=>add(hand,add(scale(gripDir,j*1.04),add(scale(along,t*1.04),[0,0,d*1.04])));
        section(finger(-.061,0,0),finger(.062,0,0),[
            [0,.035,.033],[.22,.052,.046],[.73,.053,.049],[1,.040,.035]
        ],teal,metal,12);
        for(let j=0;j<4;j++){
            const at=(t,d)=>finger((j-1.5)*.026,t*s,d);
            rod(at(.040,.027),at(-.013,.051),.015,.014,ivory,8);
            rod(at(-.013,.051),at(-.045,.014),.014,.011,deep,8);
        }
        rod(finger(.056,-.030*s,-.022),finger(.034,-.047*s,.044),.019,.017,bronze,8);
        rod(finger(.034,-.047*s,.044),finger(.007,-.021*s,.061),.018,.014,teal,8);
    }

    rigidSkin(head);
    // Closed ceramic helmet with a swept crown ridge, recessed dark visor,
    // cheek vanes and asymmetric brass earpieces.
    shell([[0,1.696,.073,.060,.069],[0,1.739,.060,.095,.105],
        [0,1.822,.054,.106,.112],[0,1.907,.036,.102,.107],
        [0,1.956,-.004,.074,.083],[0,1.978,-.028,.027,.049]],
    ivory,18);
    shell([[0,1.784,.085,.098,.090],[0,1.818,.080,.110,.106],
        [0,1.860,.069,.112,.117],[0,1.889,.058,.103,.106]],ink,20);
    const crest = [
        [0,1.872,.163],[0,1.935,.139],[0,1.985,.053],[0,2.008,-.099],
        [0,1.968,-.185],[0,1.892,-.103],[0,1.880,-.004]
    ];
    for(const s of [-1,1]){
        for(let i=0;i<crest.length-1;i++){
            const root = point => [s*.034,point[1]-.028,point[2]];
            face(i<2?teal:deep,metal,[crest[i],root(crest[i]),root(crest[i+1]),crest[i+1]],[s,1,0]);
        }
        // Visor rises in the middle and tapers toward the ear.
        const visor=[[s*.011,1.87,.184],[s*.064,1.856,.166],[s*.102,1.841,.126]];
        for(let i=0;i<visor.length-1;i++) rod(visor[i],visor[i+1],.0055,.0044,light,8);
        const cheek=[[s*.019,1.797,.161],[s*.082,1.831,.154],[s*.105,1.820,.124],
            [s*.101,1.756,.108],[s*.049,1.724,.134],[s*.024,1.742,.155]];
        face(enamel,metal,cheek,[s,0,1]);
        rod(cheek[1],cheek[2],.008,.009,bronze,8);
        rod([s*.098,1.833,.028],[s*.122,1.833,.028],.049,.043,teal,14);
        rod([s*.122,1.833,.028],[s*.132,1.833,.028],.030,.028,bronze,14);
        rod([s*.132,1.833,.028],[s*.137,1.833,.028],.018,.017,s<0?scarlet:light,12);
        // Long, angled accents interrupted by the earpiece.
        rod([s*.086,1.897,-.029],[s*.070,1.875,-.111],.012,.009,teal,8);
        rod([s*.079,1.876,-.044],[s*.054,1.852,-.117],.009,.007,bronze,8);
    }
    const chin = [[-.043,1.740,.139],[-.038,1.775,.164],[.037,1.775,.164],[.044,1.740,.139]];
    face(teal,metal,chin,[0,0,1]);
}

function writeModel() {
    const name="courier";
    groups=Array.from({length:2},()=>({
        positions:[],normals:[],colors:[],indices:[],joints:[],weights:[]
    }));
    bones=[];
    skinBinding=null;
    courier();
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
        {name:'Lacquered armor',doubleSided:true,pbrMetallicRoughness:{metallicFactor:.21,roughnessFactor:.46}},
        {name:'Dyed fabric',doubleSided:true,pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:.93}}
    ];
    const primitives=groups.flatMap((group,material)=>group.indices.length ? [{
        attributes:{POSITION:accessor(group.positions,3,true),NORMAL:accessor(group.normals,3),COLOR_0:accessor(group.colors,3),
            JOINTS_0:accessor(group.joints,4,false,true),WEIGHTS_0:accessor(group.weights,4)},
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
            nodes.push({name:joint.name,translation:sub(joint.position,parentPosition)});
            (nodes[joint.parent].children??=[]).push(index);
            joints.push(index);
            inverseBind.push(1,0,0,0, 0,1,0,0, 0,0,1,0, ...scale(joint.position,-1),1);
        }
        skins=[{joints,skeleton:pelvis,inverseBindMatrices:accessor(inverseBind,16)}];
    }
    const model={asset:{version:'2.0',generator:'Thalassa Courier'},scene:0,
        scenes:[{nodes:[0]}],nodes,meshes:[{primitives}],skins,materials,bufferViews:views,
        accessors,buffers:[{byteLength:bytes}]};
    const json=Buffer.from(JSON.stringify(model));
    const chunk=Buffer.alloc((json.length+3)&~3,32);
    json.copy(chunk);
    const u32=(...values)=>Buffer.from(new Uint32Array(values).buffer);
    const glb=Buffer.concat([u32(0x46546c67,2,28+chunk.length+bytes,chunk.length,0x4e4f534a),
        chunk,u32(bytes,0x004e4942),...parts]);
    const output=new URL('../../output/thalassa-web/motion/art/',import.meta.url);
    mkdirSync(output,{recursive:true});
    writeFileSync(new URL('courier.glb',output),glb);
    const triangles=groups.reduce((sum,g)=>sum+g.indices.length/3,0);
    console.log(`${name}  ${triangles} triangles  ${glb.length} bytes`);
}

writeModel();
