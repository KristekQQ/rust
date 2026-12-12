import landingMasks from './landing-masks.js';

const dialCapacityKg = 165;
const dialCapacity = dialCapacityKg * 1_000;
const origin = [-2.05, -.035, -7.20];
const yaw = -.10;
const dialY = 1.025;
const dialZ = .288;
const panY = 1.755;
const panTilt = .34;
const panZ = -.075;

const base = [.037, .103, .106];
const petrol = [.082, .247, .254];
const enamel = [.135, .331, .332];
const patina = [.29, .166, .078];
const brass = [.66, .39, .142];
const gold = [.94, .68, .313];
const paper = [.96, .847, .622];
const ink = [.054, .081, .070];
const vermilion = [.507, .10, .056];
const brassText = [1, .77, .39];

export function geometry() {
    const positions = [], indices = [], triangleColors = [];
    function loft(rings, colors) {
        const first = positions.length / 3;
        const sides = rings[0].length;
        for (const ring of rings) {
            for (const vertex of ring) positions.push(...vertex);
        }
        function triangle(a, b, c, color) {
            indices.push(first + a, first + b, first + c);
            triangleColors.push(...color);
        }
        const last = (rings.length - 1) * sides;
        for (let i = 1; i < sides - 1; i++) {
            triangle(0, i + 1, i, colors[0]);
            triangle(last, last + i, last + i + 1, colors.at(-1));
        }
        for (let r = 0; r < rings.length - 1; r++) {
            const start = r * sides;
            for (let i = 0; i < sides; i++) {
                const a = start + i, b = start + (i + 1) % sides;
                triangle(a, b, b + sides, colors[r]);
                triangle(a, b + sides, a + sides, colors[r]);
            }
        }
    }
    function lathe(profile, colors, center, vertical = false, sides = 48) {
        const [cx, cy, cz] = center;
        loft(profile.map(([radius, offset]) => Array.from({length: sides}, (_, i) => {
            const angle = 2 * Math.PI * i / sides;
            const x = radius * Math.cos(angle), y = radius * Math.sin(angle);
            return vertical ? [cx + x, cy + offset, cz - y] : [cx + x, cy + y, cz + offset];
        })), colors);
    }
    function plate(outline, back, front, color) {
        loft([back, front].map(z => outline.map(([x, y]) => [x, y, z])), [color]);
    }
    function bevelRect(x, y, width, height, bevel, back, front, color) {
        plate(chamferedRect(width / 2, height / 2, bevel).map(([a, b]) => [x + a, y + b]), back, front, color);
    }
    function mesh(scene) {
        return scene.createMesh({positions, indices, triangleColors});
    }
    return {loft, lathe, plate, bevelRect, mesh};
}

function chamferedRect(x, y, b) {
    return [[-x + b, -y], [x - b, -y], [x, -y + b], [x, y - b],
        [x - b, y], [-x + b, y], [-x, y - b], [-x, -y + b]];
}

const millClockCenter = [-1.40, 3.87, -19.74];
export const clockCountdownFace = {
    position:[millClockCenter[0],millClockCenter[1]-.178,millClockCenter[2]+.108],
    size:.38, maxWidth:.34, thickness:.12,
};
export const signalMint = [.22,1,.84], signalGreen = [.57,1,.26];

