import {writeFileSync} from 'node:fs';
import {scaleParts} from '../../examples/slot-birds-hunt/mill-scale.js';

const {baseMesh,dialMeshes,bowlMesh,needle}=scaleParts({createMesh:data=>data});
function save(name,parts,{unlit=false}={}){
    const verts=[],colors=[];
    for(const {positions,indices,triangleColors} of parts){
        for(let i=0;i<indices.length;i++){
            const offset=indices[i]*3, face=i-i%3;
            verts.push(...positions.slice(offset,offset+3));
            colors.push(...triangleColors.slice(face,face+3));
        }
    }
    const coords=new Float32Array(verts),tints=new Float32Array(colors);
    const bytes=Buffer.concat([Buffer.from(coords.buffer),Buffer.from(tints.buffer)]);
    const min=[Infinity,Infinity,Infinity],max=[-Infinity,-Infinity,-Infinity];
    coords.forEach((v,i)=>{min[i%3]=Math.min(min[i%3],v);max[i%3]=Math.max(max[i%3],v);});
    const accessor={componentType:5126,count:verts.length/3,type:'VEC3'};
    const gltf={asset:{version:'2.0'},scene:0,scenes:[{nodes:[0]}],nodes:[{mesh:0}],
        meshes:[{primitives:[{attributes:{POSITION:0,COLOR_0:1},material:0}]}],
        materials:[{doubleSided:true,pbrMetallicRoughness:{metallicFactor:0,roughnessFactor:.8}}],
        buffers:[{byteLength:bytes.length,uri:'data:application/octet-stream;base64,'+bytes.toString('base64')}],
        bufferViews:[{buffer:0,byteLength:coords.byteLength},{buffer:0,byteOffset:coords.byteLength,byteLength:tints.byteLength}],
        accessors:[{...accessor,bufferView:0,min,max},{...accessor,bufferView:1}]};
    if(unlit){
        gltf.extensionsUsed=['KHR_materials_unlit'];
        gltf.materials[0].extensions={KHR_materials_unlit:{}};
    }
    writeFileSync(new URL('./assets/mill-scale-'+name+'.gltf',import.meta.url),JSON.stringify(gltf));
}
save('body',[baseMesh,...dialMeshes]);
save('pan',[bowlMesh]);
save('needle',[needle]);

// Shoulder-mounted surrender flag. Bake the shallow folds so the white signal
// stays legible when the bird turns away from the meadow light.
const flag={positions:[],indices:[],triangleColors:[]};
function flagQuad(a,b,c,d,color){
    const i=flag.positions.length/3;
    flag.positions.push(...a,...b,...c,...d);
    flag.indices.push(i,i+1,i+2,i,i+2,i+3);
    flag.triangleColors.push(...color,...color);
}
for(let i=0;i<6;i++){
    const ring=(j,y)=>[.013*Math.cos(j*Math.PI/3),y,.013*Math.sin(j*Math.PI/3)];
    const grain=1+.14*Math.cos(i*Math.PI/3);
    flagQuad(ring(i,0),ring(i,.60),ring(i+1,.60),ring(i+1,0),[.24*grain,.12*grain,.055*grain]);
}
const cloth=[
    [.006,.575,.34,0],[.12,.594,.36,.027],[.24,.553,.316,-.015],
    [.34,.574,.329,.017],[.445,.543,.299,-.008],
];
for(let i=1;i<cloth.length;i++){
    const [xa,ta,ba,za]=cloth[i-1],[xb,tb,bb,zb]=cloth[i];
    flagQuad([xa,ta,za],[xa,ba,za+.009],[xb,bb,zb+.009],[xb,tb,zb],
        i%2?[1,1,1]:[.94,.95,.96]);
}
save('flag',[flag],{unlit:true});
