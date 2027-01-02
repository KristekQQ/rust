// node examples/thalassa-attacks/porcelain.mjs [path to the original 1536x1024 turnaround]
// Body only. The supplied turnaround is the UV atlas; the embedded copy is also
// the fallback source for rebakes. Use the live Thalassa armature and inverse binds.
import {readFileSync, writeFileSync} from 'node:fs';
const path=name=>new URL(name,import.meta.url);
function unpack(name){
    const b=readFileSync(path(name)), start=20+b.readUInt32LE(12);
    const j=JSON.parse(b.subarray(20,start).toString());
    const view=i=>{const a=j.bufferViews[i],p=start+8+(a.byteOffset||0);return b.subarray(p,p+a.byteLength);};
    return {j,view};
}
const {j:donor,view}=unpack('hunter-staff.glb');
const file='porcelain.glb';
function embedded(){const {j,view}=unpack(file);return view(j.images[0].bufferView);}
const atlas=process.argv[2]?readFileSync(process.argv[2]):embedded();
if(atlas.readUInt32BE(16)!==1536||atlas.readUInt32BE(20)!==1024)throw Error('Use original turnaround');
const {PI,sin,cos,hypot,exp,abs,max,min}=Math;
const add=(a,b)=>a.map((v,k)=>v+b[k]),sub=(a,b)=>a.map((v,k)=>v-b[k]);
const mul=(a,t)=>a.map(v=>v*t),dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
const norm=a=>mul(a,1/(hypot(...a)||1)), mix=(a,b,t)=>add(a,mul(sub(b,a),t));
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a];
const at=(p,...args)=>{for(let i=0;i<args.length;i+=2)p=add(p,mul(args[i],args[i+1]));return p};
const X=[1,0,0], Y=[0,1,0], Z=[0,0,1];
const bones=[[0,0,0]], nodes=structuredClone(donor.nodes);
nodes[0].name='Porcelain · Tsukishiro';
for(const [i,n] of nodes.entries())for(const k of n.children||[])bones[k]=add(bones[i],nodes[k].translation);
const batches=[0,1].map(()=>({p:[],n:[],uv:[],rgb:[],b:[],ix:[]}));
const brass=[.56,.342,.148], trim=[.94,.681,.335], shadow=[.029,.021,.022], iron=[.107,.082,.067],ivory=[.81,.735,.6];
const glaze=[1,1,1];
let joint=1;
function vertex(g,p,n,c,uv){
    const idx=g.p.length/3;g.p.push(...p);g.n.push(...n);g.rgb.push(...c);
    g.b.push(joint-1,0,0,0);if(uv)g.uv.push(uv[0]/1536,uv[1]/1024);
    return idx;
}
// Closed lathed sections with shared smooth normals, independently unwrapped
// back, side and front islands. No skin weight crosses a mechanical seam.
function loft(rows,segments,point,color=glaze,texture=null,breaks=[0,1],caps=true){
    const g=batches[texture?0:1];
    const v=rows.map(row=>Array.from({length:segments},(_,i)=>point(row,(i/segments-.5)*2*PI)));
    const n=v.map((ring,j)=>ring.map((p,i)=>{
        const across=sub(ring[(i+1)%segments],ring[(i+segments-1)%segments]);
        const down=sub(v[min(j+1,v.length-1)][i],v[max(0,j-1)][i]);
        return norm(cross(down,across));
    }));
    for(let b=1;b<breaks.length;b++){
        const start=Math.round(segments*breaks[b-1]),end=Math.round(segments*breaks[b]);
        for(let j=0;j<rows.length;j++)for(let k=start;k<=end;k++){
            const i=k%segments,a=(k/segments-.5)*2*PI;
            const uv=texture?.(rows[j],a,b-1);
            const id=vertex(g,v[j][i],n[j][i],typeof color==='function'?color(rows[j],a):color,uv);
            if(j&&k>start){
                const s=end-start+1;
                g.ix.push(id-s-1,id-1,id-s,id-s,id-1,id);
            }
        }
    }
    if(!caps)return;
    for(const j of (caps==='end'?[v.length-1]:[0,v.length-1])){
        const ring=v[j],g=batches[1],idx=g.p.length/3;
        const axis=norm(cross(sub(ring[1],ring[0]),sub(ring[2],ring[1])));
        const c=texture?iron:typeof color==='function'?color(rows[j],0):color;
        for(const p of ring)vertex(g,p,mul(axis,j?-1:1),c);
        for(let k=1;k+1<segments;k++)g.ix.push(idx,idx+(j?k+1:k),idx+(j?k:k+1));
    }
}
function axes(down,front=Z){
    const r=norm(cross(abs(dot(down,front))>.995?Y:front,down));
    return [r,cross(down,r)];
}
function rod(a,b,r,e,c=brass,k=10,caps=true){
    const down=norm(sub(b,a)),[u,v]=axes(down);
    loft([[a,r],[b,e]],k,([p,w],t)=>at(p,u,w*sin(t),v,w*cos(t)),c,null,[0,1],caps);
}
function ball(p,s,c,seg=10,rings=6,basis=[X,Y,Z]){
    const [u,v,w]=basis;
    loft(Array.from({length:rings+1},(_,i)=>PI*(.005+.99*i/rings)),seg,
        (a,t)=>at(p,u,s[0]*sin(a)*sin(t),v,s[1]*cos(a),w,s[2]*sin(a)*cos(t)),c,null,[0,1],false);
}
function stud(p,axis,r,hi=true){
    // A single turned part instead of five intersecting capped cylinders.
    const [u,v]=axes(axis);
    const rows=r<.012?[[-.5,1,iron],[.05,.94,brass],[.2,.69,trim],[.26,.4,iron]]:
        [[-.44,1,iron],[0,.975,iron],[.08,.88,brass],[.117,.71,shadow],
         [.166,.63,brass],[.26,.5,hi?trim:brass],[.28,.27,iron]];
    loft(rows,r<.012?6:10,([h,w],t)=>at(p,axis,h*r,u,sin(t)*w*r,v,cos(t)*w*r),
        row=>row[2],null,[0,1],'end');
}
function jointBall(p,r,axis=X){
    ball(p,[r,r,r],iron,12,6);
    for(const s of [-1,1])stud(at(p,axis,r*.83*s),mul(axis,s),r*.62);
}
// Body rows: centre Y, width and depth radii, Z offset, atlas Y,
// front half-width, back half-width. Raised tracks stop at the edge.
const bodyRow=([y,w,d,z],t)=>[w*sin(t),y,z+d*cos(t)];
function torso(rows,seg=28,sculpt=bodyRow){
    loft(rows,seg,sculpt,glaze,([,,,,v,w,b],t,s)=>{
        const front=s===1;
        return [front?285+sin(t)*w:1074-sin(t)*(b??w),v];
    },[0,.25,.75,1]);
}
function seam(y,w,d,z,dy=.005,c=brass){
    loft([[y+dy,w*.98,d*.98,z],[y,w,d,z],[y-dy,w*.985,d*.985,z]],24,bodyRow,c);
}
function collar(a,b,r){
    const p=t=>mix(a,b,t);
    rod(a,b,r*.9,r*.9,iron,12,false);
    for(const [x,y,k] of [[.06,.22,1],[.255,.29,.97],[.72,.76,.98],[.79,.94,1]]){
        rod(p(x),p(y),r*k,r*k,x===.06||y===.94?brass:trim,12,false);
    }
}
joint=1;
torso([[1.154,.121,.092,.008,301,43],[1.121,.132,.102,.008,316,49],[1.071,.16,.118,.008,337,60],
    [1.035,.176,.125,.006,355,72],[1.022,.17,.119,.007,369,75]]);
