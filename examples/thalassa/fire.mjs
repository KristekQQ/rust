// Bake all flames into one mesh. Joints are displacement tracks shared by
// different tongues of fire. Their bind transforms are identity in world space.
const {sin,cos,PI}=Math,turn=2*PI;
const steps=120,phases=7;
// Four spare cells keep the atlas below 2048 px in both dimensions.
export const atlas={columns:10,rows:10,tile:192,frames:96};
const {frames}=atlas;
const width=atlas.columns*atlas.tile,height=atlas.rows*atlas.tile;
// The source is motion-interpolated to 48 fps. Play two cycles at 3/4 speed.
const playbackFps=36,period=2*frames/playbackFps;
const rise=24; // shared maximum displacement, scaled by each sheet's weights
export function fireMesh(core,light,bowls,cauldrons){
    const tracks=[null]; // fixed rim
    for(const g of [core,light]){
        g.joints=[];g.weights=[];
    }
    light.blend=core.blend=true;
    core.material=1;
    core.uv=[];
    function vertex(g,x,y,z,color,joint=0,amount=1,alpha=1){
        const index=g.positions.length/3;
        g.positions.push(x,y,z);
        g.normals.push(0,1,0); // unlit
        g.colors.push(...color);
        if(g.blend)g.colors.push(alpha);
        if(g.uv)g.uv.push(0,0);
        g.joints.push(joint,0,0,0);
        g.weights.push(amount,1-amount,0,0);
        return index;
    }
    // A faster wave runs up through each slower gust. Integer frequencies
    // keep the loop continuous, including the derivatives at the seam.
    // One bank of seven gusts for all sizes. Weight the halo vertices
    // by radius to leave room for 96 film keys within 128 GPU joints.
    function rig(){
        const joints=[];
        for(let i=0;i<phases;i++){
            const phase=turn*i/phases,slow=1+i%2,scale=6.5;
            const move=(t,lag)=>{
                const a=(3+i%3)*slow*t+phase-lag,b=(7+i%4)*slow*t+phase*3-2*lag;
                return [
                    scale*(.14*sin(a)+.082*cos(b)+.083*sin(3*t+phase)),
                    scale*(.19*cos(a+lag+phase)+.105*sin(b+2*lag)+.09*sin(2*t+phase)),
                    scale*(.12*cos(a*2-lag)+.076*sin(b)+.061*sin(a))];
            };
            const waist=tracks.push(t=>move(t,0))-1;
            const tip=tracks.push(t=>move(t,1.43))-1;
            joints.push({waist,tip});
        }
        return joints;
    }
    const gusts=rig();
    // One STEP track per film frame, shared by every fire. Only the
    // selected frame rises above the coals. The others have zero area.
    const film=Array.from({length:frames},(_,frame)=>tracks.push({frame})-1);
    function sheet(x,y,z,angle,span,h,phase,mirror,opacity){
        if(!(h>0&&h<=rise))throw Error("Flame outside the skin displacement range");
        const dx=span*.5*cos(angle),dz=span*.5*sin(angle);
        for(let k=0;k<frames;k++){
            const start=core.positions.length/3,cell=(k+2*phase)%frames;
            const left=(cell%atlas.columns)*atlas.tile;
            const bottom=Math.floor(cell/atlas.columns)*atlas.tile;
            // Bow the film around the fuel. An edge-on view then still
            // sees the flame curling around both sides of the brazier.
            for(const side of [-1,0,1]){
                const bend=side===0?-.18:.32;
                const u=.5+.5*side*(mirror?-1:1);
                for(const top of [0,1]){
                    const p=vertex(core,x+side*dx-bend*dz,y,z+side*dz+bend*dx,
                        [1,1,1],film[k],top*h/rise,opacity);
                    core.uv[p*2]=(left+1+u*(atlas.tile-2))/width;
                    core.uv[p*2+1]=(bottom+(top?atlas.tile-1:1))/height;
                }
                if(side!==-1){
                    const j=start+2*side;
                    core.indices.push(j,j+2,j+1,j+1,j+2,j+3);
                }
            }
        }
    }
    // A spark collapses before it returns to the coal bed.
    const sparks=Array.from({length:4},(_,i)=>[0,1,2,3].map(k=>tracks.push(t=>{
        const age=(t/turn*(4+i%3)+i*.23)%1;
        const size=Math.max(0,sin(PI*age)-.18);
        const u=cos(k*PI/2)*.009*size,v=sin(k*PI/2)*.037*size;
        return [.19*sin(age*6+i)+u+v*.45,age*(1.55+i*.19)+v,.19*cos(age*4+i)+u-v*.19];
    })-1));
    function aura(x,y,z,r,h,track,opacity=.30){
        const motion=h>8?1:1/6.5;
        // Two intersecting, depth-tested gradient fans. Soft low alpha
        // avoids a billboard turning with the head or a fullscreen glow pass.
        for(let i=0;i<2;i++){
            const a=i*PI/2+.38;
            const center=vertex(light,x,y+.31*h,z,[1,.157,.007],track.waist,.35*motion,opacity);
            for(let j=0;j<12;j++){
                const k=turn*j/12,d=cos(k)*r;
                vertex(light,x+d*sin(a),y+(.31+.83*sin(k))*h,z+d*cos(a),[1,.021,.001],track.tip,.32*motion,0);
                light.indices.push(center,center+1+j,center+1+(j+1)%12);
            }
        }
    }
    // Keep the fire between the reaching hands. Start at the raised
    // surface of each cauldron instead of stretching it up from the lake.
    for(const [i,[x,z,r]] of cauldrons.entries()){
        const a=i*2.39,y=.45;
        sheet(x,y,z,a,r*1.79,r*2.32,i*11,i%2===0,.98);
        sheet(x,y,z,a+PI*.5,r*1.62,r*1.93,i*11+23,i%2===1,.92);
        aura(x,y,z,r*1.28,r*2.2,gusts[i],.20);
    }
    // X, Z, height and width of the vents around the ravine and throne.
    // Two staggered layers share the same 96 frame tracks as the braziers.
    const vents=[[13,-48,20.8,6.6],[7.1,37.5,12.4,5.1],[13.2,22.25,14.4,5.3],
        [21,5,15.2,5.9],[21,-16,13.4,5.4],[38,-8.6,17.6,7.4],[39,9,15.1,6.2]];
    for(const side of [-1,1])for(const [v,[X,z,h,w]] of vents.entries()){
        const x=side*X,y=-6.95,a=v*2.39+side*.37,phase=13*v+(side>0?7:0);
        sheet(x,y,z,a,w,h,phase,side>0,1);
        sheet(x,y,z,a+PI*.5,w*.96,h*.90,phase+19,side<0,.96);
        aura(x,y,z,w*.67,h,gusts[(side+3+v)%phases],.26);
    }
    for(const [b,{x,y,z,heights}] of bowls.entries()){
        // Independent times and orientations keep adjacent bowls out of phase.
        const a=b*2.39+.29,phase=b*17;
        sheet(x,y-.05,z,a,1.31,1.38+.24*heights[0],phase,b%2===0,1);
        sheet(x,y-.05,z,a+PI*.5,1.27,1.22+.22*heights[1],phase+19,b%3===0,1);
        for(let i=0;i<sparks.length;i++){
            const a=b*1.4+i*turn/4,first=light.positions.length/3;
            for(const joint of sparks[(i+b)%sparks.length]){
                vertex(light,x+.33*cos(a),y+.08,z+.33*sin(a),[1,.58,.047],joint);
            }
            light.indices.push(first,first+1,first+2,first,first+2,first+3);
        }
        aura(x,y,z,.83,1.14,gusts[b%phases],.17);
        // A feathered pool on stone is cheaper than lights on every bowl.
        // On the narrow approach, fade it before the edge of the walkway.
        const source=vertex(light,x,y-1.383,z,[1,.29,.007],0,1,.73);
        for(let k=0;k<16;k++){
            const angle=turn*k/16;
            const dx=1.54*cos(angle),dz=1.54*sin(angle);
            const side=Math.sign(x);
            const clearance=Math.abs(x)<4?.49:Math.abs(x)===9?.96:1.54;
            const X=y>2?x+side*Math.max(-.59,side*dx):x+side*Math.min(clearance,side*dx);
            const Z=y>2?z+Math.min(.69,dz):z+dz;
            vertex(light,X,y-1.383,Z,[1,.016,.001],0,1,0);
            light.indices.push(source,source+1+k,source+1+(k+1)%16);
        }
    }
    return tracks;
}

