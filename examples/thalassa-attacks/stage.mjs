// Offline asset bake. Run with node examples/thalassa-attacks/stage.mjs.
import { lit, unlit, primitive, polar, face, prism, writeGlb } from './stage-geometry.mjs';
import { PNG } from 'pngjs';

const { PI, cos, sin, sqrt, abs, atan2, hypot, min, max, floor, exp } = Math;
const turn = 2 * PI;
const mix = (a, b, t) => a + (b - a) * t;
const blend = (a, b, t) => a.map((v, i) => mix(v, b[i], t));
const clamp = (x, a = 0, b = 1) => max(a, min(b, x));
const fract = x => x - floor(x);
const smooth = (a, b, x) => {
    const t = clamp((x - a) / (b - a));
    return t * t * (3 - 2 * t);
};
let seed = 120487;
const random = () => (seed = Math.imul(seed, 1664525) + 1013904223 >>> 0) / 4294967296;
const hash = (x, y) => {
    const n = Math.imul(x ^ 0x749e6, 0x19a78015) ^ Math.imul(y ^ 0x56077, 0x4ab79da3);
    return ((n ^ n >>> 15) >>> 0) / 4294967296;
};
function noise(x, y) {
    const i = floor(x), j = floor(y);
    const u = smooth(0, 1, x - i), v = smooth(0, 1, y - j);
    return mix(mix(hash(i, j), hash(i + 1, j), u), mix(hash(i, j + 1), hash(i + 1, j + 1), u), v);
}
function clouds(x, y) {
    let v = 0, weight = .52;
    for (let i = 0; i < 5; i++) {
        v += noise(x, y) * weight;
        [x, y] = [x * 1.83 + y * .86 + 32, y * 1.83 - x * .86 - 17];
        weight *= .49;
    }
    return v;
}
function texture(width, height, paint) {
    const png = new PNG({ width, height });
    for (let j = 0; j < height; j++) for (let i = 0; i < width; i++) {
        const color = paint((i + .5) / width, (j + .5) / height);
        const grain = 2 * (random() - .5), k = 4 * (j * width + i);
        for (let c = 0; c < 3; c++) png.data[k + c] = Math.round(clamp(color[c] + grain, 0, 255));
        png.data[k + 3] = 255;
    }
    return PNG.sync.write(png, { colorType: 2 });
}
const court = 16.25;
function stone(x, z) {
    const slab = clouds(x * .74, z * .68);
    const mottled = noise(x * 3.5, z * 4.1);
    const fracture = abs(noise(x * .8 + z * .59, z * 2.4) + .11 * mottled - .57);
    const flake = noise(x * 18, z * 17);
    const lamina = noise(x * 3 + z * 10, z * 16);
    return 32 * (slab - .5) + 15 * (mottled - .5) + 13 * (flake - .5) +
        7 * (lamina - .5) - 13 * (1 - smooth(.006, .054, fracture)) * slab;
}
const hoop = [3.47, 3.60, 7.49, 7.68, 9.77, 10.04, 12.85, 13.04, 14.89];
const floorTexture = texture(1792, 1792, (u, v) => {
    const x = (u * 2 - 1) * court, z = (v * 2 - 1) * court;
    const r = hypot(x, z), a = atan2(x, z);
    const warp = noise(x * 8, z * 7) - .5;
    const w = .022 * warp + .037 * (noise(x * 2.4, z * 2.4) - .5);
    const annulus = max(0, floor((r + w + .45) / .99));
    const segments = max(8, Math.round(annulus * 4.63));
    const around = (a / turn + .5) * segments + annulus * .382 + w * .37;
    const radial = fract((r + w + .45) / .99);
    const wedge = fract(around);
    const jointA = min(radial, 1 - radial) * .99;
    const jointB = min(wedge, 1 - wedge) * turn * r / segments;
    const edge = min(jointA, jointB);
    const block = hash(annulus, ((floor(around - annulus * .382) + segments) % segments));
    const darkBorder = smooth(8.43, 8.53, r) * (1 - smooth(8.97, 9.07, r)) +
        smooth(12.58, 12.72, r) * (1 - smooth(13.13, 13.28, r));
    const bevel = (jointA < jointB ? (radial < .5 ? 7 : -4) : (wedge < .5 ? 6 : -5)) *
        exp(-edge * 29);
    const value = stone(x, z) + (block - .5) * 25 + bevel - 21 * darkBorder -
        13 * smooth(9, court, r);
    let color = blend([32 + warp * 8, 41 + warp * 8, 48 + warp * 8],
        [76 + value, 94 + value, 109 + value], smooth(.011, .034, edge));
    let design = 1;
    for (const ring of hoop) design = min(design, abs(r - ring));
    const petal = abs(cos(4 * a));
    if (r > .39 && r < 3.35) {
        design = min(design, abs(r - (.58 + 2.68 * petal)) * .64,
            abs(r - (.61 + 2.24 * petal)) * .66,
            abs(r - (.37 + 1.17 * abs(sin(4 * a)))) * .75);
    }
    if (r > 7.70 && r < 9.65) {
        const t = abs(fract(a / turn * 24 + .5) - .5) * 2;
        design = min(design, abs(abs(r - 8.66) + t * .90 - .88) * .68);
        if (t < .25) design = min(design, abs(abs(r - 8.66) + t * .45 - .14) * .75);
    }
    if (r > 9.9 && r < 12.86) {
        const t = abs(fract(a / turn * 16 + .5) - .5) * r * turn / 16;
        design = min(design, abs(t + abs(r - 11.56) * .45 - .60) * .8);
    }
    if (r > 13.53 && r < 14.91) {
        const t = abs(fract(a / turn * 48 + .5) - .5) * 2;
        design = min(design, abs(abs(r - 14.26) + t * .63 - .63) * .66);
    }
    const antique = noise(x * 5.3, z * 6.1), inlay = 1 - smooth(.019, .042, design);
    color = blend(color, [57, 48, 41], (1 - smooth(.035, .068, design)) * .71);
    color = blend(color, [103 + 42 * antique, 79 + 37 * antique, 54 + 26 * antique],
        inlay * (.50 + .45 * smooth(.008, .041, edge)));
    return color;
});
const wallTexture = texture(512, 512, (u, v) => {
    const x = u * 4, y = v * 4, rough = stone(x, y);
    const row = floor(y / .38), z = x + (row % 2) * .37;
    const gap = min(abs(y / .38 - Math.round(y / .38)) * .38,
        abs(z / .78 - Math.round(z / .78)) * .78);
    const tint = hash(floor(z / .78), row) * 17 - 8;
    const value = 75 + rough * .9 + tint - 25 * (1 - smooth(.008, .023, gap));
    return [value - 5, value + 8, value + 14];
});
// Bake distant terrain into the panorama. Ridged silhouettes get
// progressively softer through the layers of low, side-lit cloud.
const horizonWidth=3584;
const hills=Array.from({length:5},(_,i)=>Array.from({length:horizonWidth},(_,j)=>{
    const a=turn*j/horizonWidth, x=sin(a),z=cos(a);
    let y=.097-i*.049;
    for(let k=0;k<8;k++){
        const f=(2**k)*(3.1+.23*i);
        const n=noise(x*f+i*72+45,z*f+i*31+61);
        y+=((1-abs(n*2-1))-.45)*.162*(.57**k);
    }
    return y;
}));
const skyTexture=texture(horizonWidth,horizonWidth/2,(u,v)=>{
    const a=u*turn,e=(.5-v)*PI,x=sin(a),z=cos(a),column=floor(u*horizonWidth);
    const window=exp(-2.2*(1-cos(a-2.51)))*exp(-((e-.14)**2)*7.4);
    const horizon=exp(-4.2*abs(e-.083));
    let color=blend([9,18,33],[92,146,168],horizon*.99);
    color=blend(color,[236,216,169],window*(.18+.53*horizon));
    const cloud=clouds(x*5+z*2.41+32,e*14+z*1.23+15);
    const rift=clouds(x*12+z*3+12,e*24-z*3+cloud*2.5);
    const w=cloud*.73+rift*.27;
    const scatter=smooth(.3,.72,w+.22*smooth(.05,.46,e));
    color=blend(color,[12,31,53],scatter*.94);
    color=blend(color,[213,216,202],window*.27*exp(-42*(w-.38)**2)*horizon);
    const streaks=clouds(x*29+11,z*16+e*62+52);
    for(let i=0;i<5;i++){
        const h=hills[i][column],depth=h-e;
        if(depth<0)continue;
        const ridge=hills[i][(column+3)%horizonWidth]-hills[i][(column-3+horizonWidth)%horizonWidth];
        const shade=clamp(.47+ridge*17+.27*(streaks-.4));
        const ice=smooth(.024,.135,h)*smooth(.08,.001,depth+streaks*.062)*.51;
        const rock=blend([25-i*4,51-i*8,67-i*8],[88,124,138],shade*.59+ice);
        const mist=clamp(.53-i*.11+smooth(.008,.127,depth)*(.25+.35*w));
        const distant=blend(rock,[128+49*window,166+18*window,177],mist);
        color=blend(color,distant,smooth(0,.002,depth));
    }
    const wisps=clouds(x*7+z*5+4,e*62+rift*1.8);
    const mist=exp(-82*(e-.012)**2)*smooth(.42,.72,wisps*.65+streaks*.25+w*.1);
    color=blend(color,[151,176,179],mist*.7);
    return blend(color,[11,24,33],smooth(-.06,-.39,e));
});

