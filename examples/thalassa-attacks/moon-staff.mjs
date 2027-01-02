// node examples/thalassa-attacks/moon-staff.mjs
// Standalone +Y staff, with the upper hand at the origin and crown facing +Z.
import { writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

const tau = 2 * Math.PI;
const add = (a, b) => a.map((v, i) => v + b[i]);
const sub = (a, b) => a.map((v, i) => v - b[i]);
const scale = (a, k) => a.map(v => v * k);
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const dot = (a, b) => a.reduce((sum, v, i) => sum + v * b[i], 0);
const cross = ([x, y, z], [a, b, c]) => [y * c - z * b, z * a - x * c, x * b - y * a];
const unit = a => scale(a, 1 / Math.hypot(...a));
const clamp = (x, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, x));
const smooth = t => t * t * (3 - 2 * t);

const meshes = Array.from({ length: 3 }, () => ({ vertices: [], indices: [] }));
const [enamel, brass, jade] = meshes;

function triangle(mesh, a, b, c) {
    const [va, vb, vc] = [a, b, c].map(i => mesh.vertices[i]);
    const area = cross(sub(vb.p, va.p), sub(vc.p, va.p));
    if (dot(area, area) < 1e-22) return;
    if (dot(area, add(add(va.n, vb.n), vc.n)) > 0) mesh.indices.push(a, b, c);
    else mesh.indices.push(a, c, b);
}

function surface(mesh, rows, columns, vertex) {
    const first = mesh.vertices.length;
    for (let i = 0; i <= rows; i++) {
        for (let j = 0; j <= columns; j++) mesh.vertices.push(vertex(i, j / columns));
    }
    const step = columns + 1;
    for (let i = 0; i < rows; i++) {
        for (let j = 0; j < columns; j++) {
            const a = first + i * step + j;
            triangle(mesh, a, a + 1, a + step);
            triangle(mesh, a + 1, a + step + 1, a + step);
        }
    }
}

function lathe(mesh, profile, segments, center = [0, 0, 0]) {
    surface(mesh, profile.length - 1, segments, (i, u) => {
        const [y, r] = profile[i];
        const [y0, r0] = profile[Math.max(0, i - 1)];
        const [y1, r1] = profile[Math.min(i + 1, profile.length - 1)];
        const [c, s] = [Math.cos(tau * u), Math.sin(tau * u)];
        const n = r === 0 ? [0, i ? 1 : -1, 0] : unit([c * (y1 - y0), r0 - r1, s * (y1 - y0)]);
        return { p: add(center, [r * c, y, r * s]), n, uv: [u, (y + .955) / 1.74] };
    });
}

const shaftRadius = y => .0225 + .0031 * clamp((.41 - y) / 1.365);
lathe(enamel, [[-.955, 0], ...[-.955, -.88, -.6, -.28, .02, .25, .422, .473].map(y => [y, shaftRadius(y)]), [.473, 0]], 18);

function collar(y, radius, width, segments = 10) {
    const neck = radius * .85;
    lathe(brass, [
        [y - width * .50, neck], [y - width * .47, radius * .94],
        [y - width * .33, radius], [y - width * .17, radius * .91],
        [y + width * .17, radius * .91], [y + width * .33, radius],
        [y + width * .47, radius * .94], [y + width * .50, neck],
    ], segments);
}

lathe(brass, [
    [-.955, 0], [-.955, .029], [-.953, .037], [-.945, .04],
    [-.937, .036], [-.927, .035], [-.913, .032], [-.887, .029],
    [-.878, .031], [-.87, .028],
], 18);
for (const [y, r, w] of [[-.872, .036, .015], [-.656, .033, .018], [-.413, .032, .017],
    [-.165, .0315, .017], [.035, .031, .016], [.236, .030, .018], [.389, .031, .018]]) {
    collar(y, r, w);
}
lathe(brass, [
    [.418, .021], [.421, .03], [.427, .033], [.438, .027], [.456, .028],
    [.469, .036], [.473, .045], [.482, .051], [.491, .047], [.496, .029], [.496, 0],
], 20);
collar(.438, .033, .016);
lathe(brass, [[.501, .022], [.538, .021], [.547, .027], [.554, .032], [.559, .03], [.56, 0]], 18, [.015, 0, 0]);

function bezier([a, b, c, d], t) {
    const ab = mix(a, b, t), bc = mix(b, c, t), cd = mix(c, d, t);
    return mix(mix(ab, bc, t), mix(bc, cd, t), t);
}

