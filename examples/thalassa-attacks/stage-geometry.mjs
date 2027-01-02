import {writeFileSync} from 'node:fs';
const {min,max,sin,cos,hypot,abs}=Math;
const clamp=x=>max(0,min(1,x));
export {lit,unlit,primitive,polar,face,prism,writeGlb};
const lit = (index, roughness, metallic = 0) => ({
    doubleSided: true,
    pbrMetallicRoughness: { ...(index === null ? {} : { baseColorTexture: { index } }),
        roughnessFactor: roughness, metallicFactor: metallic },
});
const unlit = (index = null) => ({
    ...lit(index, 1),
    extensions: { KHR_materials_unlit: {} },
});
function primitive(model, material) {
    const data = { material, position: [], normal: [], uv: [], color: [], indices: [] };
    model.push(data);
    return data;
}
const srgb = x => (x /= 255) <= .04045 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4;
const polar = (a, r, y = 0) => [sin(a) * r, y, cos(a) * r];

function face(group, points, colors = [255, 255, 255], uv, normal) {
    const origin = points[0];
    const u = points[1].map((x, i) => x - origin[i]);
    const v = points[2].map((x, i) => x - origin[i]);
    const cross = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const area = hypot(...cross);
    if (area < 1e-8) return;
    const n = normal ?? cross.map(x => x / area);
    const base = group.position.length / 3;
    const projection = abs(n[1]) > .45 ? [0, 2] : abs(n[0]) > abs(n[2]) ? [2, 1] : [0, 1];
    for (let i = 0; i < points.length; i++) {
        const p = points[i];
        group.position.push(...p);
        group.normal.push(...n);
        group.color.push(...(Array.isArray(colors[0]) ? colors[i] : colors).map(channel => clamp(srgb(channel))));
        group.uv.push(...(uv?.[i] ?? projection.map(j => p[j] * .25)));
    }
    for (let i = 1; i < points.length - 1; i++) group.indices.push(base, base + i, base + i + 1);
}
function prism(group, lower, upper, colors, topColor = colors) {
    for (let i = 0; i < lower.length; i++) {
        const j = (i + 1) % lower.length;
        face(group, [lower[i], lower[j], upper[j], upper[i]], colors);
    }
    face(group, upper, topColor);
}
function writeGlb(name, model, materials, images, layout) {
    const chunks = [];
    let offset = 0;
    const doc = {
        asset: { version: '2.0', generator: 'Thalassa court offline bake' },
        extensionsUsed: ['KHR_materials_unlit'],
        scenes: [{ nodes: [0] }], scene: 0,
        nodes: [{ name, mesh: 0 }], meshes: [{ primitives: [] }],
        materials, accessors: [], bufferViews: [], buffers: [],
        images: [], textures: [],
        samplers: [{ magFilter: 9729, minFilter: 9987, wrapS: 10497, wrapT: 10497 }],
    };
    function view(data, target) {
        const bytes = Buffer.isBuffer(data) ? data : Buffer.from(data.buffer, data.byteOffset, data.byteLength);
        const index = doc.bufferViews.push({
            buffer: 0, byteOffset: offset, byteLength: bytes.length, ...(target ? { target } : {}),
        }) - 1;
        chunks.push(bytes);
        const pad = (4 - bytes.length % 4) % 4;
        if (pad) chunks.push(Buffer.alloc(pad));
        offset += bytes.length + pad;
        return index;
    }
    function attribute(values, n, position = false) {
        const array = Float32Array.from(values);
        const accessor = { bufferView: view(array, 34962), componentType: 5126,
            count: array.length / n, type: `VEC${n}` };
        if (position) {
            accessor.min = [Infinity, Infinity, Infinity];
            accessor.max = [-Infinity, -Infinity, -Infinity];
            for (let i = 0; i < array.length; i++) {
                const c = i % 3;
                accessor.min[c] = min(accessor.min[c], array[i]);
                accessor.max[c] = max(accessor.max[c], array[i]);
            }
        }
        return doc.accessors.push(accessor) - 1;
    }
    for (const [source, image] of images.entries()) {
        doc.images.push(typeof image === 'string' ? { uri: image } : { bufferView: view(image), mimeType: 'image/png' });
        doc.textures.push({ sampler: 0, source });
    }
    function pigment(data){
        if(!data.packedColor)return attribute(data.color,3);
        const rgba=new Uint8Array(data.color.length/3*4);
        for(let i=0;i<rgba.length;i+=4){
            for(let c=0;c<3;c++)rgba[i+c]=Math.round(255*clamp(data.color[3*i/4+c]));
            rgba[i+3]=255;
        }
        return doc.accessors.push({bufferView:view(rgba,34962),componentType:5121,count:rgba.length/4,
            normalized:true,type:'VEC4'})-1;
    }
    for (const data of model) {
        const indexArray = data.position.length / 3 <= 65536 ?
            Uint16Array.from(data.indices) : Uint32Array.from(data.indices);
        const indices = doc.accessors.push({
            bufferView: view(indexArray, 34963),
            componentType: indexArray instanceof Uint16Array ? 5123 : 5125,
            count: indexArray.length, type: 'SCALAR',
        }) - 1;
        doc.meshes[0].primitives.push({
            attributes: {
                POSITION: attribute(data.position, 3, true), NORMAL: attribute(data.normal, 3),
                TEXCOORD_0: attribute(data.uv, 2), COLOR_0: pigment(data),
            },
            indices, material: data.material,
        });
    }
    if(layout){
        if(layout.skins){
            // A rigid island has one joint, unit weight, and no blending.
            // Skin data belongs only to the short-lived fracture scenes.
            doc.skins=layout.skins;
            const stream=(data,type,width,componentType=5126)=>doc.accessors.push({
                bufferView:view(data),componentType,type,count:data.length/width,
            })-1;
            for(const [i,g] of model.entries())if(g.joints){
                if(g.joints.length*3!==g.position.length)throw Error('Missing rigid joint');
                const joints=new Uint8Array(g.joints.length*4);
                const weights=new Uint8Array(joints.length);
                g.joints.forEach((v,k)=>{joints[4*k]=v;weights[4*k]=255;});
                const a=doc.meshes[0].primitives[i].attributes;
                a.JOINTS_0=stream(joints,'VEC4',4,5121);
                a.WEIGHTS_0=stream(weights,'VEC4',4,5121);
                doc.accessors[a.WEIGHTS_0].normalized=true;
            }
            const input=stream(new Float32Array([0,1,2]),'SCALAR',1);
            Object.assign(doc.accessors[input],{min:[0],max:[2]});
            doc.animations=layout.keys.map((keys,plot)=>{
                const samplers=[],channels=[];
                for(const {node,poses} of keys)for(const path of ['translation','rotation']){
                    const size=path==='translation'?3:4;
                    const values=new Float32Array(poses.flatMap(p=>p[path]));
                    const output=stream(values,'VEC'+size,size);
                    const sampler=samplers.push({input,output,interpolation:'STEP'})-1;
                    channels.push({sampler,target:{node,path}});
                }
                return {name:'fracture-'+plot,channels,samplers};
            });
        }
        doc.nodes=layout.nodes;
        doc.scenes=layout.scenes;
        doc.meshes=doc.meshes[0].primitives.map(p=>({primitives:[p]}));
    }
    doc.buffers.push({ byteLength: offset });
    const jsonData = Buffer.from(JSON.stringify(doc));
    const json = Buffer.alloc(Math.ceil(jsonData.length / 4) * 4, 32);
    jsonData.copy(json);
    const header = Buffer.alloc(20), binHeader = Buffer.alloc(8);
    header.write('glTF', 0);
    header.writeUInt32LE(2, 4);
    header.writeUInt32LE(28 + json.length + offset, 8);
    header.writeUInt32LE(json.length, 12);
    header.write('JSON', 16);
    binHeader.writeUInt32LE(offset, 0);
    binHeader.writeUInt32LE(0x004e4942, 4);
    writeFileSync(new URL(name + '.glb', import.meta.url), Buffer.concat([header, json, binHeader, ...chunks]));
}
