// Re-skin the original Thalassa bronze links once. One skin per wrist,
// one rigid joint per link. Runtime path length controls the visible count.
import {readFileSync,writeFileSync} from 'node:fs';
const src=readFileSync(new URL('../thalassa/tether.glb',import.meta.url));
const end=20+src.readUInt32LE(12);
const doc=JSON.parse(src.subarray(20,end).toString());
const parts=[Buffer.from(src.subarray(end+8))];
const primitive=doc.meshes[0].primitives[0], attr=primitive.attributes;
const pos=doc.accessors[attr.POSITION], base=doc.bufferViews[pos.bufferView].byteOffset||0;
const links=48,n=pos.count/links;
if(n!==128)throw Error('Unexpected base link topology');
const ids=new Uint8Array(pos.count*4),weights=new Float32Array(pos.count*4);
const bind=new Float32Array(links*16);
for(let i=0;i<links;i++){
    const z=k=>base+12*(i*n+k)+8;
    const axis=Array.from({length:n},(_,k)=>parts[0].readFloatLE(z(k)));
    const lo=Math.min(...axis),hi=Math.max(...axis);
    for(let k=0;k<n;k++){
        parts[0].writeFloatLE((axis[k]-lo)/(hi-lo)-.5,z(k));
        ids[(i*n+k)*4]=i;weights[(i*n+k)*4]=1;
    }
    for(let j=0;j<4;j++)bind[i*16+j*5]=1;
}
pos.min[2]=-.5;pos.max[2]=.5;
function add(data,type,count,componentType=5126){
    const bufferView=doc.bufferViews.push({buffer:0,byteOffset:parts.reduce((s,p)=>s+p.length,0),byteLength:data.byteLength})-1;
    parts.push(Buffer.from(data.buffer));
    return doc.accessors.push({bufferView,type,count,componentType})-1;
}
attr.JOINTS_0=add(ids,'VEC4',pos.count,5121);
attr.WEIGHTS_0=add(weights,'VEC4',pos.count);
const joints=Array.from({length:links},(_,i)=>i+1);
doc.nodes=[{mesh:0,skin:0,children:joints},...joints.map(i=>({name:'Link.'+i}))];
doc.skins=[{joints,inverseBindMatrices:add(bind,'MAT4',links)}];
const bin=Buffer.concat(parts);
doc.buffers[0].byteLength=bin.length;
let json=JSON.stringify(doc);
while(Buffer.byteLength(json)%4)json+=' ';
const words=(...n)=>Buffer.from(new Uint32Array(n).buffer);
const meta=Buffer.from(json);
writeFileSync(new URL('chain.glb',import.meta.url),Buffer.concat([
    words(0x46546c67,2,28+meta.length+bin.length,meta.length,0x4e4f534a),meta,words(bin.length,0x004e4942),bin]));
