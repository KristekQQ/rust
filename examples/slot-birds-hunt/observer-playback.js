export const PLAYBACK_DELAY_MS = 50;
export const MAX_PREDICTION_MS = 80;
const MAX_SAMPLE_GAP_MS = 200;
const REANCHOR_MS = 500;
const TAU = 2 * Math.PI;

export function sameVector(a, b) {
    return a === b || Boolean(a && b && a.every((value, i) => value === b[i]));
}

const lerp = (a, b, t) => a + (b - a) * t;
const lerpAngle = (a, b, t) => a + Math.atan2(Math.sin(b - a), Math.cos(b - a)) * t;
const vector = (a, b, t, mix = lerp) => sameVector(a, b) ? a : a.map((v, i) => mix(v, b[i], t));
const distance = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);

function pose(a, b, t, maxDistance = Infinity) {
    if (!a || !b || distance(a.position, b.position) > maxDistance) return a;
    const position = vector(a.position, b.position, t);
    const rotation = vector(a.rotation, b.rotation, t, lerpAngle);
    const scale = vector(a.scale, b.scale, t);
    if (position === a.position && rotation === a.rotation && scale === a.scale) return a;
    return {...a, position, rotation, scale};
}

function boltDirection([pitch, yaw]) {
    return [-Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), -Math.cos(yaw) * Math.cos(pitch)];
}

const dot = (a, b) => a.reduce((sum, v, i) => sum + v * b[i], 0);
const displacement = (a, b) => b.map((value, i) => value - a[i]);
const birdTravel = seconds => .4 + 35 * seconds;

// Pool slots can be reused. Native bolts travel at 144 m/s and can curve by
// about 19 degrees. Check length, distance and both headings before blending.
function continuesBolt(a, b, seconds) {
    if (!a || !b || a.scale[2] > b.scale[2]) return false;
    const motion = displacement(a.position, b.position);
    const length = Math.hypot(...motion);
    if (length < .001) return sameVector(a.rotation, b.rotation);
    return length <= 1 + 160 * seconds
        && dot(boltDirection(a.rotation), motion) >= .9 * length
        && dot(boltDirection(b.rotation), motion) >= .9 * length;
}

function scaleState(a, b, t) {
    const nextCaught = new Map(b.caught.map(bird => [bird.id, bird]));
    const caught = a.caught.map(bird => {
        const next = nextCaught.get(bird.id);
        if (!next || next.index !== bird.index) return bird;
        return {...bird, pose: pose(bird.pose, next.pose, t, 2), flag: pose(bird.flag, next.flag, t, 2)};
    });
    const text = a.text;
    const nextText = b.text;
    const labels = text && nextText?.version === text.version && nextText.font === text.font
        ? Object.fromEntries(Object.entries(text.labels).map(([id, label]) => [id, {
            ...label, pose: pose(label.pose, nextText.labels[id]?.pose, t, 2),
        }]))
        : null;
    return {...a, pan: pose(a.pan, b.pan, t), needle: pose(a.needle, b.needle, t), caught,
        text: labels ? {...text, labels} : text};
}

function headset(a, b, t) {
    const position = a.slice(12, 15);
    const nextPosition = b.slice(12, 15);
    if (distance(position, nextPosition) > 2) return a;
    const back = a.slice(8, 11);
    const nextBack = b.slice(8, 11);
    if (sameVector(position, nextPosition) && sameVector(back, nextBack)) return a;
    let look = back;
    if (dot(back, nextBack) > -.9) {
        look = vector(back, nextBack, t);
        const length = Math.hypot(...look);
        if (length > .01) look = look.map(value => value / length);
    }
    const head = a.slice();
    head.splice(8, 3, ...look);
    head.splice(12, 3, ...vector(position, nextPosition, t));
    return head;
}

function interpolate(a, b, sampledAt) {
    const gap = b.sampledAt - a.sampledAt;
    const t = (sampledAt - a.sampledAt) / gap;
    const seconds = gap / 1000;
    const phaseContinues = a.introCue === b.introCue || (a.introCue === 1 && b.introCue === 0);
    const bonus = pose(a.bonus, b.bonus, t, 2);
    return {...a, sampledAt,
        head: headset(a.head, b.head, t),
        rotorAngle: a.rotorAngle === b.rotorAngle ? a.rotorAngle : (lerpAngle(a.rotorAngle, b.rotorAngle, t) + TAU) % TAU,
        handoffProgress: phaseContinues ? lerp(a.handoffProgress, b.handoffProgress, t) : a.handoffProgress,
        shutters: a.shutters.map((p, i) => pose(p, b.shutters[i], t)),
        birds: a.birds.map((p, i) => pose(p, b.birds[i], t, birdTravel(seconds))),
        blasters: a.blasters.map((p, i) => pose(p, b.blasters[i], t, 2)),
        bolts: a.bolts.map((p, i) => continuesBolt(p, b.bolts[i], seconds) ? pose(p, b.bolts[i], t) : p),
        bonus,
        bonusTime: bonus && b.bonus && a.bonusTime != null && b.bonusTime != null && b.bonusTime >= a.bonusTime
            ? lerp(a.bonusTime, b.bonusTime, t) : a.bonusTime,
        scale: scaleState(a.scale, b.scale, t),
    };
}

