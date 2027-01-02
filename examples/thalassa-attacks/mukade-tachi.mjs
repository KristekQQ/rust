// node examples/thalassa-attacks/mukade-tachi.mjs
// Mukade's rigid tachi. Grip origin at (0, 0, 0), cutting edge +X, tip +Y.
import { writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

const tau = 2 * Math.PI;
const mix = (a, b, t) => a + (b - a) * t;
const gaussian = x => Math.exp(-(x * x));
const clamp = (x, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, x));
const smooth = (lo, hi, x) => {
    const t = clamp((x - lo) / (hi - lo));
    return t * t * (3 - 2 * t);
};
const sub = (a, b) => a.map((v, i) => v - b[i]);
const cross = ([x, y, z], [a, b, c]) => [y * c - z * b, z * a - x * c, x * b - y * a];
const unit = a => a.map(v => v / Math.hypot(...a));
const dot = (a, b) => a.reduce((sum, v, i) => sum + v * b[i], 0);
const vertices = [];
const indices = [];

function triangle(a, b, c) {
    const [va, vb, vc] = [vertices[a], vertices[b], vertices[c]];
    const area = cross(sub(vb.p, va.p), sub(vc.p, va.p));
    if (dot(area, area) < 1e-22) return;
    if (dot(area, va.n) + dot(area, vb.n) + dot(area, vc.n) > 0) indices.push(a, b, c);
    else indices.push(a, c, b);
}

function surface(rows, columns, vertex) {
    const first = vertices.length;
    const stride = columns + 1;
    for (let i = 0; i <= rows; i++) {
        for (let j = 0; j <= columns; j++) vertices.push(vertex(i / rows, j / columns, i, j));
    }
    for (let i = 0; i < rows; i++) {
        for (let j = 0; j < columns; j++) {
            const a = first + i * stride + j;
            triangle(a, a + 1, a + stride);
            triangle(a + 1, a + stride + 1, a + stride);
        }
    }
}

const atlasWidth = 128;
const atlasHeight = 256;
const bladeUv = (s, t) => [mix(4.5, 123.5, s) / atlasWidth, mix(4.5, 186.5, t) / atlasHeight];
const swatches = {
    lacquer: [[24, 16, 23], .30, .20],
    patina: [[115, 77, 42], .51, .49],
    gold: [[192, 143, 69], .60, .34],
    glint: [[239, 191, 113], .47, .28],
    hide: [[115, 25, 46], .70, .04],
    silk: [[23, 16, 25], .50, .04],
    crimson: [[90, 14, 33], .47, .06],
    thread: [[167, 49, 69], .51, .06],
    garnet: [[72, 5, 28], .22, .15],
    ruby: [[173, 21, 54], .21, .22],
};
const swatchNames = Object.keys(swatches);
function swatch(name, u = .5, v = .5) {
    const index = swatchNames.indexOf(name);
    return [
        (index % 5 * 24 + mix(4.5, 19.5, u)) / atlasWidth,
        (200 + Math.floor(index / 5) * 24 + mix(4.5, 19.5, v)) / atlasHeight,
    ];
}

const bladeBase = .139;
const bladeTip = 1.52;
function bladePoint(t, s, height) {
    if (t === 1) return [0, bladeTip, 0];
    const halfWidth = .0325 * (1 - .30 * t);
    const kissaki = clamp((t - .923) / .077);
    const spine = .038 * 4 * t * (1 - t) - halfWidth * (1 - t ** 4);
    const width = 2 * halfWidth * (1 - kissaki ** 1.42);
    const depth = (1 - .42 * t) * (1 - kissaki ** 2);
    return [spine + s * width, mix(bladeBase, bladeTip, t), height * depth];
}