export function fireAnimation(doc,accessor,tracks){
    const times=Array.from({length:steps+1},(_,i)=>period*i/steps);
    const input=accessor(times,'SCALAR',1);
    doc.accessors[input].min=[0];doc.accessors[input].max=[period];
    const clip={name:'Furnace',samplers:[],channels:[]};
    const joints=tracks.map((move,i)=>{
        const node=doc.nodes.push({name:'Flame '+i})-1;
        if(move?.frame!==undefined){
            // Sparse switch keys with a closed seam, two runs per clip.
            const keys=[0],states=[move.frame===0?rise:0];
            for(let f=1;f<=2*frames;f++){
                const next=f%frames===move.frame?rise:0;
                if(next!==states.at(-1)||f===2*frames){
                    keys.push(f/playbackFps);states.push(next);
                }
            }
            const input=accessor(keys,'SCALAR',1);
            doc.accessors[input].min=[0];doc.accessors[input].max=[period];
            const output=accessor(states.flatMap(h=>[0,h,0]),'VEC3',3);
            const sampler=clip.samplers.push({input,output,interpolation:'STEP'})-1;
            clip.channels.push({sampler,target:{node,path:'translation'}});
        }else if(move){
            const values=times.flatMap((_,k)=>move(turn*(k%steps)/steps));
            const output=accessor(values,'VEC3',3);
            const sampler=clip.samplers.push({input,output,interpolation:'LINEAR'})-1;
            clip.channels.push({sampler,target:{node,path:'translation'}});
        }
        return node;
    });
    if(joints.length>128)throw Error('Flame animation exceeds the GPU skin palette');
    doc.nodes[0].skin=0;
    doc.nodes[0].children=[joints[0]];
    doc.nodes[joints[0]].children=joints.slice(1);
    doc.skins=[{joints,skeleton:joints[0]}];
    doc.animations=[clip];
    doc.images=[{uri:'flare.png'}];doc.textures=[{source:0,sampler:0}];
    doc.samplers=[{wrapS:10497,wrapT:33071}];
    doc.materials[1].alphaMode='BLEND';
    doc.materials[1].pbrMetallicRoughness={baseColorTexture:{index:0}};
    doc.materials.push({doubleSided:true,alphaMode:'BLEND',extensions:{KHR_materials_unlit:{}}});
}