const ground = [], background = [];
const slate = primitive(ground, 0);
const trim = primitive(ground, 1);
const masonry = primitive(ground, 2);
const metal = primitive(ground, 3);
const flame = primitive(ground, 4);
const panorama = primitive(background, 0);

function ring(group, a, b, r1, r2, y1, y2, color, steps = 1) {
    for (let i = 0; i < steps; i++) {
        const from = mix(a, b, i / steps), to = mix(a, b, (i + 1) / steps);
        const shape = (y, inset) => [
            polar(from, r1 + inset, y), polar(from, r2 - inset, y),
            polar(to, r2 - inset, y), polar(to, r1 + inset, y),
        ];
        prism(group, shape(y1, 0), shape(y2, .012), color);
    }
}

for (let i = 0; i < 128; i++) {
    const a = i * turn / 128, b = (i + 1) * turn / 128;
    const rim = angle => court - .032 + .027 * cos(angle * 17) + .034 * sin(angle * 53);
    const points = [[0, 0, 0], polar(a, rim(a)), polar(b, rim(b))];
    face(slate, points, undefined, points.map(([x, , z]) => [x / (2 * court) + .5, z / (2 * court) + .5]), [0, 1, 0]);
    const corners = (r, y) => [polar(a, r, y), polar(b, r, y)];
    const [upperA, upperB] = corners(court, -.065);
    const [baseA, baseB] = corners(16.7, -.52);
    face(trim, [upperA, upperB, baseB, baseA], [175, 198, 208]);
}
for (let i = 0; i < 100; i++) {
    const a = i * turn / 100, b = (i + 1) * turn / 100;
    const foot = 16.86 + .28 * cos(a * 6) + .20 * sin(a * 13);
    const shade = 196 + random() * 37;
    ring(masonry, a, b - random() * .002, 15.72, foot, -1.32, -.056 + .031 * random(), [shade - 14, shade, shade + 4]);
    ring(masonry, a, b, 13, foot + .43, -4.3 - random(), -1.29, [shade - 34, shade - 22, shade - 18]);
}