// Raised shinogi on each side, a narrow chamfer to the spine and a single cutting bevel.
const bladeSection = [[0, .0030], [.12, .0057], [.38, .0083], [.64, .0068], [1, 0]];
const bladeStations = [
    ...Array.from({ length: 41 }, (_, i) => .923 * i / 40),
    ...Array.from({ length: 8 }, (_, i) => mix(.923, 1, (i + 1) / 8)),
];
for (const face of [-1, 1]) {
    for (let j = 1; j < bladeSection.length; j++) {
        const [lowS, lowH] = bladeSection[j - 1];
        const [highS, highH] = bladeSection[j];
        surface(bladeStations.length - 1, 1, (_, u, i) => {
            const t = bladeStations[i];
            const s = mix(lowS, highS, u);
            const h = face * mix(lowH, highH, u);
            const here = bladePoint(t, s, h);
            const along = sub(bladePoint(Math.min(t, .999) + .001, s, h), bladePoint(Math.min(t, .999), s, h));
            const across = sub(bladePoint(Math.min(t, .999), highS, face * highH),
                bladePoint(Math.min(t, .999), lowS, face * lowH));
            const n = unit(face > 0 ? cross(across, along) : cross(along, across));
            return { p: here, n, uv: bladeUv(s, t) };
        });
    }
}
surface(bladeStations.length - 1, 1, (_, u, i) => {
    const t = bladeStations[i];
    return { p: bladePoint(t, 0, mix(-.003, .003, u)), n: [-1, 0, 0], uv: bladeUv(.06, t) };
});

// Elliptical grip, chased habaki, two gilt collars and lacquered kashira.
function fitting(profile, rx, rz, segments = 20) {
    function vertex(i, u, color) {
        const [y, r] = profile[i];
        const [loY, loR] = profile[Math.max(i - 1, 0)];
        const [hiY, hiR] = profile[Math.min(i + 1, profile.length - 1)];
        const a = tau * u;
        const x = Math.cos(a), z = Math.sin(a);
        const n = unit([x * (hiY - loY) / rx, loR - hiR, z * (hiY - loY) / rz]);
        return { p: [x * rx * r, y, z * rz * r], n, uv: swatch(color, u) };
    }
    for (let i = 0; i < profile.length - 1; i++) {
        surface(1, segments, (t, u) => vertex(i + t, u, profile[i][2]));
    }
}

const gripStart = -.133;
const gripEnd = .086;
fitting([[gripStart, 1, 'hide'], [-.087, .92, 'hide'], [.045, .93, 'hide'], [gripEnd, 1, 'hide']], .0255, .017);
fitting([
    [-.16, 0, 'patina'], [-.16, .69, 'gold'], [-.157, .96, 'glint'],
    [-.149, 1, 'patina'], [-.143, .99, 'lacquer'], [-.136, .98, 'lacquer'],
    [-.133, 1, 'gold'], [-.129, .90, 'patina'],
], .029, .023);
fitting([
    [.080, .87, 'patina'], [.083, .99, 'gold'], [.088, 1, 'glint'],
    [.092, .97, 'lacquer'], [.099, 1, 'gold'], [.103, .96, 'patina'],
], .031, .023);
fitting([
    [.118, 1, 'gold'], [.123, 1.02, 'glint'], [.126, .99, 'patina'],
    [.146, .95, 'gold'], [.157, .91, 'glint'], [.161, .87, 'patina'],
], .034, .012);

// Counter-wound ribbons cross on the two broad faces. The openings expose crimson ray skin.
function gripRadius(y) {
    if (y < -.087) return mix(1, .92, clamp((y - gripStart) / .046));
    if (y < .045) return mix(.92, .93, (y + .087) / .132);
    return mix(.93, 1, clamp((y - .045) / .041));
}