seam(1.021,.17,.119,.007);
seam(1.148,.121,.092,.008,.006,iron);
torso([[1.022,.15,.113,.005,375,65],[1.0,.172,.12,0,383,69],[.976,.179,.119,-.006,394,69],
    [.93,.149,.111,-.002,420,53],[.89,.089,.092,.004,444,37],[.869,.045,.059,.011,456,24]],24,
    ([y,w,d,z],t)=>[sin(t)*w,y+.05*sin(t)**2*max(0,(1-y)*6),z+cos(t)*d]);
collar([0,1.128,.01],[0,1.246,.02],.104);
joint=2;
torso([[1.307,.109,.094,.021,263,48],[1.255,.105,.093,.018,278,45],
    [1.21,.098,.09,.014,293,41],[1.176,.10,.088,.011,306,38],[1.134,.099,.085,.011,316,37]],20);
seam(1.151,.105,.09,.01,.004);
torso([[1.629,.061,.062,.032,172,26],[1.608,.112,.084,.031,179,52],
    [1.586,.174,.104,.026,187,62],[1.559,.194,.118,.022,196,63],
    [1.531,.199,.13,.021,207,67],[1.49,.195,.139,.021,219,66],[1.458,.19,.139,.021,231,65],
    [1.423,.184,.131,.02,245,63],[1.392,.166,.126,.018,254,60],[1.368,.156,.121,.016,265,54],
    [1.311,.141,.111,.014,278,51],[1.267,.128,.103,.015,290,45],[1.255,.123,.096,.014,294,43]],36,
    (r,t)=>{
        let [x,y,z]=bodyRow(r,t);
        const plate=exp(-(((abs(x)-.084)/.074)**2+((y-1.46)/.069)**2)*1.12);
        z+=max(0,cos(t))*(.084*plate-.014*exp(-((x/.016)**2)));
        if(y<1.32)y+=.045*(1-abs(sin(t)))*max(0,cos(t))*min(1,(1.32-y)/.05);
        return [x,y,z];
    });
