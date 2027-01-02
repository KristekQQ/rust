// One reusable ruin. Its local colliders are translated with every copy.
export function belfryArcade({ group, box, solid, face, ring }) {
    group('Windward arcade');
    const stone = 'c5c6bf', pale = 'd8d3c4', base = '989d96', bronze = '987b50';
    const column = (x, y, z, top, radius) => {
        box(x, y, z, radius*2.9, .34, radius*2.9, base, true);
        ring(x, y+.28, z, radius*1.35, radius, .42, pale, 8, false);
        ring(x, y+.7, z, radius, radius*.86, top-y-1, stone, 8, false);
        box(x, top-.3, z, radius*2.25, .31, radius*2.25, pale, true);
        solid(x, y+.34, z, radius*1.8, top-y-.64, radius*1.8);
    };
    const deck = (x, top, z, width, depth) => {
        box(x, top-.53, z, width, .53, depth, pale, true);
        box(x, top-.61, z, width+.13, .16, depth+.13, base);
        for (const sign of [-1, 1]) {
            const edge = z+sign*(depth/2+.006);
            face(bronze, [x-width/2+.04,top-.24,edge], [x+width/2-.04,top-.24,edge],
                [x+width/2-.04,top-.17,edge], [x-width/2+.04,top-.17,edge]);
        }
    };
    const vault = (z, spring, halfSpan, rise) => {
        const pen = (i, rim, side) => {
            const a = i*Math.PI/8;
            return [(halfSpan+rim)*Math.cos(a), spring+(rise+rim)*Math.sin(a), z+side*.67];
        };
        for (let i=0; i<8; i++) {
            const a=i+.013, b=i+1-.013;
            for (const side of [-1, 1]) {
                face(i%3===0 ? pale : stone, pen(a,0,side), pen(b,0,side),
                    pen(b,.68,side), pen(a,.68,side));
            }
            face(base, pen(a,0,-1),pen(b,0,-1),pen(b,0,1),pen(a,0,1));
            face(stone, pen(a,.68,1),pen(b,.68,1),pen(b,.68,-1),pen(a,.68,-1));
            for (const j of [a,b]) face(base,pen(j,0,-1),pen(j,0,1),pen(j,.68,1),pen(j,.68,-1));
            const p=pen(a,0,0), q=pen(b,0,0), mid=pen((a+b)/2,.68,0);
            const bottom=Math.min(p[1],q[1]);
            solid((p[0]+q[0])/2,bottom,z,Math.abs(p[0]-q[0])+.45,Math.max(mid[1],p[1],q[1])-bottom,1.34);
        }
    };
    // Two open aisles, a staggered climb, and a broken lookout over the upper roof.
    for (const side of [-1, 1]) {
        column(side*4.85,0,3.8,5.1,.71);
        column(side*4.85,0,-3.8,7.3,.77);
        column(side*4.85,9,3.8,13.43,.57);
        column(side*4.85,12,-3.8,17.48,.61);
        column(side*3.35,18,-3.8,21.52,.51);
    }
    vault(3.8,5.02,4.85,2.82);
    vault(-3.8,7.22,4.85,3.65);
    deck(0,9,3.8,11.8,3.85);
    deck(0,12,-3.8,12.4,4.3);
    deck(0,14,3.8,11.4,3.6);
    deck(0,18,-3.8,11.9,4.1);
    deck(0,22,-3.8,8.5,3.15);
    column(-3.35,22,-3.8,25.49,.47);
    deck(-3.35,26,-3.8,2.75,2.65);
    box(6.7,0,3.8,2.15,1.85,2.4,base,true);
    box(6.18,1.82,3.8,2.3,1.73,2.15,stone,true);
    box(5.72,3.52,3.8,1.85,1.25,1.87,pale,true);
}

