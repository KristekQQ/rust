const {PI, sin, cos, abs, floor, max, min, pow, exp} = Math;
const TAU = 2 * PI;
const Y = [0, 1, 0];
const Z = [0, 0, 1];
const WHITE = [1, 1, 1];
const IRON = [.059, .054, .057];
const BLACK = [.027, .022, .024];
const BRONZE = [.49, .285, .108];
const AMBER = [.83, .484, .196];
const SKIN = [.53, .396, .338];
const SIDES = [0, .25, .75, 1];
const unit = value => max(0, min(1, value));
const lerp = (a, b, t) => a + (b - a) * t;
const fade = t => unit(t) ** 2 * (3 - 2 * unit(t));

export function buildBody({bones, extra, loft, rod, ball, axes, at, norm, add, mul, mix, sub, cross, dot, joint}) {
    function tube(rows, segments, color, texture = null, caps = false, skin = null, breaks = [0, 1]) {
        const frames = rows.map(([p], i) => {
            const down = norm(sub(rows[min(i + 1, rows.length - 1)][0], rows[max(0, i - 1)][0]));
            return axes(down);
        });
        const frameByRow = new Map(rows.map((row, i) => [row, frames[i]]));
        loft(rows, segments, (row, t) => {
            const [p, width, depth = width] = row;
            const [right, front] = frameByRow.get(row);
            return at(p, right, width * sin(t), front, depth * cos(t));
        }, color, texture, breaks, caps, skin ?? undefined);
    }

    // Open throat, clavicles and neckline share the chest skin. The upper neck
    // follows the head, keeping the jaw join intact when she looks sideways.
    joint(2);
    const throat = [
        [1.71, .049, .045, .058, 151, 15, 1],
        [1.678, .045, .044, .052, 170, 15, .95],
        [1.645, .047, .045, .046, 185, 15, .55],
        [1.615, .059, .052, .039, 195, 20, .06],
        [1.591, .085, .065, .033, 201, 29, 0],
        [1.56, .125, .087, .035, 206, 44, 0],
        [1.522, .116, .103, .034, 211, 38, 0],
    ];
    loft(throat, 28, ([y, w, d, z], t) => [
        w * sin(t),
        y - .018 * max(0, cos(t)) * fade((1.643 - y) / .094),
        z + d * cos(t) + .008 * max(0, cos(t)) * exp(-(((y - 1.64) / .03) ** 2)) * abs(sin(2 * t)),
    ], WHITE, ([y, , , , v, w], t, side) => side === 1 ?
        [266+sin(t)*min(73, w*3.25), 896+336+unit((1.629-y)/.107)*109] :
        [1547 - w * sin(t) * .81, max(157, min(186, v - 14))],
    // The rear neck surface is rigid on Chest like the other skins. The
    // grapple and weak point ray can therefore hit it in chest bind space.
    SIDES, false, (row,t) => [2,3,row[6]*(row[0]>1.68?1:fade((cos(t)+.82)/.7))]);

    // Fitted kimono. The front opening descends to a V while the rear collar
    // remains high. Breast and sleeve volumes are built into the silhouette.
    const bodice = [
        [1.609, .076, .075, .031, 193, 37],
        [1.588, .123, .093, .032, 200, 57],
        [1.567, .175, .104, .03, 207, 72],
        [1.545, .202, .11, .027, 216, 77],
        [1.512, .192, .118, .026, 230, 71],
        [1.478, .183, .122, .028, 241, 65],
        [1.444, .173, .121, .028, 253, 61],
        [1.409, .161, .111, .024, 266, 56],
        [1.364, .151, .099, .018, 279, 50],
        [1.308, .145, .094, .014, 293, 48],
        [1.246, .151, .096, .01, 318, 46],
        [1.157, .163, .109, .01, 346, 50],
    ];
    function kimonoPoint([y, w, d, z], t) {
        const s = sin(t);
        const f = max(0, cos(t));
        const lapel = .102 * fade((y - 1.48) / .129) * f ** 5;
        const bust = f ** 1.5 * .026 * exp(-(((y - 1.445) / .057) ** 2 + ((abs(s) - .46) / .35) ** 2));
        return [s * w, y - lapel, z + d * cos(t) + bust + .0045 * sin(7 * t + y * 24)];
    }
    loft(bodice, 44, kimonoPoint, WHITE, ([y, , , , v, w], t, side) => [
        side === 1 ? 233 + w * sin(t) : 1548 - w * sin(t) * .9,
        v + (side === 1 ? 29 * fade((y - 1.49) / .12) * max(0, cos(t)) ** 4 : -2),
    ], SIDES, false, row => [1, 2, fade((row[0] - 1.15) / .17)]);

    for (const sign of [-1, 1]) {
        const fold = [
            [0, 1.605, .091, -.015, 190, 186], [.13, 1.588, .112, .048, 197, 194],
            [.29, 1.562, .102, .095, 207, 206], [.49, 1.527, .067, .129, 219, 218],
            [.68, 1.483, .024, .158, 238, 233], [.85, 1.442, -.018, .162, 256, 251],
            [1, 1.401, -.061, .139, 270, 271],
        ].map(([, y, x, z, v, u]) => [[sign * x, y, z + (sign > 0 ? .009 : 0)], .017, .008, v, u]);
        tube(fold, 12, WHITE, ([, , , v, u], t) => v<239 ?
            [266+sign*(108-1.42*(v-190))+sin(t)*13,896+404+(v-190)*1.95] :
            [233 + sign * (233 - u) + 7.5 * sin(t), v]);
    }

    // Dark brocade obi over the bottom of the kimono and a tied kumihimo cord.
    const obi = [
        [1.388, .132, .097, .019, 279], [1.374, .151, .111, .021, 286],
        [1.352, .157, .115, .022, 291], [1.324, .156, .109, .022, 300],
        [1.288, .151, .105, .02, 311], [1.259, .154, .107, .018, 320],
        [1.23, .157, .111, .014, 333], [1.199, .16, .114, .012, 345],
        [1.173, .151, .105, .01, 350],
    ];
    function sashPoint([y, w, d, z], t) {
        const ripples = .0032 * sin(11 * t + y * 29) + .0021 * cos(15 * t - y * 50);
        return [(w + ripples) * sin(t), y + .009 * sin(2 * t) + .004 * cos(t), z + (d + ripples) * cos(t)];
    }
    loft(obi, 44, sashPoint, WHITE, ([, , , , v], t, side) => [
        side === 1 ? 231 + 47 * sin(t) : 1549 - 45 * sin(t), v,
    ], SIDES, false, row => [1, 2, fade((row[0] - 1.163) / .18)]);
    joint(1);
    const cordColors = [[.152, .105, .085], [.27, .188, .141], [.213, .139, .102]];
    for (let strand = 0; strand < cordColors.length; strand++) {
        const phase = TAU * strand / 3;
        const wrap = Array.from({length: 37}, (_, i) => {
            const t = TAU * i / 36;
            const [x, y, z] = sashPoint([1.273, .158, .115, .02], t);
            const ridge = .0028 * sin(15 * t + phase);
            return [[x + ridge * sin(t), y + .0029 * cos(15 * t + phase), z + ridge * cos(t)], .0028];
        });
        tube(wrap, 4, cordColors[strand], null, false, () => [1, 2, .61]);
    }
    joint(2);
    const knot = [.047, 1.274, .148];
    ball(knot, [.019, .025, .016], cordColors[0], 10, 5);
    for (const side of [-1, 1]) {
        const end = [.059 + side * .024, 1.083 + side * .017, .154 + side * .012];
        tube([
            [at(knot, [1, 0, 0], side * .013), .011, .005],
            [[.055 + side * .018, 1.217, .161], .014, .006],
            [[.06 + side * .021, 1.14, .161], .014, .005],
            [end, .013, .004],
        ], 9, WHITE, ([p], t) => [245 + side * 6 + 4 * sin(t), 320 + unit((1.27 - p[1]) / .19) * 70],
        true, ([p]) => [1, 2, fade((p[1] - 1.11) / .17)]);
    }

    // Every cloth ring uses the same angular skin sectors. Adjacent layers
    // keep the same weight at a given angle so they swing without shearing.
    function skirtSkin([progress], t) {
        if (progress === 0) return 1;
        const angle = ((t / TAU * 8) % 8 + 8) % 8;
        const sector = floor(angle);
        return [16 + sector, 16 + (sector + 1) % 8, angle - sector];
    }
    const panels = [
        // Top, mean hem, hem width/depth, twist, folds phase, atlas hem and palette.
        [1.194, .359, .268, .247, -.08, .3, 644, [.74, .66, .62]],
        [1.19, .512, .288, .244, .093, 1.4, 606, [.88, .81, .77]],
        [1.205, .653, .279, .217, -.104, 3.2, 545, [.94, .88, .83]],
        [1.204, .8, .26, .172, .14, 4.7, 488, WHITE],
    ];
    for (const [top, hem, width, depth, twist, phase, atlasHem, tint] of panels) {
        const segments = 56;
        const skirtRows = [0, .11, .26, .45, .64, .82, .94, 1, 1.007].map(p => [p]);
        function panelPoint([row], t) {
            const p = min(row, 1);
            const a = t + twist * p;
            const s = sin(a);
            const c = cos(a);
            const bell = p ** .78;
            const pleat = sin(15 * a + phase) * .012 + sin(10 * a - phase * .7) * .008;
            const fold = (pleat + .005 * sin(26 * a + 8 * p + phase)) * sin(PI * (p * .83 + .05));
            // Give the upper thigh its own room underneath the sash,
            // including the inward-facing troughs of the pleats.
            const hip = fade((1.11 - lerp(top, hem, p)) / .135);
            const widthAt = lerp(.146, width, bell) + fold + hip * (1 - p) * .052;
            const depthAt = lerp(.1, depth, bell) + fold + hip * (1 - p) * .028;
            const triangular = 2 / PI * Math.asin(sin(7 * a + phase));
            const fray = .013 * sin(23 * a - phase) + .006 * sin(27 * a + phase);
            const diagonals = .107 * sin(3 * a + phase) + .045 * sin(5 * a - phase) + .044 * triangular;
            const split = .067 * pow(max(0, c), 1.4) * max(0, sin(4 * a + phase));
            const curl = row > 1 ? .0055 : 0;
            return [
                s * (widthAt - curl) + .014 * p * sin(2 * a + phase),
                lerp(top, hem, p) + (diagonals + split) * p ** 2 + fray * p ** 10 + curl,
                .011 + c * (depthAt - curl) + .057 * p * max(0, c) - .016 * p * min(0, c),
            ];
        }
        function dressSkin(row, t) {
            const p = min(1, row[0]);
            return lerp(top, hem, p) > 1.123 ? 1 : skirtSkin(row, t + twist * p);
        }
        loft(skirtRows, segments, panelPoint, ([p], t) => {
            const brightness = (1 - .075 * (1 - cos(15 * t + phase))) * (p > 1 ? .71 : 1);
            return tint.map(c => c * brightness);
        }, ([row], t, side) => {
            const p = min(1, row);
            return [
                side === 1 ? 232 + sin(t + twist * p) * lerp(41, 106, p ** .7) :
                    1548 - sin(t + twist * p) * lerp(41, 105, p ** .7),
                lerp(356, atlasHem, p) - 13 * p ** 2 * sin(5 * t + phase),
            ];
        }, SIDES, false, dressSkin);

        // Thicker torn tabs echo the irregular reference hem. They are part of
        // the same fabric and inherit both of its adjacent spring weights.
        for (let i = 0; i < 10; i++) {
            const t = TAU * i / 10 + phase * .27;
            const a = panelPoint([.987], t);
            const b = add(panelPoint([1], t + .008), [.003 * sin(t), -.016 - .041 * (.5 + .5 * sin(11 * i + phase)), .003 * cos(t)]);
            tube([[a, .0054, .0012], [mix(a, b, .59), .0037, .001], [b, .0007, .0005]], 5, mul(tint, .57), null,
                false, () => dressSkin([1], t));
        }
    }

    function centipede(curve, count, size, node, phase = 0) {
        joint(node);
        const shells = [[.083, .076, .081], [.118, .1, .099], [.153, .133, .116]];
        const p = t => curve(t);
        function feeler(origin, forward, sideways, outward, s, length, antenna = false) {
            const root = at(origin, sideways, s * length * .19);
            const bend = at(root, sideways, s * length * .47, outward, length * .28, forward, length * (antenna ? .56 : -.16));
            const tip = at(root, sideways, s * length * .66, outward, length * .05, forward, length * (antenna ? .96 : -.58));
            tube([[root, length * .075], [bend, length * .056], [tip, .00045]],
                4, ([q]) => q === root ? BRONZE : AMBER);
        }
        for (let i = 0; i < count; i++) {
            const progress = i / count;
            const t = (i + .5) / count;
            const center = p(t);
            const forward = norm(sub(p(min(1, t + .015)), p(max(0, t - .015))));
            const frontDir = curve.outward(t);
            const sideways = norm(cross(frontDir, forward));
            const outward = norm(cross(forward, sideways));
            const radius = size * (1 - .6 * progress ** 3) * (1 + .07 * sin(i * 2.4 + phase));
            const rings = [
                [p((i + .05) / count), .64], [p((i + .48) / count), 1.06],
                [p((i + 1.06) / count), .61],
            ];
            loft(rings, 7, ([point, w], a) => at(point, sideways, radius * sin(a) * w, outward, radius * cos(a) * w * .69),
                ([, w], a) => {
                    const base = shells[(i + 1) % shells.length];
                    return mul(base, (.58 + .53 * w) * (.63 + .6 * max(0, cos(a)) ** 3));
                }, null, [0, 1], false);
            const scale = size * (2.43 + .29 * sin(i * 1.33 + phase)) * (1 - .44 * progress ** 2);
            for (const s of [-1, 1]) feeler(center, forward, sideways, outward, s, scale);
            if (i === 0) {
                ball(at(center, forward, -radius * .45), [radius * .92, radius * .66, radius * .92], IRON, 9, 5,
                    [sideways, outward, forward]);
                for (const s of [-1, 1]) feeler(center, mul(forward, -1), sideways, outward, s, size * 2.45, true);
            }
        }
    }

    function coil(a, b, from, to, start, turns, radius, depthScale = .9) {
        const down = norm(sub(b, a));
        const [u, v] = axes(down);
        const angle = t => start + turns * TAU * t;
        const path = t => at(mix(a, b, lerp(from, to, t)), u, radius(t) * sin(angle(t)),
            v, radius(t) * cos(angle(t)) * depthScale);
        path.outward = t => at([0, 0, 0], u, sin(angle(t)), v, cos(angle(t)));
        return path;
    }

    for (const side of [-1, 1]) {
        const leg = side < 0 ? 4 : 10;
        const arm = leg + 3;
        const [hip, knee, ankle, shoulder, elbow, hand] = bones.slice(leg, leg + 6);
        joint(leg);
        const thigh = [
            [mix(hip, knee, -.09), .078, .089, 588], [mix(hip, knee, .18), .085, .094, 603],
            [mix(hip, knee, .49), .073, .081, 623], [mix(hip, knee, .77), .063, .065, 644],
            [mix(hip, knee, .93), .054, .051, 657], [knee, .052, .05, 667],
            [mix(knee, ankle, .09), .051, .053, 685], [mix(knee, ankle, .23), .059, .055, 705],
            [mix(knee, ankle, .41), .058, .053, 732], [mix(knee, ankle, .59), .048, .045, 765],
            [mix(knee, ankle, .82), .036, .037, 787], [mix(knee, ankle, .97), .035, .036, 814],
            [mix(knee, ankle, 1.09), .035, .036, 833],
        ];
        tube(thigh, 20, WHITE, ([, w, , v], t, sector) => [
            sector === 1 ? 224 + side * lerp(65, 72, unit((v - 667) / 160)) + sin(t) * (6 + w * 112) :
                1543 - side * 68 - sin(t) * (8 + w * 112),
            v,
        ], false, ([, , , v]) => v < 705 ? [leg, leg + 1, fade((v - 637) / 58)] :
            [leg + 1, leg + 2, fade((v - 798) / 35)], SIDES);

        joint(leg + 2);
        const foot = [
            [.043, .033, .035, .003, 821], [.019, .037, .04, .006, 835],
            [-.017, .042, .052, .019, 846], [-.053, .049, .078, .042, 857],
            [-.087, .056, .103, .054, 863], [-.109, .055, .103, .056, 867],
            [-.121, .051, .098, .053, 868],
        ];
        loft(foot, 20, ([y, w, d, z], t) => add(ankle, [w * sin(t) + side * z * .18, y, z + d * cos(t)]),
            WHITE, ([, , , , v], t, sector) => [
                sector === 1 ? (side < 0 ? 154 : 291) + 15 * sin(t) : 1099 - 22 * max(0, cos(t)), v,
            ], SIDES, 'end', ([dy]) => [leg + 1, leg + 2, fade((.044 - dy) / .07)]);
        for (let i = 0; i < 5; i++) {
            const radius = .0156 - .00168 * i;
            const z = .17 - .0083 * i - .0012 * i * i;
            const x = side * (-.027 + i * .023);
            const origin = add(ankle, [x, -.119 + radius * .9, z]);
            loft([.045, .44, .87, 1.46, 2.04, 2.65, 3.1], 9, (a, t) => add(origin,
                [radius * sin(a) * sin(t), radius * .91 * cos(a), radius * (1.55 - .08 * i) * sin(a) * cos(t)]),
            WHITE, (a, t) => [(side < 0 ? 146 : 279) + i * 5 + 2.8 * sin(t), 862 + 10 * a / PI], [0, 1], false);
        }

        centipede(coil(knee, ankle, .07, .85, side * .89, side * 1.99,
            t => .059 + .015 * sin(PI * t) - .014 * fade((t - .47) / .53)), 18, .0136, leg + 1, side);
        joint(arm);
        const upper = [
            [mix(shoulder, elbow, -.076), .03, .04, 232], [mix(shoulder, elbow, .04), .053, .061, 246],
            [mix(shoulder, elbow, .2), .052, .051, 258], [mix(shoulder, elbow, .39), .046, .044, 269],
            [mix(shoulder, elbow, .58), .043, .043, 280], [mix(shoulder, elbow, .79), .039, .039, 296],
            [mix(shoulder, elbow, .96), .036, .037, 308], [elbow, .037, .038, 311],
            [mix(elbow, hand, .075), .037, .038, 316],
        ];
        const bareUV = ([, w, , v], t) => [lerp(150, 128, unit((v - 240) / 91)) + sin(t) * (5 + w * 112), v];
        tube(upper, 18, WHITE, bareUV, true, ([, , , v]) => [arm, arm + 1, fade((v - 294) / 23)]);

        // The yoke spans the clavicle and follows the shoulder glide. Its
        // rounded seam hides the sleeve opening even during a high guard.
        const mantle = [
            [.097,1.56,.034,.038,.06,0],[.138,1.551,.032,.054,.084,.085],
            [.177,1.538,.038,.065,.09,.3],[.213,1.524,.04,.074,.086,.66],
            [.247,1.504,.056,.066,.079,.88],[.274,1.48,.068,.04,.05,.97],
            [.28,1.47,.07,.009,.014,1],
        ].map(([x,y,z,w,d,k])=>[[x*side,y,z],w,d,k]);
        tube(mantle,24,WHITE,([pt,w,d,k],t,sector)=>{
            const span=26+43*k;
            return sector===1 ? [266+side*(115+75*k),896+452+side*sin(t)*w*472+15*k] :
                [1548-side*span,226+side*sin(t)*w*235+13*k];
        },false,([pt,w,d,k])=>[2,arm,k],SIDES);
        const down = norm(sub(elbow, shoulder));
        const [across, forward] = axes(down);
        for (const [offset, length, radius, phase, vy] of (side < 0 ?
            [[-.12, .46, .073, .3, 229], [-.11, .64, .069, 1.75, 247]] :
            [[-.125, .83, .082, .9, 294], [-.02, 1.04, .076, 2.2, 340], [.28, 1.14, .067, 4.9, 359]])) {
            const rows = [0, .04, .09, .18, .35, .59, .82, 1, 1.012];
            loft(rows, 24, (p, t) => {
                const end = .122 * sin(3 * t + phase) + .056 * sin(5 * t + phase * 2) + .027 * sin(13 * t);
                const center = mix(shoulder, elbow, lerp(offset, length, min(p, 1)) + end * p ** 4);
                const w = radius * (.72 + .28 * sin(PI * p * .75)) * (.03 + .97 * fade(p / .16) ** .34) + p * (.006 * sin(7 * t + phase) + .003 * cos(9 * t));
                return at(center, across, (w - (p > 1 ? .004 : 0)) * sin(t), forward, w * (1.05 - .045 * p) * cos(t));
            }, p => p > 1 ? [.63, .55, .49] : WHITE, (p, t, sector) => {
                const v = lerp(223 + 18 * offset, vy + 7, min(p, 1));
                const u = side < 0 ? lerp(165, 149, min(p, 1)) : lerp(290, 319, min(p, 1));
                return sector === 1 ? [u + sin(t) * lerp(6, 11, p), v] : [1547 - (u - 232)*.91 - 8 * sin(t), v];
            }, SIDES, false, p => [arm, arm + 1, fade((lerp(offset, length, p) - .82) / .29)]);
        }

        const forearm = [
            [mix(elbow, hand, -.077), .037, .038, 313], [elbow, .038, .039, 322],
            [mix(elbow, hand, .17), .043, .043, 343], [mix(elbow, hand, .32), .039, .038, 367],
            [mix(elbow, hand, .51), .033, .034, 393], [mix(elbow, hand, .7), .027, .028, 419],
            [mix(elbow, hand, .86), .024, .026, 440], [mix(elbow, hand, .98), .025, .027, 448],
        ];
        joint(arm + 1);
        if (side < 0) {
            tube(forearm, 18, WHITE, ([, w, , v], t) =>
                [lerp(113, 51, unit((v - 313) / 133)) + sin(t) * (5 + w * 122), v], false,
            ([, , , v]) => [arm + 1, arm + 2, fade((v - 425) / 23)]);
            centipede(coil(shoulder, elbow, .09, .99, .71, 1.18,
                t => lerp(.077, .046, t) + .009 * sin(PI * t)), 15, .0146, arm);
            centipede(coil(elbow, hand, .06, .83, -1.55, -1.01,
                t => lerp(.049, .03, t) + .006 * sin(PI * t)), 11, .0125, arm + 1, 1.2);
        } else {
            const down = norm(sub(hand, elbow));
            const [right, front] = axes(down);
            // End the rigid cuff behind the fist. The padded heel overlaps
            // the articulated wrist without pulling the ring into the hilt.
            const shell = forearm.slice(0, -1).map(([p, w, d, v]) => [p, w + .006, d + .006, v + 18]);
            shell.push([mix(elbow, hand, .903), .027, .028, 466]);
            tube(shell, 20, WHITE, ([, w, , v], t) =>
                [lerp(339, 392, unit((v - 331) / 120)) + sin(t) * (5 + w * 120), v],
            true);
            for (const [t, r, h] of [[.084, .048, .008], [.34, .046, .004], [.73, .033, .004], [.83, .035, .006]]) {
                const p = mix(elbow, hand, t);
                loft([[h, .88, BLACK], [h * .63, 1, BRONZE], [0, 1.023, IRON], [-h * .62, 1, BRONZE], [-h, .89, BLACK]], 18,
                    ([hh, w], a) => at(p, down, -hh, right, w * r * sin(a), front, w * r * cos(a)), row => row[2],
                    null, [0, 1], false);
            }
            for (const s of [-1, 1]) {
                const start = at(mix(elbow, hand, .19), right, s * .03, front, .032);
                const end = at(mix(elbow, hand, .75), right, s * .018, front, .029);
                rod(start, end, .0028, .0016, BRONZE, 6, false);
            }
        }

        joint(arm + 2);
        const gripAxis = norm(sub(bones[15], bones[9]));
        const [palmRight, palmFront] = axes(gripAxis);
        const grip = (h, width, depth) => at(hand, gripAxis, h, palmRight, -side * width, palmFront, depth);
        // Three shared hinges fan the unarmed fingers open. The
        // thumb uncurls in opposition. Bind shape still grips a second hilt.
        const first = bones.length;
        if (side < 0) {
            extra('Knuckles', arm + 2, grip(0, .016, -.048));
            extra('Fingers', first, grip(0, .035, .009));
            extra('Tips', first + 1, grip(0, .019, .026));
            extra('Thumb', arm + 2, grip(.04, -.019, -.036));
        }
        const palm = [[-.046, .027, .016], [-.032, .041, .023], [-.01, .043, .023],
            [.02, .041, .022], [.046, .032, .019], [.055, .024, .014]];
        const handUV = side < 0 ? [47, 469] : [401, 469];
        loft(palm, 14, ([h, w, d], t) => grip(h, -side * w * sin(t), -.038 + d * cos(t)), WHITE,
            ([h], t) => side < 0 ? [54 + 4 * sin(t), 451 + 134 * h] : [handUV[0] + 8 * sin(t), handUV[1] + 215 * h], [0, 1], true);
        if (side > 0) {
            ball(grip(-.011, -.019, -.032), [.036, .034, .033], IRON, 12, 8);
        }
        for (let i = 0; i < 4; i++) {
            const h = (i - 1.5) * .022;
            const r = .0123 - .0007 * abs(i - 1);
            const root = grip(h, .016, -.048);
            // Clench around the oval wrap. The outer two fingers sit
            // slightly lower than the index and middle fingers.
            const curl = .002 * (3 - i);
            const tip = side < 0 ? [.012, .021, .024, .019][i] : .021;
            const rows = [[root, r * 1.32], [grip(h - curl, .035, -.021), r * 1.18],
                [grip(h - curl, .035, .009), r], [grip(h + .002, .019, .026), r * .92],
                [grip(h + .002, -.005, .029), r * .84], [grip(h, -tip, .019), r * .56]];
            tube(rows, 9, side < 0 ? SKIN : IRON, side < 0 ? ([p], t) =>
                [51 + i * 2 + 1.7 * sin(t), 451 + 11 * unit(dot(sub(p, root), palmFront) / .09)] : null, 'end',
                side > 0 ? null : row => {
                    const j = rows.indexOf(row);
                    if (j === 0) return arm + 2;
                    if (j === 1) return first;
                    if (j === 2) return [first, first + 1, .5];
                    return [first + 1, first + 2, j === 3 ? .5 : 1];
                });
            if (side > 0) {
                ball(rows[1][0], [r * 1.02, r * .96, r * 1.02], BRONZE, 7, 4);
                ball(rows[3][0], [r * .94, r * .83, r * .9], BLACK, 7, 4);
            }
        }
        tube([
            [grip(.04, -.019, -.036), .019], [grip(.042, -.036, -.011), .017],
            [grip(.036, -.036, .015), .015], [grip(.021, -.021, .036), .013],
            [grip(.014, -.004, .043), .009],
        ], 9, side < 0 ? SKIN : IRON, side < 0 ? ([, w], t) => [56 + 2.8 * sin(t), 448 + 640 * w] : null, 'end',
        side > 0 ? null : ([p]) => [arm + 2, first + 3, fade((dot(sub(p, hand), palmFront) + .036) / .034)]);
    }
}