function localFrame(a, radius) {
    return (x, y, z) => [sin(a) * (radius + z) + cos(a) * x, y,
        cos(a) * (radius + z) - sin(a) * x];
}
function block(frame, group, x, z, y, h, width, depth, taper, shade, skew = 0) {
    const section = (Y, w, d, offset) => [
        frame(x - w + offset, Y, z - d), frame(x - w + offset, Y, z + d),
        frame(x + w + offset, Y, z + d), frame(x + w + offset, Y, z - d),
    ];
    prism(group, section(y, width / 2, depth / 2, 0),
        section(y + h, width * taper / 2, depth * taper / 2, skew),
        [shade - 7, shade, shade + 5], [shade + 6, shade + 11, shade + 15]);
}
function pier(frame, x, height, width, crown, tone) {
    block(frame, masonry, x, 0, -.62, .68, width + .74, width + .88, .9, tone - 4);
    block(frame, trim, x, 0, .04, .20, width + .60, width + .59, .93, tone + 12);
    block(frame, trim, x, 0, .24, .10, width + .27, width + .30, .92, tone + 19);
    const courses = Math.ceil((height - .34) / .55);
    for (let i = 0; i < courses; i++) {
        const y = mix(.34, height, i / courses);
        const w = mix(width, width * .73, i / courses);
        block(frame, masonry, x + .036 * (random() - .5), 0, y, (height - .34) / courses - .012,
            w, w * .94, .976, tone + random() * 27 - 12);
    }
    for (const z of [-1, 1]) {
        block(frame, trim, x, z * width * .42, .3, min(height - .31, 3.2),
            width * .33, width * .36, .72, tone + 3);
    }
    if (crown) {
        const top = width * .74;
        block(frame, trim, x, 0, height, .16, top * 1.18, top * 1.18, 1.04, tone + 25);
        block(frame, trim, x, 0, height + .16, .15, top * 1.23, top * 1.23, .72, tone + 8);
        block(frame, masonry, x, 0, height + .31, min(2.62, width * 2.4), top * .75,
            top * .74, .045, tone - 10, .09 * (random() - .5));
    } else {
        for (let i = 0; i < 4; i++) {
            block(frame, masonry, x + width * (random() - .5) * .55, width * (random() - .5) * .55,
                height - .1, .12 + .64 * random(), width * .26, width * .33, .71,
                tone + 6 * i, .07 * (random() - .5));
        }
    }
}
function ogive(frame, center, span, spring, depth, coverage, tone) {
    const profile = (side, p, lip) => {
        const a = p * PI / 3;
        return [center + side * (-span + (2 * span + lip) * cos(a)),
            spring + (2 * span + lip) * sin(a)];
    };
    for (const side of [-1, 1]) {
        const reach = side < 0 ? coverage[0] : coverage[1];
        const steps = max(1, Math.ceil(reach * 12));
        for (let j = 0; j < steps; j++) {
            const a = j / steps * reach, b = (j + .972) / steps * reach;
            const palette = tone - 12 + random() * 29;
            for (const [inner, outer, d, group, shade] of [
                [0, .36, depth, masonry, palette],
                [-.035, .066, depth + .105, trim, palette + 19],
                [.302, .42, depth + .064, trim, palette + 5],
            ]) {
                const corners = [
                    profile(side, a, inner), profile(side, b, inner),
                    profile(side, b, outer), profile(side, a, outer),
                ];
                if (side > 0) corners.reverse();
                const at = z => corners.map(([x, y]) => frame(x, y, z));
                prism(group, at(d), at(-d), [shade - 7, shade, shade + 4]);
                face(group, at(d).reverse(), [shade - 7, shade, shade + 4]);
            }
        }
    }
}
function torch(frame, x, height) {
    const ball = (center, base, levels, group, colors) => {
        const rings = levels.map(([r, h, drift]) =>
            Array.from({ length: 8 }, (_, i) => {
                const a = i * turn / 8;
                return frame(center + r * cos(a) + drift, base + h, -.78 + r * sin(a));
            }));
        for (let k = 0; k < rings.length - 1; k++) for (let i = 0; i < 8; i++) {
            const j = (i + 1) % 8;
            face(group, [rings[k][i], rings[k + 1][i], rings[k + 1][j], rings[k][j]],
                [colors[k], colors[k + 1], colors[k + 1], colors[k]]);
        }
    };
    ball(x, height, [[.09, -.42, 0], [.11, -.10, 0], [.24, .015, 0], [.25, .085, 0]],
        metal, [[75, 58, 49], [103, 70, 50], [125, 84, 55], [156, 105, 61]]);
    for (const dx of [-.106, .035, .11]) {
        const h = .60 + .35 * random();
        ball(x + dx, height, [[.055, .045, 0], [.116, .14, 0], [.063, .38 * h, .023],
            [.039, .58 * h, .045], [0, h, .14]], flame,
        [[153, 57, 14], [246, 128, 28], [255, 195, 79], [255, 148, 53], [171, 53, 12]]);
    }
}