function predict(previous, latest, ahead) {
    if (!previous || ahead <= 0) return latest;
    const gap = latest.sampledAt - previous.sampledAt;
    if (gap > MAX_SAMPLE_GAP_MS) return latest;
    const seconds = gap / 1000;
    const t = ahead / gap;
    let moving = false;
    const birds = latest.birds.map((bird, i) => {
        const last = previous.birds[i];
        if (!bird || !last) return bird;
        const travel = distance(last.position, bird.position);
        if (travel < .001 || travel > birdTravel(seconds)) return bird;
        moving = true;
        const factor = Math.min(t, 35 * ahead / (1000 * travel));
        return {...bird, position: vector(last.position, bird.position, 1 + factor)};
    });
    const bolts = latest.bolts.map((bolt, i) => {
        const last = previous.bolts[i];
        if (!continuesBolt(last, bolt, seconds)) return bolt;
        const travel = distance(last.position, bolt.position);
        if (travel < .001) return bolt;
        moving = true;
        const direction = boltDirection(bolt.rotation);
        const length = Math.min(travel * t, 144 * ahead / 1000);
        return {...bolt, position: bolt.position.map((value, j) => value + direction[j] * length)};
    });
    return moving ? {...latest, birds, bolts} : latest;
}

export function playerCamera(head) {
    const eye = head.slice(12, 15);
    return [eye, eye.map((value, i) => value - head[i + 8])];
}

export function createObserverPlayback() {
    const queue = [];
    // The displayed matte can be older than the committed gameplay cursor.
    // Retain only tracked poses, never rewind the event or score timeline.
    const tracking = [];
    let lastArrival, sourceOffset, playedAt, previousSample, predicted, predictedAhead;

    function reset() {
        queue.length = tracking.length = 0;
        lastArrival = sourceOffset = playedAt = previousSample = predicted = predictedAhead = undefined;
    }

    function push(state, now) {
        const previous = queue.at(-1);
        if (!Number.isFinite(state.sampledAt)) return;
        if (previous) {
            const gap = state.sampledAt - previous.sampledAt;
            if (Math.abs(gap) > REANCHOR_MS || now - lastArrival > REANCHOR_MS) reset();
            else if (gap <= 0) return;
        }
        // Both clocks may have different origins. Later arrivals cannot stretch the
        // playback clock; use the least delayed offset observed in this run.
        sourceOffset = Math.min(now - state.sampledAt, sourceOffset ?? Infinity);
        lastArrival = now;
        previousSample = queue.at(-1);
        predictedAhead = undefined;
        queue.push(state);
        tracking.push({sampledAt:state.sampledAt,head:state.head,blasters:state.blasters,
            session:state.floor?.session,run:state.floor?.controllerRun,aligned:state.floor?.aligned});
        if(tracking.length>16)tracking.shift();
        if (queue.length > 32) queue.shift();
    }

    function trackingAt(time) {
        if(!Number.isFinite(time))return null;
        const i=tracking.findIndex(p=>p.sampledAt>=time);
        if(i<0 || (i===0 && tracking[0].sampledAt!==time))return null;
        const b=tracking[i];
        if(time===b.sampledAt)return b;
        const a=tracking[i-1], span=b.sampledAt-a.sampledAt;
        if(span>120 || a.session!==b.session || a.run!==b.run || a.aligned!==b.aligned
            || distance(a.head.slice(12,15),b.head.slice(12,15))>.4)return null;
        const t=(time-a.sampledAt)/span;
        return {sampledAt:time,head:headset(a.head,b.head,t),
            blasters:a.blasters.map((p,j)=>pose(p,b.blasters[j],t,2))};
    }

    function draw(now, cameraTime) {
        if (!queue.length) return null;
        const latest = queue.at(-1).sampledAt;
        const requested = cameraTime ?? now - sourceOffset - PLAYBACK_DELAY_MS;
        const cursor = Math.max(queue[0].sampledAt, Math.min(latest, Math.max(playedAt ?? -Infinity, requested)));
        while (queue.length > 1 && queue[1].sampledAt <= cursor) queue.shift();
        const [from, to] = queue;
        const validBracket = to && to.sampledAt - from.sampledAt <= MAX_SAMPLE_GAP_MS;
        let state = validBracket && cursor > from.sampledAt ? interpolate(from, to, cursor) : from;
        playedAt = state.sampledAt;
        let prediction = 0;
        const ahead = requested - latest;
        if (cameraTime == null && !to && ahead > 0) {
            const bounded = Math.min(ahead, MAX_PREDICTION_MS);
            if (predictedAhead !== bounded) {
                predicted = predict(previousSample, from, bounded);
                predictedAhead = bounded;
            }
            if (predicted !== from) {
                state = predicted;
                prediction = bounded;
            }
        }
        return {
            state,
            age: Math.max(0, now - lastArrival),
            buffer: latest - playedAt,
            held: !validBracket && (prediction === 0 || ahead >= MAX_PREDICTION_MS),
            prediction,
        };
    }

    return {push, draw, reset, trackingAt};
}