const pitch = .083;
for (const spin of [-1, 1]) {
    for (let turn = 0; turn <= 3; turn++) {
        const start = gripStart + turn * pitch - (spin < 0 ? .50 * pitch : .17 * pitch);
        const end = Math.min(start + pitch, gripEnd);
        const low = Math.max(start, gripStart);
        if (end <= low) continue;
        const silk = spin === 1 ? 'silk' : 'crimson';
        const binding = spin === 1 ? 'crimson' : 'thread';
        const ribbon = [[0, .13, binding], [.13, .50, silk], [.50, .87, silk], [.87, 1, binding]];
        for (const [left, right, color] of ribbon) {
            surface(26, 1, (t, across) => {
                const u = mix(left, right, across);
                const y = mix(low, end, t);
                const a = spin * tau * (y - start) / pitch;
                const yAt = clamp(y + (u - .5) * .024, gripStart, gripEnd);
                const over = (.5 + .5 * Math.cos(a)) ** 4;
                const crown = Math.sin(u * Math.PI);
                const lift = .00055 + crown * (.0028 + .0019 * over);
                const r = gripRadius(yAt);
                const n = unit([Math.cos(a) / .0255, 0, Math.sin(a) / .017]);
                return {
                    p: [Math.cos(a) * (.0255 * r + lift), yAt, Math.sin(a) * (.017 * r + lift)],
                    n, uv: swatch(color, across, t),
                };
            });
        }
    }
}

const guardY = .110;
const guardRx = .091;
const guardRz = .076;
const guardThickness = .006;
const guardNormal = (a, outward = 1) => unit([outward * Math.cos(a) / guardRx, 0, outward * Math.sin(a) / guardRz]);
const guardPoint = (a, r, y) => [guardRx * Math.cos(a) * r, y, guardRz * Math.sin(a) * r];
const petalCount = 6;
const guardOutline = a => .945 + .055 * Math.cos(petalCount * a);

// Each petal has an actual through opening. Its two pierced walls join at both ends.
for (let petal = 0; petal < petalCount; petal++) {
    function petalFrame(t) {
        const a = tau * (petal + t - .5) / petalCount;
        const opening = t > .125 && t < .875 ? Math.cos(Math.PI * (t - .5) / .75) : 0;
        const gap = opening ** .65;
        return { a, inner: .65 - .16 * gap, outer: .65 + .19 * gap, outline: guardOutline(a) };
    }
    for (const face of [-1, 1]) {
        const y = guardY + face * guardThickness;
        const n = [0, face, 0];
        for (const band of ['inner', 'outer', 'rim']) {
            surface(16, 1, (t, u) => {
                const { a, inner, outer, outline } = petalFrame(t);
                if (band === 'inner') return { p: guardPoint(a, mix(0, inner, u), y), n, uv: swatch('lacquer', t, u) };
                if (band === 'outer') return { p: guardPoint(a, mix(outer, outline - .062, u), y), n, uv: swatch('lacquer', t, u) };
                return {
                    p: guardPoint(a, mix(outline - .062, outline, u), y - face * .0018 * u),
                    n: unit([Math.cos(a) * .22, face, Math.sin(a) * .22]), uv: swatch('gold', t, u),
                };
            });
        }
    }
    for (const wall of ['inner', 'outer', 'rim']) {
        const rim = wall === 'rim';
        surface(rim ? 16 : 12, 1, (t, u) => {
            const { a, inner, outer, outline } = petalFrame(rim ? t : mix(.125, .875, t));
            const r = rim ? outline : wall === 'inner' ? inner : outer;
            const depth = guardThickness - (rim ? .0018 : 0);
            const n = guardNormal(a, wall === 'outer' ? -1 : 1);
            const wallY = mix(guardY - depth, guardY + depth, u);
            return { p: guardPoint(a, r, wallY), n, uv: swatch(rim ? 'gold' : 'patina', t, u) };
        });
    }
}

function ornament(points, radius, color, up, radial = 5) {
    surface(points.length - 1, radial, (_, u, i) => {
        const axis = unit(sub(points[Math.min(i + 1, points.length - 1)], points[Math.max(0, i - 1)]));
        const right = unit(cross(axis, up));
        const forward = cross(right, axis);
        const n = right.map((v, j) => v * Math.cos(tau * u) + forward[j] * Math.sin(tau * u));
        const r = i === 0 || i === points.length - 1 ? radius * .18 : radius;
        return { p: points[i].map((v, j) => v + r * n[j]), n, uv: swatch(color, u, i / (points.length - 1)) };
    });
}