// A three-drum clock hanging from a fixed spindle in front of the turning sails.
export function createMillClock(scene) {
    const center = millClockCenter;
    const g = geometry();
    const columns = [-.52, .12, .55];
    g.lathe([[.09,-.31],[.09,-.02],[.13,.00],[.13,.034]], [patina,brass,brass],
        [0,.58,0], false, 16);
    g.bevelRect(0,.40,.12,.43,.018,-.015,.026,patina);
    g.lathe([[.055,.034],[.055,.044]], [gold], [0,.58,0], false, 12);
    g.bevelRect(0, 0, 1.73, .63, .065, -.05, .06, base);
    g.bevelRect(0, 0, 1.69, .59, .055, .06, .074, brass);
    g.bevelRect(0, 0, 1.63, .53, .045, .074, .089, base);
    for (const x of columns)
        g.bevelRect(x, 0, .405, .46, .027, .089, .10, [.075,.105,.094]);
    const separator = geometry(), readyLamps = geometry();
    for (const y of [-.087,.087])
        separator.bevelRect(-.20, y, .056, .056, .008, .089, .102, paper);
    for (const x of [-.22,0,.22])
        readyLamps.lathe([[.046,.10],[.046,.11]], [signalMint], [x,0,0], false, 16);
    for (const x of [-.79,.79])
        g.lathe([[.021,.088],[.021,.105]], [gold], [x,0,0], false, 8);
    const surface = {castsShadow:false, receivesShadow:false};
    g.mesh(scene).setPosition(center).setEmission(.20).setRenderOptions({...surface,isStatic:true});
    const font = scene.builtinFont3D('pixel');
    const colon = separator.mesh(scene).setPosition(center).setEmission(.45).setRenderOptions(surface);
    const lamps = readyLamps.mesh(scene).setPosition([0,-1000,0]).setEmission(.80).setRenderOptions(surface);
    const inkColor = [1,.93,.72], amber = [1,.56,.14];
    const digits = columns.map(x => font.createText('0', {
        position:[center[0]+x,center[1]-.178,center[2]+.108],
        size:.38, maxWidth:.34, align:'center', color:inkColor,
    }).setScale([1,1,.12]).setEmission(.72).setRenderOptions(surface));
    const signal = font.createText('', {
        position:clockCountdownFace.position, size:clockCountdownFace.size,
        maxWidth:.98, align:'center', color:signalMint,
    }).setScale([1,1,clockCountdownFace.thickness]).setEmission(.72).setRenderOptions(surface);
    let previous = '', previousCue, previousColor;
    return (seconds,cue) => {
        const left = Math.max(0, Math.ceil(seconds));
        const running = cue<0;
        const value = running ? String(Math.floor(left/60)) + String(left%60).padStart(2,'0') : '   ';
        const color = left<=10 ? amber : inkColor;
        if (value===previous && cue===previousCue) return;
        if (cue!==previousCue) {
            if (previousCue===undefined || running!==(previousCue<0))
                colon.setPosition(running ? center : [0,-1000,0]);
            lamps.setPosition(cue===4 ? center : [0,-1000,0]);
            signal.setText(cue===0 ? 'GO' : cue>0 && cue<4 ? String(cue) : '', {
                color:cue===0 ? signalGreen : signalMint,
                maxWidth:cue===0 ? .98 : clockCountdownFace.maxWidth,
            });
        }
        digits.forEach((digit,i) => {
            if (value[i]!==previous[i] || color!==previousColor)
                digit.setText(value[i].trim(), {color});
        });
        previous = value;
        previousCue = cue;
        previousColor = color;
    };
}

function body(scene) {
    const g = geometry();
    const foot = [
        [.55, .40, .10, -.012], [.57, .41, .105, .028],
        [.57, .41, .105, .123], [.525, .365, .09, .166],
        [.508, .347, .086, .185], [.508, .347, .086, .212],
        [.468, .31, .092, .247],
    ];
    g.loft(foot.map(([x, z, bevel, y]) => chamferedRect(x, z, bevel)
        .map(([px, pz]) => [px, y, -pz])), [base, petrol, enamel, patina, brass, petrol]);
    g.plate([[-.465, .215], [.465, .215], [.407, .333], [.286, .493],
        [.241, .660], [-.241, .660], [-.286, .493], [-.407, .333]], -.30, .155, petrol);
    g.plate([[-.397, .252], [.397, .252], [.335, .335], [.216, .458],
        [.173, .630], [-.173, .630], [-.216, .458], [-.335, .335]], .155, .172, enamel);
    g.bevelRect(0, .282, 1.01, .298, .039, .15, .424, patina);
    g.bevelRect(0, .282, .979, .272, .028, .424, .435, brass);
    g.bevelRect(0, .282, .949, .247, .021, .436, .448, base);

    for (const y of [.242,.321])
        g.bevelRect(0,y,.82,.003,.001,.448,.449,petrol);

    g.lathe([[.506, -.378], [.563, -.323], [.572, -.226], [.550, -.194],
        [.560, -.167], [.566, .191], [.598, .217], [.604, .247],
        [.590, .271], [.560, .289], [.538, .279]],
    [petrol, base, enamel, petrol, petrol, patina, brass, gold, brass, patina], [0, dialY, 0]);
    g.lathe([[.147, 0], [.150, .032], [.115, .056], [.101, .083], [.094, .117], [.094, .131]],
        [petrol, enamel, brass, patina, brass], [0, 1.505, -.075], true, 28);

    for (const x of [-.45, .45]) {
        g.lathe([[.015, .449], [.018, .454], [.015, .463]], [patina, gold], [x, .282, 0], false, 12);
        g.bevelRect(x, .282, .019, .005, .002, .463, .465, patina);
    }
    // A brass bracket carries the score readout beside the weighing mechanism.
    g.bevelRect(-.64,1.12,.46,.075,.016,-.05,.10,patina);
    g.bevelRect(-1.38,1.035,1.42,.84,.042,.10,.225,petrol);
    g.bevelRect(-1.38,1.035,1.405,.824,.039,.225,.238,brass);
    g.bevelRect(-1.38,1.035,1.382,.80,.034,.238,.245,base);
    g.bevelRect(-1.38,1.098,1.21,.006,.002,.245,.246,patina);
    return g.mesh(scene);
}