collar([0,1.611,.037],[0,1.744,.057],.061);
// Fluted dark bronze neck between two raised stops.
for(let k=0;k<12;k++){
    const a=PI*k/6;
    const p=t=>[.054*sin(a),1.639+.070*t,.041+.011*t+.054*cos(a)];
    rod(p(0),p(1),.005,.0046,k%2?iron:brass,6,false);
}
seam(1.673,.062,.062,.047,.004,trim);
seam(1.619,.082,.077,.033,.004,trim);
seam(1.596,.145,.096,.031,.003,brass);

// Kabuki mask. Separate profile islands at the temples keep the porcelain
// decoration, sockets, cheek ridges, nose and grin aligned in close-up.
joint=3;
const headY=v=>1.977-(v-12)*.00206;
const gauss=(x,w)=>exp(-((x/w)**2));
const faceRows=[[13,8,11,6,9],[15,17,20,7,17],[20,27,32,8,27],[27,37,43,9,38],
 [35,44,50,10,44],[44,48,54,10,48],[50,50,55,10,50],[55,51,55,10,51],
 [61,51,55,10,51],[66,51,55,10,51],[71,51,56,10,51],[75,51,56,10,51],
 [79,50,56,10,50],[83,49,56,10,49],[89,47,55,10,47],[94,45,54,9,45],
 [99,43,52,7,43],[105,40,49,4,40],[111,37,44,1,37],[117,34,41,-2,34],
 [121,31,37,-6,32],[126,27,32,-11,27],[131,25,26,-18,22],[136,21,21,-24,18],
 [141,14,14,-30,10],[143,7,7,-32,7]];
