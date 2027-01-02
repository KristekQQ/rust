// The prisoner above the court. One opaque, articulated silhouette. All
// positions are authored in metres; only joint rotations change at runtime.
const {sin,cos,PI}=Math,tau=2*PI;
const add=(a,b)=>a.map((v,i)=>v+b[i]);
const sub=(a,b)=>a.map((v,i)=>v-b[i]);
const mul=(a,k)=>a.map(v=>v*k);
const cross=([x,y,z],[u,v,w])=>[y*w-z*v,z*u-x*w,x*v-y*u];
const unit=p=>mul(p,1/Math.hypot(...p));
const along=(a,b,t)=>add(a,mul(sub(b,a),t));
const lerp=(a,b,t)=>a.map((v,i)=>v+(b[i]-v)*t);
const coal=[.006,.002,.006],oxblood=[.092,.009,.006],heat=[1,.104,.007];

export function prisoner(g){
    const joints=[];
    g.joints=[];g.weights=[];g.uv=[];
    const bone=(pivot,parent,turn)=>joints.push({pivot,parent,turn})-1;
    const root=bone([-39,68,-12],null,t=>[.034*sin(t*2),.047*cos(t),.042*sin(3*t)]);
    function vertex(p,c,joint){
        const i=g.positions.length/3;
        g.positions.push(...p);g.normals.push(0,0,1);g.colors.push(...c);
        g.joints.push(joint,0,0,0);g.weights.push(1,0,0,0);
        return i;
    }
    function sweep(joint,path,kind='hide',n=10){
        let u;
        for(let i=0;i<path.length;i++){
            const [p,r,w=r]=path[i],base=g.positions.length/3;
            const axis=unit(sub(path[Math.min(path.length-1,i+1)][0],path[Math.max(0,i-1)][0]));
            u=unit(cross(axis,u?cross(u,axis):Math.abs(axis[2])>.94?[0,1,0]:[0,0,1]));
            const v=cross(axis,u);
            for(let k=0;k<n;k++){
                const a=k*tau/n;
                const normal=add(mul(u,cos(a)),mul(v,sin(a)));
                const rim=Math.min(1,Math.max(0,-normal[1]*.83+normal[0]*.37-normal[2]*.49));
                const rough=.94+.055*sin(17*k+2*i+joint);
                const point=add(p,mul(add(mul(u,r*cos(a)),mul(v,w*sin(a))),rough));
                let color=lerp(coal,oxblood,.15+rim*.81);
                if(kind==='bone')color=lerp([.045,.013,.012],[.64,.21,.062],rim**2);
                if(kind==='claw')color=lerp([.008,.003,.012],[.96,.29,.063],Math.max(rim**4,(i/(path.length-1))**6));
                if(kind==='metal')color=lerp([.015,.009,.014],[.31,.102,.034],rim);
                if(kind==='ember')color=lerp(oxblood,heat,.32+.65*sin(i*1.52)**2);
                if(kind==='hide'&&rim>.68)color=lerp(color,heat,(rim-.68)*1.12);
                // Reuse the volcanic stone atlas on the cracked hide.
                // Match the sampling position on both sides of each seam.
                const t=i/(path.length-1);
                if(kind==='hide'||kind==='metal'){
                    g.uv.push(.244+.234*cos(a+joint),.013+.465*t);
                    color=lerp([.22,.17,.22],[1,.74,.5],.26+.73*rim);
                }else g.uv.push(513.5/1254,829.5/1254); // white texel for untinted talons
                vertex(point,color,joint);
                if(i){
                    const b=base+k,c=base+(k+1)%n;
                    g.indices.push(b-n,c-n,b,b,c-n,c);
                }
            }
        }
    }
    // A broad wrist, bony metacarpals and raised cords along the dorsum.
    sweep(root,[[[-112,139,92],21,25],[[-76,96,46],12,14],[[-60,82,21],10,11],[[-39,68,-12],9.2,7.6],
        [[-29,61,-22],13.8,7.2],[[-23,55,-27],15,6.1],[[-22,52,-29],12,3.8],[[-22,51,-30],.1]],'hide',16);
    const wrist=[-39,68,-12],dir=unit([.72,-.55,-1]);
    const at=k=>add(wrist,mul(dir,k));
    sweep(root,[[at(-6),9.2],[at(-5.4),11.9],[at(-4.3),12.2],[at(-3.9),11.5],[at(.4),11.3],[at(.8),12],[at(2.1),12],[at(2.5),9]],'metal',16);
    sweep(root,[[at(-3.3),11.65],[at(-2.95),11.65]],'ember',16);
    // Raised teeth and hot seams on the shackle break the wrist silhouette.
    for(let i=0;i<12;i++){
        const a=tau*i/12;
        const axis=unit(cross(dir,[0,0,1])),other=cross(dir,axis);
        const spike=(r,d)=>add(at(d),add(mul(axis,cos(a)*r),mul(other,sin(a)*r)));
        sweep(root,[[spike(10,-2),1.55],[spike(12,-2.1),1.21],[spike(14,-2.7),.76],[spike(16+i%3,-4.5),.02]],'claw',6);
    }
    const fingers=[
        [[-35,56,-23],[-40,47,-25],[-39,41,-30],[-36,39,-34],[-33,39,-38]],
        [[-29,53,-25],[-32,42,-25],[-30,34,-30],[-27,31,-36],[-23,32,-40]],
        [[-22,53,-25],[-24,41,-26],[-22,33,-33],[-19,31,-39],[-15,33,-44]],
        [[-15,55,-28],[-14,45,-31],[-12,39,-37],[-10,37,-43],[-6,39,-47]],
        [[-17,61,-23],[-8,60,-26],[-3,55,-31],[-3,50,-35],[-5,46,-38]]
    ];
    // Smooth holds make each gesture distinct. The entire hand never pumps
    // in unison, and no trigger is tied to the player's head or framerate.
    const ease=x=>{x=Math.max(0,Math.min(1,x));return x*x*(3-2*x);};
    const grip=(t,a,b,d)=>ease((t-a)/d)-ease((t-b)/(d*1.3));
    for(const [f,path] of fingers.entries()){
        const size=[.71,.89,1,.92,1.08][f];
        const start=path[0];
        const tendon=add(start,[0,1,2.1]);
        sweep(root,[[add(wrist,[0,4,5]),.6],[along(add(wrist,[0,6,6]),tendon,.63),1.01],[tendon,1.4],[start,.7]],'bone',7);
        let parent=root;
        for(let k=0;k<3;k++){
            const a=path[k],b=path[k+1],r=size*(3.28-.57*k);
            const joint=bone(a,parent,phase=>{
                const t=phase*36/tau-.16*k;
                const flex=grip(t,[7,5.3,4.35,3.1,6.8][f],10+f*.42,1.25)
                    +.71*grip(t,19+f*.58,23.5+f*.58,2)+.92*grip(t,28+f*.45,31+f*.5,.92);
                const twitch=(f===2||f===0)?grip(t,14+f,14.32+f,.18):0;
                const curl=flex+.47*twitch;
                return [.022*sin(phase*6+f)+curl*[.16,.33,.31][k],0,
                    (f===4?-.24:.06)*curl+.026*sin(phase*4+f)];
            });
            parent=joint;
            const point=t=>along(a,b,t);
            sweep(joint,[[point(-.19),r*.17],[point(-.07),r*.91],[point(.08),r*1.06],[point(.27),r*.81],[point(.64),r*.62],[point(.91),r*.76],[point(1.07),r*.51],[point(1.13),.04]]);
            const dorsal=[0,.17*r,r*.74];
            const ridge=t=>add(point(t),dorsal);
            sweep(joint,[[point(-.05),r*.25],[ridge(.08),r*.56],[ridge(.26),r*.33],[ridge(.64),r*.12],[point(.96),r*.08]],'bone',7);
            for(const sign of [-1,1]){
                const vein=t=>add(point(t),[sign*r*(.51+.105*cos(t*5)),0,r*(.58+.14*sin(t*7))]);
                sweep(joint,[[vein(.06),.041],[vein(.21),.12],[vein(.33),.069],[vein(.55),.095],[vein(.76),.018]],'ember',4);
            }
            if(k===2){
                const tip=path[4];
                sweep(joint,[[point(.38),r*.51],[ridge(.64),r*.83],[add(b,[0,0,.4]),r*.92],
                    [add(along(b,tip,.55),[0,-.8,0]),r*.53],[tip,.027]],'claw',9);
            }
        }
    }
    return joints;
}