for (const [i, angle, radius, width, left, right, arch, ember] of [
    [0, .09, 22.8, 2.22, 4.65, 6.05, [.4, .11], 0],
    [1, .85, 23.2, 2.05, 7.30, 4.72, [.89, .52], 1],
    [2, 1.73, 21.8, 2.48, 4.21, 7.08, [.27, .99], 2],
    [3, 2.18, 22.7, 2.16, 5.55, 6.68, [1, 1], 2],
    [4, 3.32, 24.7, 2.23, 3.00, 5.49, [0, .56], 1],
    [5, 4.00, 22.8, 2.67, 7.34, 4.39, [1, .82], 0],
    [6, 4.83, 24.8, 2.26, 5.26, 6.55, [.31, .75], 2],
    [7, 5.51, 22.2, 2.56, 6.67, 4.20, [1, 1], 0],
]) {
    const frame = localFrame(angle, radius);
    const tone = 191 + random() * 40;
    const foot = 2.28;
    block(frame, masonry, 0, .82, -4.1, 3.64, width * 2 + 3.28, 4.54, .80, tone - 17);
    block(frame, trim, 0, .67, -.50, .40, width * 2 + 3.30, 3.79, .93, tone + 5);
    pier(frame, -width - .33, left, 1.13, i % 3 === 1, tone);
    pier(frame, width + .33, right, 1.28, i % 2 === 0, tone - 7);
    ogive(frame, 0, width - .16, min(left, right) - .22, .39, arch, tone);
    for (const side of [-1, 1]) {
        block(frame, masonry, side * (width + 1.53), 1.20, -.39, foot + .4 * random(),
            1.31, 1.65, .71, tone - 19, side * .14);
    }
    for (let j = 0; j < 11; j++) {
        const x = (random() - .5) * (width * 2 + 1.7);
        block(frame, masonry, x, .5 - 1.4 * random(), -.15, .06 + .15 * random(),
            .15 + .35 * random(), .23 + .20 * random(), .71, tone - 27 + 22 * random());
    }
    if (ember) torch(frame, (ember === 1 ? -1 : 1) * (width + .33), 2.05);
}
for (const angle of [.36, 1.30, 2.09, 2.80, 3.67, 4.45, 5.19, 5.96]) {
    const frame = localFrame(angle, 21 + random() * 2.1);
    const tone = 159 + 37 * random();
    for (let i = -4; i <= 4; i++) {
        const h = max(.26, (1.45 - .21 * abs(i)) * random() + .28);
        block(frame, masonry, i * .72, .07 * (random() - .5), -1.96, 1.6 + h,
            .71, 1.33, .91, tone + random() * 23);
    }
}
for (let i = 0; i < 66; i++) {
    const a = i * turn / 66 + .034 * random(), span = .025 + random() * .035;
    const tone = 141 + random() * 64;
    if (i % 5 !== 0) ring(trim, a, a + span, 15.31, 16.13, -.09,
        .03 + .055 * random(), [tone, tone + 15, tone + 20]);
    if (i % 7 === 0) {
        const frame = localFrame(a, 15.7);
        block(frame, masonry, 0, 0, 0, .06 + random() * .18, .16 + random() * .47,
            .15 + .32 * random(), .78, tone);
    }
}

const dome = 105, longitude = 112, latitude = 52;
function skyPoint(u, v) {
    const e = (.5 - v) * PI;
    return polar(u * turn, dome * cos(e), 3 + dome * sin(e));
}
for (let i = 0; i < longitude; i++) for (let j = 0; j < latitude; j++) {
    const a = i / longitude, b = (i + 1) / longitude, c = j / latitude, d = (j + 1) / latitude;
    const coords = j === 0 ? [[a, c], [a, d], [b, d]] : j === latitude - 1 ?
        [[a, c], [a, d], [b, c]] : [[a, c], [a, d], [b, d], [b, c]];
    face(panorama, coords.map(([u, v]) => skyPoint(u, v)), undefined, coords);
}

writeGlb('stage', ground, [lit(0, .87), lit(1, .76), lit(1, .94), lit(null, .70, .29), unlit()],
    [floorTexture, wallTexture]);
writeGlb('stage-sky', background, [unlit(0)], [skyTexture]);