function dial(scene) {
    const face = geometry();
    face.lathe([[.538, .280], [.537, dialZ]], [paper], [0, dialY, 0]);
    const markings = geometry();
    for (let kg = 0; kg <= dialCapacityKg; kg += 5) {
        const angle = (kg / dialCapacityKg - .5) * 2 * needleTravel;
        const major = kg % 30 === 0 || kg === dialCapacityKg;
        const radial = [Math.sin(angle), Math.cos(angle)];
        const tangent = [radial[1], -radial[0]];
        const length = major ? .055 : .024;
        const halfWidth = major ? .009 : .004;
        const outline = [[-.5, -1], [1, -1], [1, 1], [-.5, 1]].map(([r, side]) => {
            const radius = .499 + (r - 1) * length / 1.5;
            return [radial[0] * radius + tangent[0] * side * halfWidth,
                dialY + radial[1] * radius + tangent[1] * side * halfWidth];
        }).reverse();
        markings.plate(outline, dialZ + .002, dialZ + .004, kg >= 150 ? vermilion : ink);
    }
    markings.bevelRect(0, .781, .634, .266, .044, dialZ + .001, dialZ + .011, patina);
    markings.bevelRect(0, .781, .603, .234, .035, dialZ + .012, dialZ + .023, base);
    markings.lathe([[.044, .314], [.049, .329], [.040, .344]], [brass, gold], [0, dialY, 0], false, 24);
    printDial(markings);
    return [face.mesh(scene), markings.mesh(scene)];
}

function pan(scene) {
    const g = geometry();
    // The narrow plunger rides with the pan inside the fixed sleeve.
    g.lathe([[.045,-.225],[.045,-.076],[.083,-.059],[.083,-.044]],
        [patina,brass,brass],[0,0,0],true,28);
    // The top and underside converge at a rolled lip. The well sits below the rim.
    g.lathe([[.094, -.059], [.163, -.045], [.289, -.033], [.404, -.006],
        [.515, .052], [.597, .115], [.633, .138], [.645, .155], [.635, .173],
        [.611, .171], [.593, .149], [.509, .087], [.408, .032], [.295, .005], [.119, .001]],
    [patina, brass, brass, brass, brass, gold, patina, gold, gold, brass, brass,
        [.73, .464, .187], [.78, .524, .228], [.82, .565, .269]], [0, 0, 0], true, 64);
    return g.mesh(scene);
}

const needleTravel = 103 * Math.PI / 180;

