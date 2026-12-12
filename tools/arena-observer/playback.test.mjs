import assert from 'node:assert/strict';
import test from 'node:test';
import {createObserverPlayback, playerCamera} from '../../examples/slot-birds-hunt/observer-playback.js';

const origin = 1_800_000_000_000;
const pose = (x, y = 0, z = 0, yaw = 0) => ({position:[x,y,z], rotation:[0,yaw,0], scale:[1,1,1]});
const head = (x, yaw = 0) => [1,0,0,0, 0,1,0,0, Math.sin(yaw),0,Math.cos(yaw),0, x,1.58,0,1];
const shot = (z, yaw = 0) => ({...pose(0,0,z,yaw), scale:[.055,.055,.85]});
const label = (x, text) => ({version:1,font:'pixel',labels:{score:{text,pose:pose(x)}}});
const caught = (id, x) => ({id,index:0,frame:3,pose:pose(x),flag:pose(x,1)});
const close = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-8, `${actual} != ${expected}`);

function sample(ms, x, overrides = {}) {
    return {
        sampledAt:origin + ms, head:head(x), introCue:1, seconds:60, score:0,
        rotorAngle:0, handoffProgress:x / 10,
        shutters:[pose(x)], birds:[{...pose(x),frame:x,mirrored:false}], blasters:[pose(x)],
        bolts:[shot(-7.2 * x)], bonus:pose(x), bonusTime:x,
        scale:{pan:pose(x),needle:pose(0,0,0,x),caught:[caught(1,x)],text:label(x,String(x))},
        ...overrides,
    };
}

const pair = (a, b) => {
    const playback = createObserverPlayback();
    playback.push(a, 100);
    playback.push(b, 150);
    return playback;
};

test('smooths scene poses and player head between 20 Hz source samples', () => {
    const playback = pair(sample(0, 0, {rotorAngle:2 * Math.PI - .1}), sample(50, 1, {
        head:head(1, Math.PI / 2), rotorAngle:.1, score:7,
    }));
    const draw = playback.draw(175);
    assert.deepEqual({age:draw.age,buffer:draw.buffer,held:draw.held,prediction:draw.prediction},
        {age:25,buffer:25,held:false,prediction:0});
    const frame = draw.state;
    for (const actor of [frame.shutters[0],frame.birds[0],frame.blasters[0],frame.bonus,
        frame.scale.pan,frame.scale.text.labels.score.pose,frame.scale.caught[0].pose,frame.scale.caught[0].flag]) {
        close(actor.position[0], .5);
    }
    close(frame.scale.needle.rotation[1], .5);
    close(frame.bonusTime, .5);
    close(frame.handoffProgress, .05);
    close(frame.bolts[0].position[2], -3.6);
    close(Math.sin(frame.rotorAngle), 0);
    const [eye, target] = playerCamera(frame.head);
    close(eye[0], .5);
    close(target[0], .5 - Math.SQRT1_2);
    close(target[2], -Math.SQRT1_2);
    assert.equal(frame.scale.text.labels.score.text, '0');
    assert.equal(frame.birds[0].frame, 0);
    assert.equal(frame.score, 0);
    assert.equal(playback.draw(200).state.score, 7);
});

test('defers spawns and removals and snaps across teleports and reused slots', () => {
    const a = sample(0, 0, {bolts:[shot(-7.2),null], birds:[pose(0),pose(0),null]});
    const b = sample(50, 10, {bolts:[shot(0),shot(0)], birds:[pose(10),null,pose(10)]});
    const playback = pair(a, b);
    const {state:middle} = playback.draw(175);
    assert.deepEqual(middle.birds, a.birds);
    assert.deepEqual(middle.bolts, a.bolts);
    assert.deepEqual(playerCamera(middle.head), playerCamera(a.head));
    assert.equal(playback.draw(200).state, b);
    const state = playback.draw(225);
    assert.equal(state.state, b);
    assert.equal(state.prediction, 0);
    assert.equal(state.held, true);
});

test('predicts eligible birds and curved bolts for at most 80ms, then resumes from fresh authority', () => {
    const last = sample(50, 1, {bolts:[shot(-7.2, .15)], score:9});
    const playback = pair(sample(0, 0), last);
    const going = playback.draw(240);
    assert.equal(going.prediction, 40);
    assert.equal(going.buffer, 0);
    assert.equal(going.held, false);
    close(going.state.birds[0].position[0], 1.8);
    close(going.state.bolts[0].position[0], -Math.sin(.15) * 5.76);
    assert.equal(going.state.head, last.head);
    assert.equal(going.state.blasters, last.blasters);
    assert.equal(going.state.score, 9);
    const capped = playback.draw(285);
    assert.equal(capped.prediction, 80);
    assert.equal(capped.held, true);
    assert.equal(playback.draw(340).state, capped.state);
    const next = sample(200, 1, {bolts:[null], score:11});
    playback.push(next, 350);
    const recovered = playback.draw(350);
    assert.equal(recovered.prediction, 0);
    assert.equal(recovered.buffer, 0);
    assert.equal(recovered.state, next);
});

test('holds across skewed arrivals and broken clocks and clears data on disconnect', () => {
    const a = sample(0, 0), b = sample(250, 1);
    const playback = createObserverPlayback();
    assert.equal(playback.draw(99), null);
    playback.push(a, 100);
    playback.push(a, 120);
    assert.equal(playback.draw(130).age, 30);
    playback.push(b, 355);
    const skipped = playback.draw(355);
    assert.equal(skipped.state, a);
    assert.equal(skipped.held, true);
    assert.equal(playback.draw(400).state, b);
    const restarted = {...sample(0, 0),sampledAt:1};
    playback.push(restarted, 401);
    assert.equal(playback.draw(401).state, restarted);
    playback.reset();
    assert.equal(playback.draw(402), null);
});

test('phone playback never predicts beyond the last real sample',()=>{
    const a=sample(0,0),b=sample(50,.2);
    const playback=pair(a,b);
    const delayed=playback.draw(230,origin+130);
    assert.equal(delayed.state,b);
    assert.equal(delayed.prediction,0);
    assert.equal(delayed.held,true);
    // A previous camera exposure may still be on screen after the game advanced.
    const tracked=playback.trackingAt(origin+20);
    close(tracked.head[12],.08);
    close(tracked.blasters[0].position[0],.08);
    assert.equal(playback.draw(240,origin+20).state,b);
    assert.equal(playback.trackingAt(origin+51),null);
    playback.reset();
    assert.equal(playback.trackingAt(origin+20),null);
});

test('exposure matching will not bridge tracking stalls, jumps, or a new floor',()=>{
    const a=sample(0,0,{floor:{session:'a',aligned:true}});
    for(const b of [sample(150,.1,{floor:a.floor}),sample(50,.6,{floor:a.floor}),
        sample(50,.1,{floor:{session:'b',aligned:true}})]){
        assert.equal(pair(a,b).trackingAt(origin+25),null);
    }
});