export function animatePrisoner(doc,accessor,joints){
    const times=Array.from({length:541},(_,i)=>i/15);
    const input=accessor(times,'SCALAR',1);
    doc.accessors[input].min=[0];doc.accessors[input].max=[36];
    const clip={name:'The prisoner',samplers:[],channels:[]},bind=[];
    for(const [i,{pivot,parent,turn}] of joints.entries()){
        const node=doc.nodes.push({translation:parent==null?pivot:sub(pivot,joints[parent].pivot)})-1;
        (doc.nodes[parent==null?0:parent+1].children??=[]).push(node);
        bind.push(1,0,0,0, 0,1,0,0, 0,0,1,0, ...mul(pivot,-1),1);
        const values=times.flatMap(t=>{
            const [a,b,c]=turn((t%36)*tau/36).map(v=>v*.5);
            return [sin(a)*cos(b)*cos(c)-cos(a)*sin(b)*sin(c),
                cos(a)*sin(b)*cos(c)+sin(a)*cos(b)*sin(c),
                cos(a)*cos(b)*sin(c)-sin(a)*sin(b)*cos(c),
                cos(a)*cos(b)*cos(c)+sin(a)*sin(b)*sin(c)];
        });
        const output=accessor(values,'VEC4',4);
        clip.samplers.push({input,output,interpolation:'LINEAR'});
        clip.channels.push({sampler:i,target:{node,path:'rotation'}});
    }
    doc.images=[{uri:'damnation.png'}];doc.textures=[{source:0}];
    doc.materials.push({doubleSided:true,pbrMetallicRoughness:{baseColorTexture:{index:0}},extensions:{KHR_materials_unlit:{}}});
    doc.nodes[0].skin=0;
    doc.skins=[{joints:joints.map((_,i)=>i+1),skeleton:1,inverseBindMatrices:accessor(bind,'MAT4',16)}];
    doc.animations=[clip];
}