// The native asset baker consumes the same surfaces and dial typography.
export function scaleParts(scene) {
    const pointer = geometry();
    pointer.plate([[-.022, -.111], [.022, -.111], [.014, .087], [.006, .368],
        [0, .433], [-.006, .368], [-.014, .087]], -.008, .004, vermilion);
    pointer.plate([[-.021, .055], [.021, .055], [0, .132]], .004, .007, gold);
    return {baseMesh:body(scene), dialMeshes:dial(scene), bowlMesh:pan(scene), needle:pointer.mesh(scene)};
}
// Single-stroke instrument numerals, printed on the enamel with the tick marks.
const dialGlyphs = {
    '0':['1,0 3,0 4,1 4,6 3,7 1,7 0,6 0,1 1,0'],
    '1':['0,5 2,7 2,0','0,0 4,0'],
    '2':['0,5.6 1,7 3,7 4,6 4,5 0,0 4,0'],
    '3':['0,7 4,7 1.8,4 3,4 4,3 4,1 3,0 1,0 0,1'],
    '5':['4,7 0,7 0,4 2.8,4 4,3 4,1 3,0 1,0 0,1'],
    '6':['3.7,7 2,7 0,4.5 0,1 1,0 3,0 4,1 4,3 3,4 1,4 0,3'],
    '9':['.3,0 2,0 4,2.5 4,6 3,7 1,7 0,6 0,4 1,3 3,3 4,4'],
    K:['0,0 0,7','4,7 0,3.2 4,0'], G:['4,5.8 3,7 1,7 0,6 0,1 1,0 3,0 4,1 4,3.2 2.2,3.2'],
};

function printDial(g) {
    function print(value,cx,cy,height,color) {
        const unit=height/7, width=(value.length*5.7-1.7)*unit;
        for (const [i,ch] of [...value].entries()) {
            for (const path of dialGlyphs[ch]) {
                const points=path.split(' ').map(pair=>pair.split(',').map(Number));
                for (let j=1;j<points.length;j++) {
                    const [ax,ay]=points[j-1], [bx,by]=points[j];
                    const dx=bx-ax, dy=by-ay, k=.37/Math.hypot(dx,dy);
                    const nx=-dy*k, ny=dx*k;
                    const quad=[[ax-dx*k-nx,ay-dy*k-ny],[bx+dx*k-nx,by+dy*k-ny],
                        [bx+dx*k+nx,by+dy*k+ny],[ax-dx*k+nx,ay-dy*k+ny]];
                    g.plate(quad.map(([x,y])=>[cx-width/2+(i*5.7+x)*unit,cy-height/2+y*unit]),
                        dialZ+.001,dialZ+.002,color);
                }
            }
        }
    }
    for (const kg of [0,30,60,90,120,dialCapacityKg]) {
        const angle=needleTravel*(2*kg/dialCapacityKg-1);
        const endpoint=kg===0 || kg===dialCapacityKg;
        const radius=endpoint ? .425 : .386;
        print(String(kg),radius*Math.sin(angle),dialY+radius*Math.cos(angle)
            -(endpoint ? .049 : 0),.059,kg===dialCapacityKg ? vermilion : ink);
    }
    print('KG',0,1.255,.047,ink);
}