// Paired outlines give the moon broad shoulders, a full base and asymmetric tips.
const topTip = [.068, .788, 0];
const sideTip = [.148, .631, 0];
const outer = [
    [topTip, [-.029, .788, 0], [-.137, .736, 0], [-.143, .64, 0]],
    [[-.143, .64, 0], [-.154, .557, 0], [-.087, .483, 0], [.004, .479, 0]],
    [[.004, .479, 0], [.09, .476, 0], [.155, .534, 0], sideTip],
];
const inner = [
    [topTip, [-.018, .779, 0], [-.089, .72, 0], [-.09, .646, 0]],
    [[-.09, .646, 0], [-.096, .58, 0], [-.047, .54, 0], [.012, .538, 0]],
    [[.012, .538, 0], [.077, .532, 0], [.142, .561, 0], sideTip],
];

function outline(curves, t) {
    const scaled = clamp(t) * curves.length;
    const i = Math.min(Math.floor(scaled), curves.length - 1);
    return bezier(curves[i], scaled - i);
}

function crownFrame(t) {
    const a = outline(outer, t);
    const b = outline(inner, t);
    const mid = mix(a, b, .5);
    const width = Math.hypot(...sub(b, a)) / 2;
    const fullDepth = .024 * clamp(width / .019);
    return { a, b, mid, width, fullDepth };
}

// Natural rounding across the front and back, with continuous gilded bevels.
const crownSegments = 42;
const bands = [[brass, -.29, .29, 3], [enamel, .29, Math.PI - .29, 3],
    [brass, Math.PI - .29, Math.PI + .29, 3], [enamel, Math.PI + .29, tau - .29, 3]];
for (const [material, start, end, columns] of bands) {
    surface(material, crownSegments, columns, (i, u) => {
        const t = i / crownSegments;
        const { a, b, mid, fullDepth } = crownFrame(t);
        const angle = start + (end - start) * u;
        const [c, s] = [Math.cos(angle), Math.sin(angle)];
        const side = i === 0 || i === crownSegments
            ? sub(crownFrame(i === 0 ? .02 : .98).b, crownFrame(i === 0 ? .02 : .98).a)
            : sub(b, a);
        const rim = scale(sub(b, a), .5 * c);
        return { p: add(add(mid, rim), [0, 0, fullDepth * s]),
            n: unit(add(scale(unit(side), c), [0, 0, s])), uv: [t, angle / tau] };
    });
}

function wire(mesh, points, radii, radial, up) {
    surface(mesh, points.length - 1, radial, (i, u) => {
        const axis = unit(sub(points[Math.min(i + 1, points.length - 1)], points[Math.max(0, i - 1)]));
        const right = unit(cross(axis, up(points[i])));
        const forward = unit(cross(right, axis));
        const a = tau * u;
        const n = add(scale(right, Math.cos(a)), scale(forward, Math.sin(a)));
        return { p: add(points[i], scale(n, radii[i])), n, uv: [u, i / (points.length - 1)] };
    });
}

function ornament(segments, radius, at, up, radial = 5) {
    const samples = Array.from({ length: segments + 1 }, (_, i) => i / segments);
    wire(brass, samples.map(at), samples.map(t => radius * Math.min(1, 5 * t, 5 * (1 - t))), radial, up);
}

// Moon engraving follows the shoulder at close range. Mirrored relief covers both faces.
for (const face of [-1, 1]) {
    for (let i = 0; i < 6; i++) {
        const center = .185 + i * .12;
        ornament(10, .0022, t => {
            const a = (t * 1.24 - .12) * tau;
            const envelope = 1 - .84 * t;
            const { a: edge, b, fullDepth } = crownFrame(center + .053 * envelope * Math.cos(a));
            const offset = .72 * envelope * Math.sin(a) - .08;
            const p = mix(edge, b, (offset + 1) / 2);
            p[2] = face * (fullDepth * Math.sqrt(1 - offset * offset) + .0007);
            return p;
        }, () => [0, 0, face], 4);
    }
}