for (const face of [-1, 1]) {
    const y = guardY + face * (guardThickness + .0011);
    // Two small centipedes circle opposite shoulders of the flower.
    for (const phase of [0, Math.PI]) {
        function body(t, inset = 0) {
            const a = phase + mix(-.53, .53, t);
            const r = guardOutline(a) - .083 + .014 * Math.sin(tau * t);
            return guardPoint(a, r + inset, y);
        }
        ornament(Array.from({ length: 12 }, (_, i) => body(i / 11)), .0025, 'crimson', [0, 1, 0]);
        for (let i = 1; i < 10; i++) {
            const t = i / 10;
            ornament([body(t - .042, -.051), body(t - .017, -.029), body(t),
                body(t - .017, .029), body(t - .042, .051)], .00135, 'glint', [0, 1, 0], 4);
        }
    }
}

function rubySetting(face) {
    const y = -.145;
    const z = face * .0195;
    const normal = [0, 0, face];
    const gemPoint = (r, a, height) => [.0115 * r * Math.cos(a), y + .0090 * r * Math.sin(a), z + face * height];
    const row = [[1.14, 0, 'patina'], [1.035, .0035, 'glint'], [.84, .004, 'gold'],
        [.76, .005, 'garnet'], [.44, .008, 'ruby'], [0, .008, 'garnet']];
    for (let i = 1; i < row.length; i++) {
        for (let j = 0; j < 8; j++) {
            const a = j * tau / 8 + Math.PI / 8;
            const b = a + tau / 8;
            const [outer, outerZ, outerColor] = row[i - 1];
            const [inner, innerZ] = row[i];
            const start = vertices.length;
            const p = [gemPoint(outer, a, outerZ), gemPoint(outer, b, outerZ),
                gemPoint(inner, a, innerZ), gemPoint(inner, b, innerZ)];
            let n = unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
            if (dot(n, normal) < 0) n = n.map(v => -v);
            for (let k = 0; k < p.length; k++) {
                const color = i === 4 && j % 3 !== 0 ? 'garnet' : outerColor;
                vertices.push({ p: p[k], n, uv: swatch(color) });
            }
            triangle(start, start + 1, start + 2);
            triangle(start + 1, start + 3, start + 2);
        }
    }
}

rubySetting(1);
rubySetting(-1);

function noise(x, y) {
    let n = Math.imul(x + 29, 374761393) ^ Math.imul(y + 59, 668265263);
    n = Math.imul(n ^ (n >>> 13), 1274126177);
    return ((n ^ (n >>> 16)) >>> 0) / 4294967295;
}

function atlas(x, y, properties) {
    const grain = noise(x, y) - .5;
    if (y < 197) {
        const s = clamp((x - 4) / 119);
        const t = clamp((y - 4) / 182);
        const temper = .652 + .028 * Math.sin(tau * (7.2 * t + .18 * Math.sin(tau * 2.8 * t)))
            + .009 * Math.sin(tau * 29 * t);
        const bevel = smooth(temper - .020, temper + .060, s);
        if (properties) return [255, mix(95, 55, bevel), mix(150, 73, bevel)];
        const ridge = .7 + .30 * gaussian((s - .42) * 4);
        const polish = smooth(.86, .995, s);
        const sheen = 5 * Math.sin(tau * (2.6 * t + s * .13)) + 7 * (noise(x, 20) - .5);
        const hamon = gaussian((s - temper) * 103) * 31;
        const yokote = gaussian((t - .923 - .012 * s) * 380) * 16;
        const steel = [100, 133, 157].map(c => c * ridge + sheen + grain * 7);
        const silver = [218, 234, 245].map(c => mix(c, 254, polish) + grain * 4);
        return steel.map((c, i) => mix(c, silver[i], bevel) + hamon + yokote);
    }

    const cell = Math.min(4, Math.floor(x / 24)) + 5 * (y >= 224 ? 1 : 0);
    const name = swatchNames[cell];
    const [rgb, roughness, metallic] = swatches[name];
    if (properties) return [255, 255 * roughness, 255 * metallic];
    const weave = name === 'silk' || name === 'crimson' || name === 'thread';
    const texture = weave ? grain * 10 + (y % 3 === 0 ? 9 : -2) : grain * 15;
    return rgb.map(v => v + texture);
}