export function createMillScale(scene, birds, flagSource, species, goldMultiplier) {
    const sinYaw = Math.sin(yaw), cosYaw = Math.cos(yaw);
    function world(x, y, z) {
        return [origin[0] + x * cosYaw + z * sinYaw, origin[1] + y,
            origin[2] - x * sinYaw + z * cosYaw];
    }
    const finishMesh = {isStatic: true, castsShadow: false, receivesShadow: false};
    const {baseMesh,dialMeshes,bowlMesh,needle}=scaleParts(scene);
    baseMesh.setPosition(origin).setRotation([0, yaw, 0])
        .setRenderOptions({isStatic: true, castsShadow: true}).setEmission(.10);
    const [face, markings] = dialMeshes;
    face.setPosition(origin).setRotation([0, yaw, 0]).setRenderOptions(finishMesh).setEmission(.48);
    markings.setPosition(origin).setRotation([0, yaw, 0]).setRenderOptions(finishMesh).setEmission(.22);
    const bowl = bowlMesh.setPosition(world(0, panY, panZ)).setRotation([panTilt, yaw, 0])
        .setRenderOptions({castsShadow: false}).setEmission(.18);
    const hand = needle.setPosition(world(0, dialY, .317))
        .setRenderOptions({castsShadow: false, receivesShadow: false}).setEmission(.32);

    const font = scene.builtinFont3D('pixel');
    function text(value, x, y, z, size, maxWidth, color, emission = .18, align = 'center') {
        return font.createText(value, {
            position: world(x, y, z), size, maxWidth, align, color, sideIntensity: .72,
        }).setScale([1,1,.18]).setRotation([0, yaw, 0]).setEmission(emission).setRenderOptions(finishMesh);
    }
    const caption = text('WEIGHT', 0, .919, .290, .048, .385, ink);
    const display = text('0 KG', 0, .724, .313, .140, .535, brassText, .6);
    const rows = [
        ['PROTEIN', 'protein', .342], ['FAT', 'fat', .263], ['CARBS', 'carbs', .184],
    ].map(([label,key,y])=>{
        const size = key === 'protein' ? .067 : .059;
        text(label,-.405,y,.450,size,.40,[.85,.74,.54],.26,'left');
        return {key,object:text('0 G',.405,y,.450,size,.37,brassText,.35,'right')};
    });
    const boardX = -1.38, boardZ = .247;
    text('SCORE',boardX,1.318,boardZ,.085,1.18,brassText,.35);
    const scoreDisplay = text('0',boardX,1.133,boardZ,.17,1.18,[1,.91,.65],.52);
    const receiptSlots = [.968,.756].map(y=>({
        y, title:text('',boardX,y,boardZ,.090,1.23,[1,.91,.65],.48),
        detail:text('',boardX,y-.1,boardZ,.077,1.23,[.83,.75,.55],.32),
        receipt:null,
    }));
    const waiting = [];
    let finalHaul=null;
    function presentReceipts(){
        const active=receiptSlots.map(slot=>slot.receipt).filter(Boolean);
        while(waiting.length){
            if(active.length===2) active.pop();
            const r=waiting.shift();
            r.since=clock;
            active.unshift(r);
        }
        receiptSlots.forEach((slot,i)=>{
            const r=active[i] || null;
            const changed=slot.receipt!==r;
            if(changed){
                slot.title.setText(r?.title || '');
                slot.detail.setText(r?.detail || '');
                slot.receipt=r;
                slot.moving=Boolean(r);
            }
            if(r && slot.moving){
                const phase=Math.max(0,1-(clock-r.since)/.18);
                const x=boardX+.1*phase*phase;
                slot.title.setPosition(world(x,slot.y,boardZ));
                slot.detail.setPosition(world(x,slot.y-.1,boardZ));
                slot.moving=phase>0;
            }
        });
    }
    function showFinalHaul(){
        if(!finalHaul || flying.length || contacts.length || waiting.length) return;
        const newest=receiptSlots[0].receipt;
        if(newest && clock-newest.since<1.18) return;
        const {score,grams,bonus,verdict}=finalHaul;
        scoreDisplay.setText(String(score));
        const lines=[[`HAUL ${grams/1000} KG`,`HAUL BONUS +${bonus} PTS`],
            [verdict,'1 PT PER 100 G']];
        receiptSlots.forEach((slot,i)=>{
            slot.receipt=null;
            slot.moving=false;
            slot.title.setPosition(world(boardX,slot.y,boardZ)).setText(lines[i][0]);
            slot.detail.setPosition(world(boardX,slot.y-.1,boardZ)).setText(lines[i][1]);
        });
        const curve=bestCurve>1 ? `  /  BEST CURVE ${bestCurve.toFixed(1)}X` : '';
        status.setText(`${score} PTS${curve}`);
        finalHaul=null;
    }
    const status = text('', 0, .07, .428, .063, .91, brassText, .45);

    const flying = [], pile = [], contacts = [];
    const totals = {grams: 0, carbs: 0, protein: 0, fat: 0};
    const defaultEye = [0, 1.58, 0];
    let eye = defaultEye;
    let springCos = 0, springSin = 0;
    let bestCurve = 1;
    let clock = 0, lastImpact = -Infinity, punchAge = 1;
    let needleGrams = 0, shownScore = 0, finished = false;

    function grams(value) {
        return `${Math.round(value * 10) / 10} G`;
    }
    function refreshTotals() {
        const kg = Math.round(Math.min(totals.grams, dialCapacity) / 10) / 100;
        display.setText(`${kg} KG`);
        for (const {key, object} of rows) {
            object.setText(grams(totals[key]));
        }
    }
    function setNeedle(gramWeight) {
        const angle = needleTravel * (2 * Math.min(1, gramWeight / dialCapacity) - 1);
        hand.setRotation([0, yaw, -angle]);
    }
    function panPosition(x, y, z, dip = 0, pitch = panTilt) {
        const cos = Math.cos(pitch), sin = Math.sin(pitch);
        return world(x, panY - dip + y * cos - z * sin, panZ + y * sin + z * cos);
    }
    function setBirdScale(bird, size) {
        bird.setScale([size, size, size]);
    }
    function faceEye(position) {
        return Math.atan2(eye[0] - position[0], eye[2] - position[2]);
    }
    const profileRadii=[.119,.295,.408,.509,.593,.611,.645];
    const profileHeights=[.001,.005,.032,.087,.149,.171,.171];
    function surface(r){
        for(let i=1;i<profileRadii.length;i++){
            if(r<=profileRadii[i]){
                const f=Math.max(0,(r-profileRadii[i-1])/(profileRadii[i]-profileRadii[i-1]));
                return profileHeights[i-1]+f*(profileHeights[i]-profileHeights[i-1]);
            }
        }
        return profileHeights.at(-1);
    }
    function supportHeight(index,size,offset,restYaw,roll){
        const {width,height,rows}=landingMasks[index%6];
        const c=Math.cos(roll),s=Math.sin(roll), cy=Math.cos(restYaw-yaw),sy=Math.sin(restYaw-yaw);
        let y=surface(Math.hypot(offset[0],offset[2]));
        for(const [row,left,right] of rows){
            for(const col of [left,Math.floor((left+right)/2),right]){
                const x=((col+.5)/width-.5)*size, v=(.5-(row+.5)/height)*size;
                const a=x*c-v*s, b=x*s+v*c;
                const by=b*Math.cos(.44), bz=b*Math.sin(.44);
                const px=a*cy+bz*sy, pz=-a*sy+bz*cy;
                const localY=by*Math.cos(panTilt)+pz*Math.sin(panTilt);
                const localZ=-by*Math.sin(panTilt)+pz*Math.cos(panTilt);
                const radius=Math.hypot(offset[0]+px,offset[2]+localZ);
                if(radius<=.645) y=Math.max(y,surface(radius)-localY);
            }
        }
        return y;
    }
    function currentDip(){
        const age=clock-lastImpact;
        if(age>=.9) return 0;
        return Math.max(-.027,Math.min(.087,Math.exp(-7*age)*
            (springCos*Math.cos(24*age)+springSin*Math.sin(24*age))));
    }
    function supportedOffset(item){
        const [x,base,z]=item.offset;
        let y=base;
        for(const other of pile){
            const reach=.30*(item.size+other.size);
            const overlap=Math.max(0,1-Math.hypot(x-other.offset[0],z-other.offset[2])/reach);
            const top=other.offset[1]+.16*other.size+.13*item.size;
            y=Math.max(y,base+overlap*Math.max(0,top-base));
        }
        return [x,Math.min(y,base+.24),z];
    }
    function catchBird(index, position, startScale, profile, award) {
        const source = birds[index];
        if (finished || !source) return;

        const slot = flying.length + pile.length;
        const angle = slot * 2.399963;
        const radius = slot === 0 ? 0 : .29 + .052 * Math.sin(slot * 2.1);
        const size = .42 + Math.min(.25, Math.sqrt(profile.grams / 1_000) * .17);
        const restYaw = yaw + .21 + slot * .018 % .38;
        const roll=(slot % 2 ? 1 : -1)*(1.53+.17*Math.sin(slot));
        const offset=[Math.cos(angle)*radius,0,Math.sin(angle)*radius];
        offset[1]=supportHeight(index,size,offset,restYaw,roll);
        const target = panPosition(...offset);
        const distance = Math.hypot(...position.map((value, i) => value - target[i]));
        const duration = Math.min(1.3, .56 + distance * .029);
        const startYaw = faceEye(position);
        const yawChange = Math.atan2(Math.sin(restYaw - startYaw), Math.cos(restYaw - startYaw));
        const bird = source.createInstance().setPosition(position).setRotation([0, startYaw, 0])
            .setRenderOptions({castsShadow: false, receivesShadow: false})
            .playAnimation(0).pauseAnimation(true).seekAnimation(4.25 / 16);
        const flag = flagSource.createInstance().setPosition(position).setScale([.001,.001,.001]);
        flag.setRenderOptions({castsShadow:false,receivesShadow:false});
        setBirdScale(bird, startScale);
        flying.push({bird, flag, start: [...position], startScale, size, offset, distance, duration,
            startYaw, restYaw, yawChange,
            roll,
            started: clock, profile, index, award});
    }
    function updateFlights() {
        let landedGrams = 0;
        for (let i = flying.length - 1; i >= 0; i--) {
            const item = flying[i];
            const age = clock - item.started;
            const t = Math.min(1, age / item.duration);
            const travel = 1 - (1-Math.min(1,t/.8))**1.66;
            const fall = Math.max(0,(t-.8)/.2);
            const drop = Math.max(.30,Math.min(.56,.27+.025*item.distance));
            const support=supportedOffset(item), dip=currentDip();
            const target=panPosition(...support,dip,panTilt+dip);
            const position = item.start.map((value,axis)=>value+(target[axis]-value)*travel);
            position[1] += drop*travel*(1-fall*fall)
                + Math.sin(Math.PI*travel)*Math.min(2.1,.34+item.distance*.073);
            const bank=Math.min(1,travel*3);
            const facing = item.startYaw + item.yawChange * bank;
            item.bird.setPosition(position)
                .setRotation([.44 * bank, facing, item.roll * bank]);
            const size = item.startScale + (item.size - item.startScale) * travel;
            setBirdScale(item.bird, size);
            const flagYaw = faceEye(position);
            const unfurl = Math.max(.001,Math.min(1,age/.09,(1-t)/.16));
            const width = Math.max(.7,size)*unfurl;
            const shoulder = size*.20;
            item.flag.setPosition([position[0]+Math.cos(flagYaw)*shoulder,position[1]+size*.10,
                position[2]-Math.sin(flagYaw)*shoulder])
                .setRotation([.06,flagYaw,-.12+.05*Math.sin(age*12)-.5*(1-unfurl)])
                .setScale([width,width,width]);
            if (t === 1) {
                item.flag.remove();
                item.landed = clock;
                item.offset=support;
                pile.push(item);
                flying.splice(i, 1);
                contacts.push(item);
                landedGrams += item.profile.grams;
            }
        }
        if (landedGrams > 0) {
            const age = Math.min(1, clock-lastImpact);
            const c = Math.cos(24*age)*Math.exp(-7*age), s = Math.sin(24*age)*Math.exp(-7*age);
            // Rebase the current oscillation before adding the landing impulse.
            const current = springCos*c + springSin*s;
            const impulse=Math.min(.082,.023+landedGrams*.000065);
            springSin = Math.max(-.13,Math.min(.13,springSin*c - springCos*s + 1.35*impulse));
            springCos = Math.max(-.027,Math.min(.087,current + .56*impulse));
            lastImpact = clock;
        }
        return landedGrams;
    }
    function revealContacts() {
        let changed=false;
        while(contacts.length && clock-contacts[0].landed>=.065){
            const item=contacts.shift();
            for(const key of Object.keys(totals)) totals[key]+=item.profile[key];
            const {base,speciesPoints,points,multiplier}=item.award;
            shownScore+=points;
            bestCurve=Math.max(bestCurve,multiplier);
            const gold=item.index===14 || item.index===15;
            const range=base-speciesPoints;
            const parts=[`${speciesPoints} BASE${range ? ` +${range} RANGE` : ''}`];
            if(gold) parts.push(`GOLD ${goldMultiplier}X`);
            if(multiplier>1) parts.push(`CURVE ${multiplier}X`);
            waiting.push({title:`${gold?'GOLD ':''}${species[item.index%6]} ${item.profile.grams/1000} KG  +${points} PTS`,
                detail:parts.join(' / ')});
            changed=true;
        }
        if(changed){
            refreshTotals();
            scoreDisplay.setText(String(shownScore));
            punchAge = 0;
        }
    }
    function settlePile() {
        const age = clock - lastImpact;
        if (age >= .9) return;
        const dip = currentDip();
        const pitch = panTilt + dip;
        bowl.setPosition(world(0, panY - dip, panZ)).setRotation([pitch, yaw, 0]);
        for (const [i, item] of pile.entries()) {
            const position = panPosition(...item.offset, dip, pitch);
            const isNew = item.landed === lastImpact;
            const wobble = dip * (isNew ? 10 : 6 + 2*Math.sin(i));
            position[1] += Math.abs(wobble) * (isNew ? .055 : .026);
            item.bird.setPosition(position)
                .setRotation([.44 + wobble * .23, item.restYaw, item.roll + wobble * .27]);
        }
    }
    function restPile() {
        bowl.setPosition(world(0, panY, panZ)).setRotation([panTilt, yaw, 0]);
        for (const item of pile) {
            item.bird.setPosition(panPosition(...item.offset))
                .setRotation([.44, item.restYaw, item.roll]);
        }
    }
    function reset() {
        for (const {bird,flag} of flying.splice(0)) { bird.remove(); flag.remove(); }
        for (const {bird} of pile.splice(0)) bird.remove();
        for (const key of Object.keys(totals)) totals[key] = 0;
        clock = 0;
        bestCurve = 1;
        scoreDisplay.setText('0').setScale([1,1,.18]);
        punchAge = 1;
        waiting.length=0;
        contacts.length=0;
        finalHaul=null;
        for(const slot of receiptSlots){slot.receipt=null;slot.moving=false;slot.title.setText('');slot.detail.setText('');}
        springCos = springSin = 0;
        lastImpact = -Infinity;
        needleGrams = shownScore = 0;
        finished = false;
        refreshTotals();
        setNeedle(0);
        caption.setText('WEIGHT');
        status.setText('');
        restPile();
    }

    const observerFields=new Map([
        ['caption',caption],['mass',display],['score',scoreDisplay],
        ...rows.map(({key,object})=>[key,object]),
        ...receiptSlots.flatMap((slot,i)=>[
            ['receipt.'+i+'.title',slot.title],['receipt.'+i+'.detail',slot.detail],
        ]),
    ]);
    const observerValues=new Map();
    const observerPoses=new WeakMap();
    function applyObserverPose(object, pose, includeScale = false) {
        if (!pose) return;
        const previous = observerPoses.get(object);
        if (previous === pose) return;
        const changed = key => !previous || pose[key].some((value, i) => value !== previous[key][i]);
        if (changed('position')) object.setPosition(pose.position);
        if (changed('rotation')) object.setRotation(pose.rotation);
        if (includeScale && changed('scale')) object.setScale(pose.scale);
        observerPoses.set(object, pose);
    }
    setNeedle(0);
    return {
        catchBird,
        applyObserver(state) {
            if (state.text?.version === 1 && state.text.font === 'pixel') {
                for (const [id,label] of Object.entries(state.text.labels)) {
                    const object=observerFields.get(id);
                    if (!object) continue;
                    if (observerValues.get(id)!==label.text) {
                        object.setText(label.text);
                        observerValues.set(id,label.text);
                    }
                    applyObserverPose(object, label.pose, true);
                }
            }
            applyObserverPose(bowl, state.pan);
            applyObserverPose(hand, state.needle);
        },
        tick(dt, currentEye = defaultEye) {
            const wasMoving = clock - lastImpact < .9;
            clock += dt;
            eye = currentEye;
            const landedGrams = updateFlights();
            revealContacts();
            if(punchAge<.18){
                punchAge=Math.min(.18,punchAge+dt);
                const phase=punchAge/.18, zoom=1+.12*(1-phase)**2;
                scoreDisplay.setScale([zoom,zoom,.18]);
            }
            if(waiting.length || receiptSlots.some(slot=>slot.moving)) presentReceipts();
            if (clock - lastImpact < .9) settlePile();
            else if (wasMoving) restPile();

            const gramTarget = Math.min(dialCapacity, totals.grams);
            if (needleGrams !== gramTarget) {
                const remaining = gramTarget - needleGrams;
                needleGrams = Math.abs(remaining) < 1 ? gramTarget
                    : needleGrams + remaining * (1 - Math.exp(-12 * dt));
                setNeedle(needleGrams);
            }
            showFinalHaul();
            return landedGrams;
        },
        finish(haul) {
            if (finished) return;
            finished = true;
            finalHaul = haul;
            status.setText('');
            caption.setText('ROUND OVER');
            showFinalHaul();
        },
        reset,
        restart: reset,
    };
}