// Terraces of a ruined acropolis above the cloud shelf.
export function belfry({ group, box, solid, shapes, face, beam, ring, rand }, arcadeShapes, city) {
    const limestone = 'c5c6bf', chalk = 'ddd9ca', pale = 'd2cec0';
    const masonry = 'a4a8a2', seam = '858f86', shadow = '646d65';
    const bronze = '8e7950', gilt = 'baa06a', patina = '506760';
    const cloth = '63817e', clothFold = '445f61';
    const tau = Math.PI * 2;
    const anchors = [];
    const marks = [];

    function terrace(x, y, z, width, depth, height = 13, pavingScale = 1) {
        box(x, y-height, z, width-.68, height-.72, depth-.68, masonry, true);
        // Long recessed plinth faces and oxidised bronze trim below the deck.
        for(const s of [-1,1]){
            for(const q of [-1,1]){
                box(x+s*(width/2-.38),y-height,z+q*(depth/2-.38),.34,height-.72,.34,seam);
                box(x+s*(width/2-.38),y-1.6,z+q*(depth/2-.38),.49,.78,.49,limestone);
            }
            box(x,y-1.82,z+s*(depth/2-.32),width-.67,.13,.09,bronze);
            box(x+s*(width/2-.32),y-1.82,z,.09,.13,depth-.67,bronze);
        }
        box(x, y-.72, z, width+.24, .26, depth+.24, seam, true);
        box(x, y-.46, z, width, .46, depth, limestone, true);
        box(x, y-.43, z, width+.035, .066, depth+.035, pale);
        box(x, y-.24, z, width+.04, .053, depth+.04, bronze);
        for (const sign of [-1, 1]) {
            for (let u = -width/2+1; u < width/2-.6; u += 1.68) {
                const front = z+sign*(depth/2+.13);
                face(chalk, [x+u-.22,y-.69,front], [x+u+.22,y-.69,front],
                    [x+u+.22,y-.52,front], [x+u-.22,y-.52,front]);
            }
            for (let u = -depth/2+1; u < depth/2-.6; u += 1.68) {
                const side = x+sign*(width/2+.13);
                face(chalk, [side,y-.69,z+u+.22], [side,y-.69,z+u-.22],
                    [side,y-.52,z+u-.22], [side,y-.52,z+u+.22]);
            }
        }
        const rows = Math.ceil(depth/(1.3*pavingScale));
        const cols = Math.ceil(width/(1.55*pavingScale));
        const joint = (left, right, back, front) => {
            const h = y+.005;
            face(seam, [left,h,front], [right,h,front], [right,h,back], [left,h,back]);
        };
        for (let row = 0; row < rows; row++) {
            const back = z-depth/2 + row*depth/rows;
            if (row) joint(x-width/2+.035, x+width/2-.035, back-.013, back+.013);
            for (let col = 1; col < cols; col++) {
                const px = x-width/2+(col-(row%2)*.48)*width/cols;
                joint(px-.012, px+.012, back+.013, back+depth/rows-.013);
            }
        }
    }

    function column(x, z, base, top, radius, { broken = false, grapple = false, detail = false } = {}) {
        const spring = base+.64;
        const shoulder = top-(broken ? .35 : .7);
        const width = radius*2;
        box(x, base, z, width*1.41, .26, width*1.41, masonry, detail);
        box(x, base+.26, z, width*1.3, .17, width*1.3, pale, detail);
        ring(x, base+.43, z, radius*1.23, radius*1.04, .25, chalk, 12, false);
        solid(x, base, z, width*(detail ? 1.01 : 1.3), .68, width*(detail ? 1.01 : 1.3));
        const steps = detail ? 32 : 16;
        const section = (i, t, fracture) => {
            const a = i*tau/steps;
            const flute = [1, .95, .918, .955][i%4];
            const r = radius*flute*(1-.23*t+.065*Math.sin(Math.PI*t));
            return [x+r*Math.sin(a), spring+(shoulder-spring)*t+fracture, z+r*Math.cos(a)];
        };
        const weather = i => broken ? .31*Math.sin(i*1.13) : 0;
        const joints = detail ? [.27, .53, .78] : [.53];
        const intervals = [0, ...joints.flatMap(t => [t-.002, t+.002]), 1];
        // Fluting is cut into the shaft. Thin horizontal mortar bands cross the flutes.
        for (let j = 0; j < intervals.length-1; j++) {
            const low = intervals[j], high = intervals[j+1];
            for (let i = 0; i < steps; i++) {
                const k = i+1;
                const c = j%2 === 1 ? seam : [chalk, pale, limestone, pale][i%4];
                face(c, section(i, low, 0), section(k, low, 0),
                    section(k, high, high === 1 ? weather(k%steps) : 0),
                    section(i, high, high === 1 ? weather(i) : 0));
            }
        }
        // Tangent planes follow the convex taper rather than a narrow box.
        // Match the broad stone surface and ignore centimetre-scale fluting.
        const planes = [{x:0,y:-1,z:0,d:-spring}, {x:0,y:1,z:0,d:shoulder+.02}];
        for (let k=0;k<8;k++) {
            const nx=Math.cos(k*tau/8), nz=Math.sin(k*tau/8);
            for (const t of [.18,.75]) {
                const radiusHere=radius*(.94-.23*t+.065*Math.sin(Math.PI*t));
                const slope=radius*(.23-.065*Math.PI*Math.cos(t*Math.PI))/(shoulder-spring);
                planes.push({x:nx,y:slope,z:nz,d:nx*x+nz*z+slope*(spring+t*(shoulder-spring))+radiusHere});
            }
        }
        shapes.push({bounds:{minX:x-radius,maxX:x+radius,minY:spring,maxY:shoulder+.02,minZ:z-radius,maxZ:z+radius},planes});
        if (broken) {
            for (let i = 0; i < steps; i++) {
                face(i%5 ? masonry : chalk, [x, shoulder-.23, z],
                    section(i, 1, weather(i)), section(i+1, 1, weather((i+1)%steps)));
            }
        } else {
            ring(x, shoulder, z, radius*.77, radius*.97, .43, pale, 12, false);
            // Close the gap between the shaft and cap with the same tapered 12-gon.
            const collar = [{x:0,y:-1,z:0,d:-shoulder}, {x:0,y:1,z:0,d:shoulder+.43}];
            const inset = Math.cos(tau/24), slope = -.20*radius*inset/.43;
            for (let k=0; k<12; k++) {
                const a=(k+.5)*tau/12, nx=Math.cos(a), nz=Math.sin(a);
                collar.push({x:nx,y:slope,z:nz,d:nx*x+nz*z+slope*shoulder+radius*.77*inset});
            }
            const r=radius*.97;
            shapes.push({bounds:{minX:x-r,maxX:x+r,minY:shoulder,maxY:shoulder+.43,minZ:z-r,maxZ:z+r}, planes:collar});
            ring(x, shoulder+.11, z, radius*.84, radius*.89, .125, bronze, 12, false);
            box(x, top-.27, z, width*1.08, .27, width*1.08, chalk, true);
            box(x, top-.20, z, width*1.105, .078, width*1.105, gilt);
            if (detail) {
                for (const s of [-1, 1]) {
                    for (const t of [-1, 0, 1]) {
                        box(x+t*radius*.55, top-.60, z+s*radius*.75, .12, .29, .12, gilt);
                    }
                }
            }
        }
        if (grapple) {
            const width = radius*1.12;
            const front = z+radius*1.01;
            mount(x, top-1.6, front, width*.37, width, 1.48, z+radius*.2);
        }
    }

    function mount(x, y, z, radius, width, height, back) {
        box(x, y-height/2, (back+z)/2, width, height, z-back, masonry, true);
        box(x, y-height/2+.07, z-.036, width+.12, height-.14, .06, bronze);
        box(x, y-height/2+.125, z-.018, width-.13, height-.25, .048, patina);
        anchors.push([x, y, z]);
        marks.push([x, y, z+.032, radius]);
    }

    function clothDrop(x, y, z, width, height) {
        const at = (u, t) => [
            x+width*(u-.5)+.19*t*t, y-height*t, z+.12*Math.cos(7*Math.PI*u+.7*t)*(1+t*.3),
        ];
        for (let i = 0; i < 12; i++) {
            const l = i/12, r = (i+1)/12;
            const hem = u => .8+.19*(1-Math.abs(2*u-1))+.025*Math.cos(u*43);
            const c = i===0 || i===11 ? bronze : i%2 ? cloth : clothFold;
            for (const [low, hL, hR] of [[0, .66, .66], [.66, hem(l), hem(r)]]) {
                face(c, at(l, low), at(l, hL), at(r, hR), at(r, low));
            }
        }
        beam([x-width*.62, y, z], [x+width*.62, y, z], .064, bronze, 8);
    }

    function arch(x, y, z, span, rise, depth, from = 0, to = 18, alongZ = false, collision = false) {
        const r = span*.5;
        const pen = (i, edge, side) => {
            const theta = Math.PI*i/18;
            const u = (r+edge)*Math.cos(theta), v = (rise+edge)*Math.sin(theta);
            return alongZ ? [x+side, y+v, z-u] : [x+u, y+v, z+side];
        };
        for (let i = from; i < to; i++) {
            const a = i+.018, b = i+1-.018;
            const depth2 = depth*(i === 8 || i === 9 ? .55 : .5);
            const stone = [limestone, pale, masonry, chalk][i%4];
            for (const s of [-1, 1]) {
                const f = depth2*s;
                const quad = [pen(a, 0, f), pen(b, 0, f), pen(b, .8, f), pen(a, .8, f)];
                face(stone, ...(s>0 ? quad.reverse() : quad));
                face(i%3 ? bronze : gilt, pen(a, .18, f+.006*s), pen(b, .18, f+.006*s),
                    pen(b, .238, f+.006*s), pen(a, .238, f+.006*s));
            }
            face(seam, pen(a, 0, depth2), pen(b, 0, depth2), pen(b, 0, -depth2), pen(a, 0, -depth2));
            face(stone, pen(a, .8, -depth2), pen(b, .8, -depth2), pen(b, .8, depth2), pen(a, .8, depth2));
            for (const j of [a, b]) {
                const end = [pen(j, 0, -depth2), pen(j, 0, depth2), pen(j, .8, depth2), pen(j, .8, -depth2)];
                face(masonry, ...(j===a ? end : end.reverse()));
            }
            if (collision && (i-from)%3===0) {
                const end = Math.min(i+3, to);
                const p = pen(i, .34, 0), q = pen(end, .34, 0);
                const crown = pen(Math.min(end, Math.max(i,9)), .34, 0);
                solid((p[0]+q[0])/2, Math.min(p[1],q[1])-.35, (p[2]+q[2])/2,
                    alongZ ? depth : Math.abs(p[0]-q[0])+.38, crown[1]-Math.min(p[1],q[1])+.7,
                    alongZ ? Math.abs(p[2]-q[2])+.38 : depth);
            }
        }
    }

    group('Processional launch');
    terrace(0, 5, 28, 10, 8);
    terrace(0, 5.35, 38.8, 11.6, 12);
    for (const s of [-1, 1]) {
        for (const z of [29.5, 31.25]) {
            box(s*4.55, 5, z, .33, .85, .33, pale, true);
            box(s*4.55, 5.85, z, .46, .22, .46, bronze, true);
            ring(s*4.55, 6.07, z, .18, .27, .13, patina, 8);
        }
        box(s*4.55, 5.65, 30.375, .23, .15, 1.75, masonry, true);
        column(s*4.1, 42.6, 5.35, 14.2, .84, { detail: true });
        clothDrop(s*4.1, 13.25, 41.46, 1.05, 2.95);
    }
    arch(0, 14.2, 42.6, 8.2, 4.1, 1.46, 0, 18, false, true);

    if (city) {
        const layout = city({terrace,waystone,clothDrop,mount,column,arch,grove});
        rosettes();
        return {...layout,swingTargets:anchors,arcades:[]};
    }
    const court = [-37, -71, 37, 8.5];
    // One uninterrupted collision slab includes the warden's body clearance.
    const districts = [
        ['Sun dial court', -41.5, 41.5, -75, 13.35, 2.95],
        ['Sanctuary approach', -22, 22, -99, -75, 2.75],
        ['North wind road', -58, 58, -106, -99, 2.75],
    ];
    for (const [sign, side] of [[-1,'West'],[1,'East']]) {
        const district = (name, inner, outer, front, back, step) => {
            districts.push([side+' '+name,Math.min(sign*inner,sign*outer),Math.max(sign*inner,sign*outer),front,back,step]);
        };
        district('piazza road',41.5,58,-53,-45,2.75);
        for (const [name, front, back] of [['harbour',-137,-47],['market',-47,43],['outer ward',43,151]]) {
            district(name,58,140,front,back,3.8);
        }
    }

    // Adjacent patches meet at the same floor height. Draw their retaining
    // walls only on exposed edges so street joins stay visually seamless.
    for (const district of districts) {
        const [name,left,right,front,back,step] = district;
        group(name);
        solid((left+right)/2,-.68,(front+back)/2,right-left,.68,back-front);
        const surface = (l,r,f,b,y,color) => face(color,[l,y,b],[r,y,b],[r,y,f],[l,y,f]);
        surface(left,right,front,back,-.008,seam);
        const rows=Math.ceil((back-front)/step), columns=Math.ceil((right-left)/(step*1.24));
        const depth=(back-front)/rows, width=(right-left)/columns;
        const stones = [pale,limestone,'b9bdb4','c8c5b7','c3c0ae'];
        for (let row=0; row<rows; row++) {
            const f=front+row*depth, b=f+depth;
            for (let col=0; col<=columns; col++) {
                const start=left+(col-(row%2)*.5)*width;
                const l=Math.max(left,start), r=Math.min(right,start+width);
                if (r-l<.07) continue;
                surface(l+.018,r-.018,f+.018,b-.018,0,stones[(row*7+col*13+row*col)%stones.length]);
            }
        }
        for (const [alongZ, fixed, start, end] of [
            [true,left,front,back],[true,right,front,back],
            [false,front,left,right],[false,back,left,right],
        ]) {
            const joins = districts.filter(other=>other!==district).map(([,l,r,f,b])=>{
                if (alongZ && (fixed===left ? r : l)===fixed) return [f,b];
                if (!alongZ && (fixed===front ? b : f)===fixed) return [l,r];
                return [];
            }).filter(([a,b])=>a<end&&b>start).sort(([a],[b])=>a-b);
            const wall = (a,b) => {
                const sections=Math.ceil((b-a)/6);
                const at = (u,y,inset=0) => {
                    if (alongZ) return [fixed+(fixed===left?inset:-inset),y,u];
                    return [u,y,fixed+(fixed===front?inset:-inset)];
                };
                // Only exposed runs have a retaining wall. Match the sloping
                // outside below the street, leaving every street join open.
                const inward=alongZ ? (fixed===left?1:-1) : (fixed===front?1:-1);
                const normal=(across,y,along,d) => alongZ ? {x:across,y,z:along,d} : {x:along,y,z:across,d};
                const taper=.62/(9-.58);
                const lo=at(a,-9), hi=at(b,-.58,1.);
                shapes.push({
                    bounds:{minX:Math.min(lo[0],hi[0]),maxX:Math.max(lo[0],hi[0]),
                        minY:-9,maxY:-.58,minZ:Math.min(lo[2],hi[2]),maxZ:Math.max(lo[2],hi[2])},
                    planes:[normal(-inward,-taper,0,-inward*fixed+.58*taper),normal(inward,0,0,inward*fixed+1),
                        normal(0,0,-1,-a),normal(0,0,1,b),normal(0,1,0,-.58),normal(0,-1,0,9)]
                });
                for (let i=0; i<sections; i++) {
                    const p=a+i*(b-a)/sections, q=a+(i+1)*(b-a)/sections;
                    face(i%3 ? masonry : shadow,at(p,-9,.62),at(q,-9,.62),at(q,-.58),at(p,-.58));
                    face(bronze,at(p,-.58),at(q,-.58),at(q,-.48),at(p,-.48));
                    face(limestone,at(p,-.48),at(q,-.48),at(q,-.008),at(p,-.008));
                }
            };
            let p=start;
            for (const [a,b] of joins) {
                if (a>p) wall(p,Math.min(a,end));
                p=Math.max(p,b);
            }
            if (p<end) wall(p,end);
        }
    }

    const arcades = [];
    for (const sign of [-1, 1]) {
        for (let row=0; row<16; row++) {
            for (let col=0; col<5; col++) {
                const x=sign*(67+col*16+(row%2===0 ? 1.15 : -1.15)), z=-128+row*18;
                // Open courts frame the theatre, twin bells and major streets.
                if (col<2 && z>=-36 && z<=27) continue;
                if (col===0 && (z===-92 || z===-56)) continue;
                if (col===2 && row%5===3) continue;
                arcades.push([x,0,z]);
                for (const {bounds,planes} of arcadeShapes) {
                    shapes.push({
                        bounds:{minX:bounds.minX+x,maxX:bounds.maxX+x,minY:bounds.minY,maxY:bounds.maxY,
                            minZ:bounds.minZ+z,maxZ:bounds.maxZ+z},
                        planes:planes.map(plane=>({...plane,d:plane.d+plane.x*x+plane.z*z})),
                    });
                }
            }
        }
    }

    group('Bronze sun dial');
    const dial = (i, r, z = -5) => [r*Math.sin(i*tau/64), .022, z+r*Math.cos(i*tau/64)];
    for (const rad of [3.7, 4.05, 6.9]) {
        for (let i=0; i<64; i++) {
            face(i%8===0 ? bronze : seam, dial(i, rad), dial(i+1, rad), dial(i+1, rad-.058), dial(i, rad-.058));
        }
    }
    // Flush bronze bands make the bounds legible from the air.
    const [left, back, right, front] = court;
    for (const z of [back, front]) {
        face(bronze, [left,.012,z+.09], [right,.012,z+.09], [right,.012,z-.09], [left,.012,z-.09]);
    }
    for (const x of [left, right]) {
        face(bronze, [x-.09,.012,front], [x+.09,.012,front], [x+.09,.012,back], [x-.09,.012,back]);
    }

    group('Bronze swing shrines');
    for (const s of [-1, 1]) {
        mount(s*8.25, 15, 14.5, .82, 2.04, 2.35, 13.35);
        column(s*8.25, 13.95, 10.1, 18.2, .4);
        clothDrop(s*8.25, 13.64, 13.91, 1.51, 4.35);
        arch(s*11.625, 18.2, 14.2, 6.75, 4.65, 1.5, s>0 ? 12 : 0, s>0 ? 18 : 6, false, true);
    }

    // Broken segments of a span hang above the warden's full standing height.
    // Leaving the centre open keeps the boss silhouette and the next grip in sight.
    group('Suspended aqueduct crowns');
    for (const [x, y, z] of [[13,33,5], [9,35,-20]]) {
        for (const s of [-1, 1]) {
            waystone(s*x, y, z, y-1.7, 2.8);
            arch(s*(x+3.4), y+1.65, z-1.42, 6.8, 3.8, 1.7, s>0 ? 10 : 0, s>0 ? 18 : 8, false, true);
        }
    }

    for (const s of [-1, 1]) {
        const bank = s<0 ? 'West' : 'East';
        group(bank+' approach terraces');
        terrace(s*6.2, s<0 ? 2.2 : 3.55, 19.5, 4.2, 3.7, 7.7);
        terrace(s*13.8, 5.7, 31.2, 5.6, 7.7, 11.5);
        terrace(s*22, 7.5, 27, 6, 7.3, 11.5);
        column(s*13.8, 31.2, 5.7, 15.2, 1.24, { grapple: true, detail: true });
        column(s*22, 27, 7.5, 17.4, 1.32, { grapple: true });
        terrace(s*35, 6, 28.58, 7.4, 8, 14);
        waystone(s*35, 14, 30, 6);

        group(bank+' stepped wind terraces');
        const levels = s<0 ? [3.4, 11, 19, 8, 15, 23] : [5.5, 14, 24, 12, 20, 27];
        for (const [i, z] of [19, 5, -10, -24, -39, -54].entries()) {
            const x = s*(46.15+(i%2)*.7);
            const y = levels[i];
            const w = i%2 ? 8.4 : 7.8;
            const d = i%2 ? 8.3 : 7.2;
            terrace(x, y, z, w, d, 14+i%3*3, 1.65);
            waystone(x, y+6.6, z+.65, y);
            clothDrop(x+s*1.34, y+6.4, z+.58, .92, 3.45);
            if (i%2===0) {
                column(x+s*2.7,z-1.7,y,y+8.9,.61,{broken:true});
                arch(x+s*2.7,y+8.9,z-1.7,7.1,3.7,1.3,3,9,true,true);
            }
        }
        for (const [i, z] of [-24, -39, -54].entries()) {
            const x = s*56.1, y = 18.4+i*3;
            column(x, z, -12, y, 1.45, { grapple: i!==1 });
            if (i>0) arch(x,y,z+7.5,15,5.65,2.8,i===1?10:0,18,true,true);
            clothDrop(x,y-1.7,z+1.58,1.5,5.35);
        }
    }

    group('Sanctuary side shrines');
    for (const s of [-1, 1]) {
        column(s*16.8, -79, 0, 29.5, 1.7, { grapple: true, detail: true });
        column(s*19, -86, 0, 28.7, 1.67, { grapple: true });
        column(s*13.4, -89.2, 0, 21.4, 1.2, { broken: true });
        clothDrop(s*16.8, 27.5, -77.05, 2, 7.3);
    }
    arch(0, 29.5, -79, 33.6, 10.2, 2.75, 0, 18, false, true);
    arch(0, 28.7, -86, 38, 12.6, 2.4, 0, 5);
    arch(0, 28.7, -86, 38, 12.6, 2.4, 14, 18);

    // Small windswept trees on the outer terraces. Chunky masses catch
    // sunlight at a distance, loose leaf sprays break up the silhouette.
    group('Windward saffron grove');
    function grove(x,y,z,scale,side){
        const p=(a,b,c)=>[x+side*a*scale,y+b*scale,z+c*scale];
        const root=p(0,0,0),fork=p(.42,1.9,0);
        const bark='493f39';
        beam(root,fork,.2*scale,bark,7);
        solid(x+.16*scale*side,y,z,.42*scale,2.1*scale,.42*scale);
        for(let i=0;i<7;i++){
            const angle=i*2.39;
            const r=i===0?.34:.95+rand()*.82;
            const a=.87+r*Math.sin(angle),b=4.7-r*.83+rand()*.63,c=r*Math.cos(angle);
            const elbow=p(.65+a*.42,2.52,c*.57);
            beam(fork,elbow,.093*scale,bark,5);
            beam(elbow,p(a,b,c),.047*scale,bark,4);
            for(let j=0;j<3;j++){
                const w=1.02-j*.18;
                const u=a+(rand()-.5)*1.58,v=b+rand()*.82,f=c+(rand()-.5)*1.5;
                const leaf=k=>{
                    const angle=k*tau/7, radius=w*(1+.22*Math.sin(3*angle+v*7));
                    return p(u+Math.cos(angle)*radius,v+.22*Math.sin(angle*3+u*5),f+Math.sin(angle)*radius);
                };
                const tip=p(u+.31,v+.53*w,f+.08);
                const bottom=p(u-.1,v-.37*w,f);
                for(let k=0;k<7;k++){
                    face(['d6a033','e5bd51','e8ab32','f2cd63'][Math.floor(rand()*4)],leaf(k+1),leaf(k),tip);
                    face(k%2?'98621f':'aa7422',leaf(k),leaf(k+1),bottom);
                }
            }
        }
    }
    for (const s of [-1, 1]) {
        grove(s*14.94,5.7,29.3,1.14,s);
        grove(s*47.75,s<0?3.4:5.5,20.6,1.09,s);
        grove(s*48.82,s<0?11:14,6.45,1.32,s);
        grove(s*47.75,s<0?19:24,-8.5,1.54,s);
        grove(s*48.82,s<0?15:20,-37.4,1.64,s);
    }

    function waystone(x, y, z, base, width = 2.4) {
        const back = z-1.42;
        const top = y+1.85;
        box(x, base, back, width, top-base, 2.6, limestone, true);
        box(x, base, back, width+.48, .55, 2.9, seam, true);
        box(x, top-.48, back, width+.45, .48, 2.93, chalk, true);
        box(x, top-.35, back, width+.5, .15, 2.98, bronze);
        mount(x, y, z, .81, 1.99, 2.19, z-.55);
        const trimBase = Math.max(base, y-3.1);
        for (const sign of [-1, 1]) {
            box(x+sign*(width/2-.16), trimBase, z-.115, .105, y+1.02-trimBase, .036, patina);
        }
        return top;
    }

    group('Southwind flight quay');
    // Keep the launch point at z=88 and place the lip just outside the corridor.
    terrace(0, 9, 88.65, 12, 9, 19, 1.5);
    for (const s of [-1, 1]) {
        box(s*4.85, 9, 89.2, .46, .74, 4.9, limestone, true);
        box(s*4.85, 9.65, 89.2, .51, .11, 4.96, bronze);
    }
    // The inlaid vane points from the unobstructed deck towards the first grips.
    face(gilt, [0,9.012,84.25], [-1.22,9.012,87.6], [1.22,9.012,87.6]);
    face(patina, [-.23,9.012,90.88], [.23,9.012,90.88], [.23,9.012,87.6], [-.23,9.012,87.6]);
    for (const [x, y, z, deck] of [[8,19,74,7], [10,24,57,9], [13,22,41,10]]) {
        for (const s of [-1, 1]) {
            const pierZ = z-1.42;
            terrace(s*(x+1.1), deck, pierZ, 5.2, 6.3, 17, 1.5);
            waystone(s*x, y, z, deck);
            clothDrop(s*(x+1.36), y-1.5, z, .87, 3.8);
        }
    }

    group('Southwind outer stairs');
    for (const s of [-1, 1]) {
        for (const [x, y, z] of [[24,12,65], [35,17,48], [47,16,33]]) {
            terrace(s*x, y, z-1.4, 8.6, 8.3, 19, 2);
            waystone(s*x, y+7, z, y);
            column(s*(x+3.03), z-2.8, y, y+4.4, .94, { broken: true });
        }
    }

    group('West theatre of winds');
    terrace(-67, 13, 1, 30, 22, 24, 3);
    // Three deep tiers face the central islands and leave a continuous landing aisle.
    for (const [x, y, z, w, d, h] of [
        [-74,13,1,16,19,2.2], [-76,15.2,1,12,17,2.2], [-78,17.4,1,8,15,2.2],
    ]) {
        box(x, y, z, w, h, d, masonry, true);
        box(x, y+h-.25, z, w+.04, .25, d+.04, pale, true);
        box(x, y+h-.2, z, w+.08, .08, d+.08, bronze);
    }
    for (const [x, z, base, top] of [[-60,9,13,24], [-61,-8,13,26], [-76,-5,19.6,33], [-69,-23,10,23]]) {
        if (z===-23) terrace(x, base, z, 10, 10, 20, 2);
        column(x, z, base, top, 1.5, { grapple: true });
    }
    column(-76, 7, 19.6, 33, 1.5);
    arch(-76, 33, 1, 12, 8.1, 2.5, 0, 6, true, true);
    arch(-76, 33, 1, 12, 8.1, 2.5, 11, 18, true, true);
    clothDrop(-76, 30, 8.57, 2.45, 7.7);
    grove(-55.8, 13, 4.6, 1.58, -1);

    group('East twin tide bells');
    for (const [x, y, z, top] of [[62,11,14,32], [72,16,-2,40]]) {
        terrace(x, y, z, 19.6, 14.5, 26, 2.5);
        const span = 10.1;
        for (const s of [-1, 1]) {
            const pier = x+s*span/2;
            column(pier, z, y, top, 1.7, { grapple: true });
            clothDrop(pier, top-3.6, z+1.77, 1.3, 5.8);
        }
        arch(x, top, z, span, 5.4, 2.2, 0, 18, false, true);
        // Sacrificial bronze bells hang within the two high open arches.
        box(x, top-.7, z, .44, 6.2, .44, shadow, true);
        ring(x, top-2.7, z, 2.0, 1.52, .48, bronze, 12);
        ring(x, top-2.22, z, 1.52, .87, 2.05, patina, 12);
        ring(x, top-2.76, z, 2.03, 2.0, .13, gilt, 12);
        solid(x, top-2.74, z, 2.88, 2.7, 2.88);
    }

    group('North windbreak and broken crown');
    terrace(0, 16, -91, 29, 14, 24, 2.5);
    terrace(0, 19, -99, 22, 8, 10, 2.5);
    for (const s of [-1, 1]) {
        terrace(s*30, 16, -82, 13, 10, 22, 2.3);
        waystone(s*30, 26, -77.4, 16);
        column(s*12, -91, 16, 34, 2.02, { grapple: true });
        column(s*7.7, -99, 19, 29.5, 1.79, { broken: true });
    }
    arch(0, 34, -91, 24, 12, 3.8, 0, 7, false, true);
    arch(0, 34, -91, 24, 12, 3.8, 11, 18, false, true);
    waystone(0, 26, -95.3, 19, 3.2);

    rosettes();
    function rosettes() {
        group('Engraved bronze grip rosettes', true);
        for (const [x, y, z, r] of marks) {
            const at = (i, k, f = 0) => [x+r*k*Math.cos(i*tau/16), y+r*k*Math.sin(i*tau/16), z+f];
            for (let i = 0; i < 16; i++) {
                face(i%3 ? 'b09664' : 'ead3a2', at(i,.79), at(i,1), at(i+1,1), at(i+1,.79));
                face('202f31', [x,y,z+.016], at(i,.79,.016), at(i+1,.79,.016));
            }
            for (let i = 0; i < 16; i += 2) {
                const tip=at(i,i%4?.44:.75,.034);
                const hub=[x,y,z+.046];
                face('ffdf88', hub, at(i-1,.19,.034), tip);
                face('da9f44', hub, tip, at(i+1,.19,.034));
            }
        }
    }
    return {swingTargets:anchors,arcades,court};
}