loft(faceRows,48,([v,w,d,offset],t)=>{
    const x=sin(t)*w,y=headY(v),f=max(0,cos(t));
    const brow=4*gauss(abs(x)-22,14)*gauss(v-48,.95*6);
    const socket=10*gauss(abs(x)-23,12)*gauss(v-61,6);
    const bridge=(8*gauss(v-63,18)+9*gauss(v-75,5))*gauss(x,6.6);
    const lip=3*gauss(v-88,4)*gauss(x,24)+3*gauss(v-122,4)*gauss(x,15);
    const hollow=18*gauss(v-106,12)*gauss(x,17);
    const cheek=7*gauss(abs(x)-31,10)*gauss(v-77,9);
    return [x*.00213,y,.064+.00223*(d*cos(t)-offset+f*(bridge+brow-socket+cheek+lip-hollow))];
},glaze,([v,w,d,offset,b],t,s)=>{
    if(s===2)return [285+sin(t)*w*.99,v];
    if(s===1||s===3)return [676+offset-d*cos(t),min(140,v)];
    return [1074-sin(t)*b,max(15,min(123,v))];
},[0,1/6,1/3,2/3,5/6,1]);
for(const s of [-1,1]){
    const ear=[s*.105,1.825,.042];
    ball(ear,[.019,.044,.026],brass,12);
    stud(add(ear,[s*.011,0,.001]),[s,0,0],.025);
    // A curled hinge follows the temple. The little fasteners are all
    // rigid parts of the mask, so there is no secondary motion to simulate.
    const jaw=t=>[s*(.113-.038*t*t),1.861-.115*t,.062+.049*t];
    for(let i=0;i<5;i++)rod(jaw(i/5),jaw((i+1)/5),.004,.0038,brass,6,false);
    // Split lobe, hinge and suspended ear finial.
    ball([s*.101,1.768,.057],[.008,.014,.009],trim,8,4);
    rod([s*.101,1.768,.057],[s*.101,1.79,.044],.003,.005,brass,7);
    for(let i=0;i<5;i++){
        const a=i*.68-1.6;
        const p=[s*(.109+cos(a)*.008),1.847+.047*sin(a),.046+.041*cos(a)];
        if(i%2)inlay([0,0,0],s,.012,p);
        else {
            ball(p,[.013,.014,.013],brass,8,4);
            stud(add(p,[s*.006,0,.008]),[s*.48,0,.877],.009);
        }
    }
}
// Recessed gold mechanisms inside the smile, below the sculpted upper lip.
for(let i=-3;i<=3;i++){
    const p=[i*.008,headY(106-abs(i)*.45),.127-abs(i)*.0008];
    rod(add(p,[0,-.009,0]),add(p,[0,.008,0]),.0028,.0032,i%2?brass:iron,6);
}
function inlay(center,s,r,origin){
    const normal=norm([s*.7,.05,.714]),tangent=[normal[2],0,-normal[0]];
    const p=at(origin,normal,r*center[2],tangent,center[0]*r,Y,center[1]*r);
    const basis=[tangent,Y,normal];
    ball(p,[.95*r,r,.74*r],ivory,8,5,basis);
    const q=at(p,Y,-.56*r);
    ball(q,[.58*r,.65*r,.63*r],brass,6,4,basis);
    for(const dir of [-1,1]){
        ball(at(p,tangent,.38*r*dir,normal,.633*r),[.26*r,.28*r,.135*r],shadow,5,3,basis);
    }
}
function skulls(p,s,r){
    inlay([0,0,0],s,r,p);
    inlay([1.62*s,1.36,-.46],s,r*.75,p);
    inlay([1.04*s,-2.05,-.36],s,r*.67,p);
}
for(const s of [-1,1]){
    const leg=s<0?4:10, arm=leg+3;
    const [hip,knee,ankle,shoulder,elbow,hand]=bones.slice(leg,leg+6);
    // Orient the atlas along the bone, independent of the staggered bind pose.
    // Back UVs use the reverse view; mirrored islands share the clean lettered edge.
    function sleeve(a,b,rows,count=16){
        const d=norm(sub(b,a)),[right,front]=axes(d);
        const point=([t,w,h],rad)=>at(mix(a,b,t),right,sin(rad)*w,front,cos(rad)*h);
        loft(rows,count,point,glaze,([,,,v,offset,width,bOffset,bWidth],rad,k)=>{
            const f=k===1;
            return [f?285+offset*s+sin(rad)*width:1074-(bOffset??offset)*s-sin(rad)*(bWidth??width),v];
        },[0,.25,.75,1]);
    }
    function rim(a,b,t,r,h=.009,c=brass){
        rod(mix(a,b,t-h),mix(a,b,t+h),r,r*.997,c,14);
    }
    joint=leg;
    jointBall(hip,.092,[s,0,0]);
    sleeve(hip,knee,[[.064,.086,.091,424,51,36],[.099,.098,.101,434,52,38],
        [.179,.108,.115,453,54,40],[.31,.109,.115,484,56,39],[.48,.101,.104,518,58,39],
        [.66,.088,.09,551,59,35],[.814,.071,.074,579,60,30],[.868,.068,.071,592,61,28],
        [.89,.066,.066,597,61,27]],20);
    rim(hip,knee,.883,.069);
    const thigh=mix(hip,knee,s<0?.36:.454);
    skulls(add(thigh,[s*.086,0,.06]),s,.017);
    joint=leg+1;
    jointBall(knee,.065);
    sleeve(knee,ankle,[[.127,.059,.063,664,65,24],[.14,.064,.066,669,65,25],
      [.25,.074,.078,694,66,29],[.37,.074,.078,724,67,29],
      [.51,.063,.071,760,69,26],[.71,.05,.054,813,72,21],[.848,.044,.047,846,74,19],
      [.882,.048,.048,858,74,20],[.9,.047,.048,865,74,20]],16);
    rim(knee,ankle,.127,.062);rim(knee,ankle,.896,.048);
    skulls(add(mix(knee,ankle,.36),[s*.06,.014,.038]),s,.013);
    joint=leg+2;
    jointBall(ankle,.046);
    // The ankle is 127 mm off the floor in this rig. Heel, instep, shoe
    // opening and curled toes remain independently readable from above.
    const shoe=[[.026,.041,.046,.006,899,77,18],[.011,.052,.054,.009,906,77,21],
        [-.019,.058,.061,.012,917,79,22],[-.046,.063,.095,.044,931,80,26],
        [-.079,.077,.122,.067,943,86,32],[-.104,.078,.121,.064,952,88,31],
        [-.122,.073,.115,.063,962,89,29]];
    loft(shoe,16,([y,w,h,z],rad)=>add(ankle,[w*sin(rad)+s*z*.17,y,z+h*cos(rad)]),glaze,
        ([,,,,v,c,w],t)=>[285+s*c+w*sin(t),v]);
    for(let i=0;i<5;i++){
        const r=.018-.00148*i;
        const p=add(ankle,[s*(-.033+i*.029),-.124+r,.188-i*.007]);
        ball(p,[r,.98*r,1.92*r],ivory,8,5);
        rod(add(p,[0,0,-.004]),add(p,[0,0,.001]),r*1.03,r,brass,8);
    }
    joint=arm;
    const dir=norm(sub(elbow,shoulder));
    jointBall(shoulder,.072);
    sleeve(shoulder,elbow,[[-.206,.028,.034,178,76,6],[-.169,.049,.049,182,79,10],
      [-.113,.069,.069,191,85,11],[-.04,.077,.078,204,89,11],
      [.045,.081,.084,214,92,10],[.065,.079,.084,217,93,9]],16);
    stud(at(shoulder,Z,.068,dir,.004),Z,.031);
    sleeve(shoulder,elbow,[[.176,.048,.051,225,91,11,86,10],[.209,.057,.058,232,93,13,87,12],
      [.352,.059,.061,248,100,14,95,13],[.502,.053,.055,265,106,14,102,13],[.695,.047,.047,286,117,13,112,13],
      [.785,.047,.047,295,121,12,117,13],[.815,.043,.045,299,124,12,118,12]]);
    rim(shoulder,elbow,.805,.046);
    joint=arm+1;
    jointBall(elbow,.048);
    sleeve(elbow,hand,[[.096,.049,.049,315,136,14,132,14],[.14,.056,.055,322,140,16,136,15],
        [.285,.059,.058,337,147,16,144,16],[.435,.053,.052,355,157,15,155,15],
        [.63,.042,.044,378,173,12,171,11],[.816,.034,.036,398,184,10,183,10],[.854,.035,.035,404,188,10,186,10]]);
    rim(elbow,hand,.095,.05);
    rim(elbow,hand,.849,.036);
    skulls(at(mix(elbow,hand,.28),axes(norm(sub(hand,elbow)))[0],s*.043,
        axes(norm(sub(hand,elbow)))[1],.038),s,.012);
    collar(mix(elbow,hand,.84),mix(elbow,hand,.98),.029);
    joint=arm+2;
    const u=norm(sub(bones[15],bones[9])),r=norm(cross(u,Z)),v=cross(r,u);
    const grip=(h,x,d)=>at(hand,u,h,r,x*s,v,d);
    // Curved hand plates and individual ivory phalanges around a real shaft.
    loft([[-.055,.03],[-.037,.044],[.033,.046],[.055,.03]],12,([h,w],t)=>grip(h,w*sin(t)*s,-.035-.02*cos(t)),glaze,
        ([h],t)=>[493+sin(t)*14,444+h*240]);
    for(let j=0;j<4;j++){
        const h=(j-1.5)*.024;
        const knuckles=[[.008,-.041],[.036,-.02],[.037,.015],[.006,.038],[-.02,.031]].map(([x,z])=>grip(h,x,z));
        for(let i=0;i<4;i++){
            const [a,b]=knuckles.slice(i,i+2);
            rod(a,mix(a,b,.92),.0118,.011,ivory,7);
            rod(mix(a,b,.92),b,.0108,.0095,brass,6,false);
        }
    }
    rod(grip(.05,-.02,-.036),grip(.021,-.044,.009),.016,.015,ivory,8);
    rod(grip(.021,-.044,.009),grip(.004,-.016,.049),.015,.013,ivory,8);
}


