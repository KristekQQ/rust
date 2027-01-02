// Bake three interchangeable materials on the same small skinned VFX mesh.
// Joint families match src/attack_fx.rs. No image sequences, video or runtime mesh builds.
import {writeFileSync} from 'node:fs';
const tau=2*Math.PI, {sin,cos}=Math;
const palettes={
    jade:[[.004,.26,.062],[.031,1,.48],[.78,1,.865]],
    gold:[[.77,.21,.012],[1,.752,.104],[1,.979,.704]],
    ember:[[1,.036,.002],[1,.315,.019],[1,.913,.55]],
    frost:[[.018,.164,1],[.045,.793,1],[.78,1,1]],
    void:[[.36,.018,.96],[.918,.159,1],[1,.808,.995]]
};
for(const [name,[cold,hot,white]] of Object.entries(palettes)){
    const parts=[],bufferViews=[],accessors=[];
    let size=0;
    function accessor(data,n,type=5126,bounds=false){
        const arr=new ({5126:Float32Array,5121:Uint8Array,5123:Uint16Array}[type])(data);
        const blob=Buffer.from(arr.buffer),len=(blob.length+3)&~3;
        const bufferView=bufferViews.push({buffer:0,byteOffset:size,byteLength:blob.length})-1;
        size+=len;parts.push(blob,Buffer.alloc(len-blob.length));
        const props={bufferView,componentType:type,type:({1:'SCALAR',3:'VEC3',4:'VEC4',16:'MAT4'})[n],count:data.length/n};
        if(bounds){
            const axes=[0,1,2].map(j=>data.filter((_,i)=>i%3===j));
            props.min=axes.map(a=>Math.min(...a));props.max=axes.map(a=>Math.max(...a));
        }
        return accessors.push(props)-1;
    }
    const nodes=[{name:'AttackFX',mesh:0,skin:0,children:[]}],mat=[];
    for(let i=0;i<128;i++){nodes.push({name:'FX.'+i});nodes[0].children.push(i+1);mat.push(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1);}
    const primitives=[],materials=[];
    const materialsBase={metallicFactor:0,roughnessFactor:.94};
    function mesh(transparent,build){
        const points=[],indices=[],normals=[],colors=[],bones=[],weights=[];
        const v=(i,x,y,z,color,alpha=1)=>{
            points.push(x,y,z);colors.push(...color,alpha);bones.push(i,0,0,0);weights.push(1,0,0,0);
            const l=Math.hypot(x,.65+y,z)||1;normals.push(x/l,(.65+y)/l,z/l);
            return points.length/3-1;
        };
        function tri(...idx){indices.push(...idx);}
        function grid(n,m,vertex){
            const first=points.length/3;
            for(let u=0;u<=n;u++)for(let w=0;w<=m;w++){
                vertex(u,w,u/n,w/m);
                const p=first+u*(m+1)+w;
                if(u&&w)tri(p-m-2,p-m-1,p,p-m-2,p,p-1);
            }
        }
        build(v,tri,grid);
        const material=materials.push({name:transparent?name:'Fractured slate',doubleSided:true,
            pbrMetallicRoughness:materialsBase,...(transparent?{alphaMode:'BLEND',extensions:{KHR_materials_unlit:{}}}:{})})-1;
        primitives.push({material,indices:accessor(indices,1,5123),attributes:{
            POSITION:accessor(points,3,5126,true),NORMAL:accessor(normals,3),COLOR_0:accessor(colors,4),
            JOINTS_0:accessor(bones,4,5121),WEIGHTS_0:accessor(weights,4)
        }});
    }
    mesh(false,(v,tri,grid)=>{
        for(let i=22;i<86;i++){
            if(i>=38&&i<72)continue;
            const stone=i>=72;
            grid(6,3,(u,j,r)=>{
                const a=r*tau,rad=[.61,.91,.7,.01][j]*(1+.17*sin(a*2+i));
                const y=[-.29,.06,.71+.14*cos(a*3+i),1][j];
                const col=j===0?[.027,.023,.023]:j===1?[.08,.084,.093]:j===2?[.16,.155,.143]:[.3,.285,.23];
                v(i,rad*cos(a)+y*.28,y-(stone?.4:0),rad*sin(a),col);
            });
        }
    });
    mesh(true,(v,tri,grid)=>{
        // Broken inner filaments and a hotter sharpened outer lip along the sweep.
        grid(21,8,(i,j,u)=>{
            const y=[-1.42,-.75,-.53,-.42,.37,.77,.876,.955,1.34][j];
            const f=[0,.18,.76,.35,.29,.88,1,.83,0][j];
            v(i,.04*sin(i*.7+j),y+.042*sin(i*.58+j*.94),0,[cold,cold,hot,cold,hot,hot,white,white,cold][j],f*Math.pow(u,.74));
        });
        for(let k=0;k<3;k++)grid(21,1,(i,j,u)=>v(i,0,.052*sin(i*.45+k)+1.08+.108*k+j*.019,0,k===0?white:hot,u*.89));
        function spear(i,n,stone=false){
            grid(n,3,(u,j,r)=>{
                const a=r*tau,rad=[.006,.72,.26,.004][j]*(1+.23*sin(a*3+i));
                v(i,rad*sin(a),[stone?0:-.41,.039,.41,1][j],rad*cos(a),[cold,white,hot,cold][j],[.01,.98,.89,0][j]);
            });
        }
        for(let i=38;i<72;i++)spear(i,4);
        for(let i=86;i<101;i++)spear(i,5,true);
        for(let i=101;i<114;i++){
            const kink=t=>.073*sin(t*16+i)+.021*cos(t*34+i);
            grid(18,4,(_,j,t)=>{
                const w=(1-t)*[-.097,-.015,0,.019,.13][j];
                v(i,kink(t)+w,0,t,[cold,hot,white,hot,cold][j],[0,.91,1,.82,0][j]*(1-t*t));
            });
            for(const sign of [-1,1]){
                const a=sign>0?.29:.56;
                grid(7,2,(_,j,t)=>v(i,kink(a)+sign*(t*.35+.032*sin(t*16))+(j-1)*.025*(1-t),.002,a+.25*t,j===1?white:hot,j===1?.96-t*.96:0));
            }
        }
        grid(126,4,(_,j,t)=>{
            const a=t*tau,r=.98+.017*sin(a*9)+.011*sin(a*31);
            const q=r*[.79,.925,1,1.013,1.067][j];
            const y=[0,.052,.13,.057,0][j]*(.8+.38*cos(a*23)+.2*sin(31*a));
            v(114,q*sin(a),y,q*cos(a),[cold,hot,white,hot,cold][j],[0,.27,.87,.51,0][j]);
        });
        grid(42,3,(_,j,t)=>{
            const a=t*tau,r=[0,.18,.48,1][j];
            v(115,sin(a)*r,.004,cos(a)*r,[white,hot,cold,cold][j],[.99,.86,.48,0][j]);
        });
        // Dedicated bones for a faceted ward and a pair of crossed light shafts.
        const sphere=(a,e,r=1)=>[r*cos(e)*sin(a),r*sin(e),r*cos(e)*cos(a)];
        grid(44,20,(_,j,u,w)=>{
            const e=(w-.5)*Math.PI;
            v(125,...sphere(u*tau,e),j%4===0?hot:cold,.068+.12*Math.pow(Math.abs(sin(e)),3));
        });
        for(let band=0;band<7;band++){
            const start=-.99+band*.301;
            grid(88,2,(_,j,u)=>v(125,...sphere(u*tau,start+.009*(j-1),1.004),j===1?white:hot,j===1?.65:0));
        }
        for(const sign of [-1,1])for(let n=0;n<10;n++){
            grid(42,2,(_,j,u)=>{
                const e=(u-.5)*2.65;
                v(125,...sphere(n*tau/10+sign*e*.98+.012*(j-1),e,1.005),j===1?white:cold,j===1?.66:0);
            });
        }
        for(const vertical of [false,true]){
            grid(4,4,(i,j,u,w)=>{
                const x=(u-.5)*1.65,y=(w-.5)*.51;
                const p=vertical?[y,x,0]:[x,y,0];
                v(126,...p,j===2?white:hot,[.32,.93,1,.93,.32][i]*[0,.92,1,.92,0][j]);
            });
        }
        // A multilayer faceted flare around the crystal and impact, valid at any angle.
        for(let i=116;i<128;i++){
            if(i===125||i===126)continue;
            if(i!==116&&i<125){spear(i,4);continue;}
            for(let plane=0;plane<3;plane++){
                grid(18,4,(_,j,t)=>{
                    const a=t*tau,r=[0,.32,.71,1.29,1.85][j]*(1+.12*sin(5*a+i));
                    const x=r*cos(a),y=r*sin(a);
                    const xyz=[[x,y,0],[0,x,y],[x,0,y]][plane];
                    v(i,...xyz,[white,white,hot,cold,cold][j],[1,.93,.56,.14,0][j]);
                });
            }
        }
    });
    const data={asset:{version:'2.0',generator:'Thalassa attack effects'},scene:0,scenes:[{nodes:[0]}],nodes,
        skins:[{joints:nodes[0].children,inverseBindMatrices:accessor(mat,16)}],meshes:[{primitives}],materials,
        extensionsUsed:['KHR_materials_unlit'],accessors,bufferViews,buffers:[{byteLength:size}]};
    const json=JSON.stringify(data),chunk=Buffer.from(json.padEnd((json.length+3)&~3));
    const u32=(...values)=>Buffer.from(new Uint32Array(values).buffer);
    const glb=Buffer.concat([u32(0x46546c67,2,28+chunk.length+size,chunk.length,0x4e4f534a),chunk,u32(size,0x004e4942),...parts]);
    writeFileSync(new URL(name+'.glb',import.meta.url),glb);
}