const intervals = [-.86, -.68, -.438, -.19, .013, .21, .365, .422];
const shaftPoint = (angle, y, lift = .00055) => {
    const r = shaftRadius(y) + lift;
    return [r * Math.cos(angle), y, r * Math.sin(angle)];
};
const shaftNormal = ([x, , z]) => [x, 0, z];
for (let i = 0; i < intervals.length - 1; i++) {
    const y0 = intervals[i] + .015;
    const y1 = intervals[i + 1] - .011;
    const phase = i * 1.96;
    ornament(17, .00205, t => shaftPoint(phase + tau * (1.2 * t + .037 * Math.sin(tau * t)), y0 + (y1 - y0) * t), shaftNormal, 3);
    for (let branch = 0; branch < 2; branch++) {
        const at = .23 + branch * .43;
        const a0 = phase + tau * (1.2 * at + .037 * Math.sin(tau * at));
        const root = y0 + (y1 - y0) * at;
        ornament(7, .00165, t => {
            const a = tau * t * .84;
            const side = branch ? -1 : 1;
            return shaftPoint(a0 + side * (.91 * Math.sin(a) * (1 - .46 * t) + 1.0 * t),
                root + (y1 - y0) * (.145 * (1 - Math.cos(a)) * (1 - .58 * t)));
        }, shaftNormal, 3);
    }
}

const orbCenter = [.015, .625, 0];
surface(jade, 14, 24, (i, u) => {
    const polar = Math.PI * i / 14;
    const azimuth = tau * u;
    const n = [Math.sin(polar) * Math.cos(azimuth), Math.cos(polar), Math.sin(polar) * Math.sin(azimuth)];
    return { p: add(orbCenter, scale(n, .069)), n, uv: [u, i / 14] };
});

function hash(x, y, z) {
    let n = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(z, 1274126177);
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
}

function noise(x, y, z = 0) {
    const [ix, iy, iz] = [Math.floor(x), Math.floor(y), Math.floor(z)];
    const [u, v, w] = [smooth(x - ix), smooth(y - iy), smooth(z - iz)];
    let sum = 0;
    for (let dz = 0; dz < 2; dz++) {
        for (let dy = 0; dy < 2; dy++) {
            for (let dx = 0; dx < 2; dx++) {
                sum += hash(ix + dx, iy + dy, iz + dz) * (dx ? u : 1 - u)
                    * (dy ? v : 1 - v) * (dz ? w : 1 - w);
            }
        }
    }
    return sum;
}

function clouds(x, y, z = 1) {
    return .52 * noise(x, y, z) + .27 * noise(x * 2.1, y * 2.1, z * 2.1)
        + .14 * noise(x * 4.3, y * 4.3, z * 4.3) + .07 * noise(x * 9.5, y * 9.5, z * 9.5);
}

function patina(u, v, bare) {
    const x = 8 * Math.cos(tau * u) + 10;
    const z = 8 * Math.sin(tau * u) + 10;
    const y = 35 * v;
    const weather = clouds(x, y, z);
    const pits = noise(x * 14, y * 11, z * 14);
    const hammer = noise(x * 3, y * 2, z * 3);
    const wear = clamp(13 * (weather - .58)) * (.25 + .75 * hammer);
    const scratches = clamp((noise(x * 2.1, y * 39, z * 2.1) - .85) * 4) * .17;
    const dark = bare ? [77, 47, 28] : [25, 50, 56];
    const light = bare ? [201, 144, 81] : [60, 109, 110];
    const metal = bare ? [235, 182, 111] : [168, 130, 77];
    return mix(mix(dark, light, clamp(.18 + weather * .85 + hammer * .18 - .32 * pits ** 5)), metal, wear + scratches);
}

function stone(u, v) {
    const x = 3.2 * Math.sin(Math.PI * v) * Math.cos(tau * u) + 7;
    const y = 3.2 * Math.cos(Math.PI * v) + 11;
    const z = 3.2 * Math.sin(Math.PI * v) * Math.sin(tau * u) + 14;
    const fog = clouds(x, y, z);
    const turbulence = clouds(x * 1.5 + 9, y * 1.5, z * 1.5);
    const marbling = .5 + .5 * Math.sin(y * 3.8 + x * 2.5 + z * 1.4 + 19 * turbulence);
    const milk = clamp(3.0 * (fog - .3) + .18 * marbling);
    const fissure = .10 * Math.max(0, 1 - 9 * Math.abs(marbling - .32));
    const jadeDark = [38, 77, 59];
    const jadePale = [166, 208, 171];
    const translucence = milk * .79 + fissure + .08 * v;
    return mix(jadeDark, jadePale, translucence);
}