// One skinned mesh, one glaze atlas, one metal pass. Use compact, exact
// normalized joint weights and indexed 16-bit surfaces on both renderers.
const parts=[],bufferViews=[],accessors=[];
let size=0;
function pack(array){
    const data=Buffer.from(array.buffer,array.byteOffset,array.byteLength);
    const id=bufferViews.push({buffer:0,byteOffset:size,byteLength:data.length})-1;
    const padded=Buffer.alloc((data.length+3)&~3);data.copy(padded);
    parts.push(padded);size+=padded.length;
    return id;
}
function acc(array,type,componentType,count,extra={}){
    return accessors.push({bufferView:pack(array),componentType,type,count,...extra})-1;
}
const skin=structuredClone(donor.skins[0]);
skin.inverseBindMatrices=acc(view(donor.accessors[skin.inverseBindMatrices].bufferView),'MAT4',5126,15);
const primitives=batches.map(({p,n,uv,rgb,b,ix},material)=>{
    const count=p.length/3,low=[Infinity,Infinity,Infinity],high=low.map(v=>-v);
    if(count>65535||n.length!==p.length||!p.every(Number.isFinite)||!n.every(Number.isFinite)
        ||!uv.every(x=>x>=0&&x<=1)||ix.some(i=>i<0||i>=count))throw Error('Invalid primitive');
    p.forEach((v,i)=>{low[i%3]=min(low[i%3],v);high[i%3]=max(high[i%3],v);});
    const attributes={
        POSITION:acc(new Float32Array(p),'VEC3',5126,count,{min:low,max:high}),
        NORMAL:acc(new Float32Array(n),'VEC3',5126,count),
        JOINTS_0:acc(new Uint8Array(b),'VEC4',5121,count),
        WEIGHTS_0:acc(Uint8Array.from(b,(_,i)=>i%4?0:255),'VEC4',5121,count,{normalized:true}),
    };
    if(uv.length)attributes.TEXCOORD_0=acc(new Float32Array(uv),'VEC2',5126,count);
    else attributes.COLOR_0=acc(Uint8Array.from({length:count*4},(_,i)=>i%4===3?255:Math.round(rgb[Math.floor(i/4)*3+i%4]*255)),'VEC4',5121,count,{normalized:true});
    console.log(material,ix.length/3,'triangles',count,'vertices, bounds',low,high);
    return {attributes,indices:acc(new Uint16Array(ix),'SCALAR',5123,ix.length),material};
});
const image=pack(atlas);
const doc={asset:{version:'2.0',generator:'Thalassa · Cobalt tide'},scene:0,scenes:[{nodes:[0]}],nodes,skins:[skin],
    meshes:[{name:'Kintsugi',primitives}],accessors,bufferViews,buffers:[{byteLength:size}],
    images:[{bufferView:image,mimeType:'image/png'}],samplers:[{wrapS:33071,wrapT:33071,minFilter:9987,magFilter:9729}],
    textures:[{sampler:0,source:0}],materials:[
        {name:'Crackle glaze · underglaze cobalt',pbrMetallicRoughness:{baseColorTexture:{index:0},metallicFactor:.044,roughnessFactor:.315}},
        {name:'Antique gilt · burnished joints',pbrMetallicRoughness:{metallicFactor:.57,roughnessFactor:.38}}
    ]};
const bytes=Buffer.from(JSON.stringify(doc)),json=Buffer.alloc((bytes.length+3)&~3,32);bytes.copy(json);
const u32=(...v)=>Buffer.from(new Uint32Array(v).buffer);
const glb=Buffer.concat([u32(0x46546c67,2,28+json.length+size,json.length,0x4e4f534a),json,u32(size,0x004e4942),...parts]);
writeFileSync(path(file),glb);
console.log(file,glb.length,'bytes');
