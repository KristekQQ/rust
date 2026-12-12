const oak = [.33,.17,.066];
const oakEdge = [.62,.34,.12];
const enamel = [.039,.115,.083];
const inset = [.018,.038,.029];
const brass = [.66,.40,.12];
const cream = [1,.87,.61];
const gold = [1,.73,.23];
const livePosition = [-4.85,1.29,-14.22];
const finalPosition = [0,1.34,-4.5];
const hitDuration = 1.3;
const hitLimit = 12;

// Closed beveled-corner plates and fittings share one colored mesh per board.
function cabinet(scene, position, yaw, width, height, supports, faceDetails) {
    const positions = [], indices = [], triangleColors = [];
    function plate(x, y, z, w, h, depth, cut, color) {
        const left = x-w/2, right = x+w/2, bottom = y-h/2, top = y+h/2;
        const ring = cut ? [
            [left+cut,bottom], [right-cut,bottom], [right,bottom+cut], [right,top-cut],
            [right-cut,top], [left+cut,top], [left,top-cut], [left,bottom+cut],
        ] : [[left,bottom], [right,bottom], [right,top], [left,top]];
        const start = positions.length/3, n = ring.length;
        for (const plane of [z-depth/2,z+depth/2]) {
            for (const [px,py] of ring) positions.push(px,py,plane);
        }
        function triangle(a, b, c) {
            indices.push(start+a,start+b,start+c);
            triangleColors.push(...color);
        }
        for (let i=1;i<n-1;i++) {
            triangle(0,i+1,i);
            triangle(n,n+i,n+i+1);
        }
        for (let i=0;i<n;i++) {
            const next=(i+1)%n;
            triangle(i,next,next+n);
            triangle(i,next+n,i+n);
        }
    }

    for (const [x,bottom] of supports) {
        const top = .21;
        plate(x,(top+bottom)/2,-.12,.15,top-bottom,.18,.018,oak);
        plate(x,(top+bottom)/2,-.022,.025,top-bottom,.023,0,oakEdge);
    }
    plate(0,0,0,width,height,.17,.11,oak);
    plate(0,0,.088,width-.073,height-.073,.03,.096,oakEdge);
    plate(0,0,.11,width-.13,height-.13,.035,.075,enamel);
    for (const x of [-width/2+.102,width/2-.102]) {
        for (const y of [-height/2+.102,height/2-.102]) {
            plate(x,y,.135,.043,.043,.012,.013,brass);
        }
    }
    faceDetails(plate);
    return scene.createMesh({positions,indices,triangleColors})
        .setPosition(position).setRotation([0,yaw,0])
        .setRenderOptions({isStatic:true, castsShadow:false, receivesShadow:false});
}

function boardText(font, value, position, yaw, x, y, size, maxWidth, color=cream) {
    const front = .173;
    return font.createText(value, {
        size,maxWidth,align:'center',color,sideIntensity:.42,
        position:[position[0]+x*Math.cos(yaw)+front*Math.sin(yaw),
            position[1]+y,position[2]-x*Math.sin(yaw)+front*Math.cos(yaw)],
    }).setRotation([0,yaw,0]).setEmission(.45)
        .setRenderOptions({castsShadow:false,receivesShadow:false});
}

function createLiveBoard(scene, font) {
    // The last near-lane fence segment runs from (-5.9,-13.8) to (-4.5,-14.35).
    const yaw = Math.atan2(.55,1.4);
    cabinet(scene,livePosition,yaw,2.78,1.31,[[-.56,-1.34],[.32,-1.34]], plate => {
        for (const x of [-.61,.61]) {
            plate(x,-.203,.133,1.13,.53,.025,.048,inset);
            plate(x,-.423,.15,1.00,.013,.013,0,brass);
        }
        plate(0,.307,.14,2.19,.015,.013,0,brass);
    });
    const text = (value,x,y,size,maxWidth,color) =>
        boardText(font,value,livePosition,yaw,x,y,size,maxWidth,color);
    text('SLOT BIRDS',0,.374,.188,2.12);
    text('BODY',-.61,.135,.125,1.0);
    text('ZBYVA',.61,.135,.125,1.0);
    const score = text('0',-.61,-.37,.357,1.01,gold);
    const time = text('60 S',.61,-.34,.283,1.03,gold);
    return {score,time};
}

function createFinalBoard(scene, font, score, multiplier) {
    const panel = cabinet(scene,finalPosition,0,2.57,1.52,[[-.85,-1.42],[.85,-1.42]], plate => {
        plate(0,.006,.136,2.14,.46,.025,.053,inset);
        plate(0,-.469,.136,2.14,.29,.025,.038,inset);
        plate(0,.582,.139,1.81,.013,.012,0,brass);
    });
    const text = (value,x,y,size,maxWidth,color) =>
        boardText(font,value,finalPosition,0,x,y,size,maxWidth,color);
    return [panel,
        text('KONEC KOLA',0,.364,.156,2.1),
        text(`${score} BODU`,0,-.128,.261,1.97,gold),
        text('NEJLEPSI ZASAH',-.33,-.517,.102,1.32),
        text(`X${multiplier.toFixed(1)}`,.73,-.528,.147,.62,gold),
    ];
}

export function createScoreUi(scene) {
    const font = scene.builtinFont3D('pixel');
    const live = createLiveBoard(scene,font);
    const hits = [];
    let lastScore = 0, lastTime = 60, finale = [];
    return {
        update(score, seconds) {
            const time = Math.max(0,Math.ceil(seconds));
            if (score !== lastScore) {
                live.score.setText(String(score));
                lastScore = score;
            }
            if (time !== lastTime) {
                live.time.setText(`${String(time).padStart(2,'0')} S`);
                lastTime = time;
            }
        },
        hit(position, points, multiplier) {
            if (finale.length) return;
            if (hits.length === hitLimit) hits.shift().text.remove();
            const value = `+${points}  X${multiplier.toFixed(1)}`;
            const text = font.createText(value,{size:1,align:'center',color:gold,position})
                .setEmission(.65).setRenderOptions({castsShadow:false,receivesShadow:false});
            hits.push({position:[...position],text,age:0});
        },
        tick(dt, eye) {
            for (let i=hits.length-1;i>=0;i--) {
                const hit = hits[i];
                hit.age += dt;
                if (hit.age >= hitDuration) {
                    hit.text.remove();
                    hits.splice(i,1);
                    continue;
                }
                const t = hit.age/hitDuration;
                const [x,y,z] = hit.position;
                const dx = eye[0]-x, dy = eye[1]-y, dz = eye[2]-z;
                const distance = Math.hypot(dx,dy,dz);
                const size = Math.max(.095,distance*.023) * Math.min(1,.72+6*t,5*(1-t));
                const rise = distance*(.023+.062*(1-(1-t)**2));
                hit.text.setPosition([x+dx*.055,y+rise+dy*.055,z+dz*.055])
                    .setRotation([-Math.atan2(dy-rise,Math.hypot(dx,dz)),Math.atan2(dx,dz),0])
                    .setScale([size,size,size]);
            }
        },
        finish(score, bestMultiplier) {
            if (finale.length) return;
            for (const hit of hits.splice(0)) hit.text.remove();
            finale = createFinalBoard(scene,font,score,bestMultiplier);
        },
        restart() {
            for (const object of finale.splice(0)) object.remove();
            for (const hit of hits.splice(0)) hit.text.remove();
        },
    };
}