function png(size, color) {
    function chunk(name, body) {
        const payload = Buffer.concat([Buffer.from(name), body]);
        let crc = 0xffffffff;
        for (const byte of payload) {
            crc ^= byte;
            for (let i = 0; i < 8; i++) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
        }
        const length = Buffer.alloc(4), checksum = Buffer.alloc(4);
        length.writeUInt32BE(body.length);
        checksum.writeUInt32BE((~crc) >>> 0);
        return Buffer.concat([length, payload, checksum]);
    }

    const header = Buffer.alloc(13);
    header.writeUInt32BE(size, 0);
    header.writeUInt32BE(size, 4);
    header[8] = 8;
    header[9] = 2;
    const stride = 1 + size * 3;
    const raw = Buffer.alloc(stride * size);
    for (let y = 0; y < size; y++) {
        for (let x = 0; x < size; x++) {
            const rgb = color((x + .5) / size, (y + .5) / size).map(c => Math.round(clamp(c, 0, 255)));
            raw.set(rgb, y * stride + 1 + x * 3);
        }
    }
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header),
        chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const json = {
    asset: { version: '2.0', generator: 'Thalassa moon-staff.mjs' },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ name: 'Moon Staff', mesh: 0 }],
    meshes: [{ primitives: [] }],
    accessors: [], bufferViews: [], materials: [], images: [], textures: [],
};
const chunks = [];
let offset = 0;

function bufferView(data, target) {
    const view = { buffer: 0, byteOffset: offset, byteLength: data.length };
    if (target) view.target = target;
    const padded = Buffer.concat([data, Buffer.alloc((4 - data.length % 4) % 4)]);
    chunks.push(padded);
    offset += padded.length;
    return json.bufferViews.push(view) - 1;
}

function accessor(data, type, count, componentType, bounds) {
    const target = componentType === 5123 ? 34963 : 34962;
    const view = bufferView(Buffer.from(data.buffer), target);
    return json.accessors.push({ bufferView: view, type, count, componentType, ...bounds }) - 1;
}

function material(name, texture, metallicFactor, roughnessFactor, emissiveFactor) {
    const image = json.images.push({ bufferView: bufferView(texture), mimeType: 'image/png' }) - 1;
    const index = json.textures.push({ source: image }) - 1;
    const pbrMetallicRoughness = { baseColorTexture: { index }, metallicFactor, roughnessFactor };
    const definition = { name, pbrMetallicRoughness };
    if (emissiveFactor) {
        definition.emissiveFactor = emissiveFactor;
        definition.emissiveTexture = { index };
    }
    json.materials.push(definition);
}

material('Aged deep teal enamel', png(256, (u, v) => patina(u, v, false)), .57, .41);
material('Worn gilded brass', png(256, (u, v) => patina(u, v, true)), .68, .34);
material('Clouded jade', png(256, stone), .04, .27, [.29, .36, .26]);

for (const [materialIndex, { vertices, indices }] of meshes.entries()) {
    const n = vertices.length;
    if (n > 65535) throw new Error('Staff primitive exceeds the uint16 index range');
    const floats = key => Float32Array.from(vertices.flatMap(vertex => vertex[key]));
    const p = floats('p');
    const bounds = {
        min: [0, 1, 2].map(axis => Math.min(...p.filter((_, i) => i % 3 === axis))),
        max: [0, 1, 2].map(axis => Math.max(...p.filter((_, i) => i % 3 === axis))),
    };
    json.meshes[0].primitives.push({
        attributes: {
            POSITION: accessor(p, 'VEC3', n, 5126, bounds),
            NORMAL: accessor(floats('n'), 'VEC3', n, 5126),
            TEXCOORD_0: accessor(floats('uv'), 'VEC2', n, 5126),
        },
        indices: accessor(Uint16Array.from(indices), 'SCALAR', indices.length, 5123),
        material: materialIndex,
    });
}

const bin = Buffer.concat(chunks);
json.buffers = [{ byteLength: bin.length }];
const meta = Buffer.from(JSON.stringify(json));
const padded = Buffer.concat([meta, Buffer.alloc((4 - meta.length % 4) % 4, 32)]);
const words = (...ints) => {
    const bytes = Buffer.alloc(4 * ints.length);
    ints.forEach((value, i) => bytes.writeUInt32LE(value, 4 * i));
    return bytes;
};
writeFileSync(new URL('./moon-staff.glb', import.meta.url), Buffer.concat([
    words(0x46546c67, 2, 28 + padded.length + bin.length, padded.length, 0x4e4f534a),
    padded, words(bin.length, 0x004e4942), bin,
]));