function png(color) {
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
    header.writeUInt32BE(atlasWidth, 0);
    header.writeUInt32BE(atlasHeight, 4);
    header[8] = 8;
    header[9] = 2;
    const stride = 1 + atlasWidth * 3;
    const raw = Buffer.alloc(stride * atlasHeight);
    for (let y = 0; y < atlasHeight; y++) {
        for (let x = 0; x < atlasWidth; x++) {
            raw.set(color(x, y).map(c => Math.round(clamp(c, 0, 255))), y * stride + 1 + x * 3);
        }
    }
    return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header),
        chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))]);
}

const json = {
    asset: { version: '2.0', generator: 'Thalassa mukade-tachi.mjs' },
    scene: 0,
    scenes: [{ nodes: [0] }],
    nodes: [{ name: 'Mukade Tachi', mesh: 0 }],
    meshes: [{ name: 'Mukade Tachi', primitives: [] }],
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

function texture(data) {
    const source = json.images.push({ bufferView: bufferView(data), mimeType: 'image/png' }) - 1;
    return json.textures.push({ source }) - 1;
}

const color = texture(png((x, y) => atlas(x, y, false)));
const properties = texture(png((x, y) => atlas(x, y, true)));
json.materials.push({
    name: 'Tempered steel, lacquer, gold and garnet',
    pbrMetallicRoughness: { baseColorTexture: { index: color }, metallicRoughnessTexture: { index: properties } },
    emissiveFactor: [.29, .32, .36],
    emissiveTexture: { index: color },
});

const count = vertices.length;
if (count > 65535) throw new Error('Tachi primitive exceeds the uint16 index range');
const floats = key => Float32Array.from(vertices.flatMap(vertex => vertex[key]));
const positions = floats('p');
const min = [Infinity, Infinity, Infinity];
const max = [-Infinity, -Infinity, -Infinity];
positions.forEach((value, i) => {
    const axis = i % 3;
    min[axis] = Math.min(min[axis], value);
    max[axis] = Math.max(max[axis], value);
});
json.meshes[0].primitives.push({
    attributes: {
        POSITION: accessor(positions, 'VEC3', count, 5126, { min, max }),
        NORMAL: accessor(floats('n'), 'VEC3', count, 5126),
        TEXCOORD_0: accessor(floats('uv'), 'VEC2', count, 5126),
    },
    indices: accessor(Uint16Array.from(indices), 'SCALAR', indices.length, 5123),
    material: 0,
});

const bin = Buffer.concat(chunks);
json.buffers = [{ byteLength: bin.length }];
const meta = Buffer.from(JSON.stringify(json));
const padded = Buffer.concat([meta, Buffer.alloc((4 - meta.length % 4) % 4, 32)]);
const words = (...ints) => {
    const bytes = Buffer.alloc(4 * ints.length);
    ints.forEach((value, i) => bytes.writeUInt32LE(value, 4 * i));
    return bytes;
};
writeFileSync(new URL('./mukade-tachi.glb', import.meta.url), Buffer.concat([
    words(0x46546c67, 2, 28 + padded.length + bin.length, padded.length, 0x4e4f534a),
    padded, words(bin.length, 0x004e4942), bin,
]));
