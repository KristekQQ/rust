import assert from 'node:assert/strict';
import test from 'node:test';
import {BladeExposure,CameraSceneSync,MatteDebounce,matteCoverage,playbackServerTime} from '../tools/scene-observer/camera-scene-sync.mjs';
import {parsePersonVideoPacket} from '../tools/scene-observer/person-video-packet.mjs';

const epoch = 1_800_000_000_000;

test('MCV2 preserves the capture epoch and Annex B payload, and MCV1 stays unstamped', () => {
    const payload = [0,0,0,1,0x67,0x42,0xc0,0x1e,0,0,1,0x68,1,0,0,1,0x65,1];
    for (const version of [1,2]) {
        const header = version === 1 ? 8 : 16;
        const buffer = new ArrayBuffer(header + payload.length), view = new DataView(buffer);
        view.setUint32(0, 0x4d435630 + version);
        view.setUint16(4, 432);view.setUint16(6,768);
        if (version === 2) view.setFloat64(8,epoch+0.125);
        new Uint8Array(buffer,header).set(payload);
        const packet = parsePersonVideoPacket(buffer);
        assert.deepEqual([...packet.data],payload);
        assert.equal(packet.captureAt,version===2?epoch+0.125:null);
        assert.equal(packet.codec,'avc1.42c01e');
        assert.equal(packet.key,true);
        if (version === 2) {
            view.setFloat64(8,NaN);
            assert.equal(parsePersonVideoPacket(buffer),null);
        }
    }
});

test('camera sync picks the matching capture and returns buffers for old, skipped or excess frames', () => {
    const sync = new CameraSceneSync(), released=[];
    const frame = offset => ({captureAt:epoch+offset,release:()=>released.push(offset)});
    for (const offset of [0,20,40,60,80,100,120]) assert.equal(sync.push(frame(offset),epoch+125),true);
    assert.deepEqual(released,[0,20]);
    assert.equal(sync.push(frame(100),epoch+130),false);
    assert.equal(sync.push(frame(250),epoch+130),false);
    const sceneAt=playbackServerTime({timeMs:1_080},{sampledAt:epoch+60,sourceSampledAt:1_060});
    const displayed=sync.takeFor(sceneAt);
    assert.equal(displayed.captureAt,epoch+100);
    displayed.release();
    assert.deepEqual(released,[0,20,40,60,80,100]);
    assert.equal(sync.takeFor(sceneAt),null);
    assert.equal(sync.active(epoch+550),false);
    assert.deepEqual(released,[0,20,40,60,80,100,120]);
});

test('the scene release window follows camera and Quest age within its configured range', () => {
    const sync = new CameraSceneSync();
    assert.equal(sync.push({captureAt:epoch},epoch+125),true);
    for (let i=0;i<80;i++) sync.releaseThrough(epoch+125,245);
    assert.ok(sync.targetDelay<200&&sync.targetDelay>195);
    for (let i=0;i<80;i++) sync.releaseThrough(epoch+125,0);
    assert.ok(sync.targetDelay>155&&sync.targetDelay<160);
    sync.clear();
    assert.equal(sync.active(epoch),false);
    assert.equal(sync.targetDelay,120);
    assert.equal(playbackServerTime({timeMs:123},{sampledAt:epoch}),null);
});

test('degraded presentation can keep a fresh camera frame while the Quest clock catches up', () => {
    const sync = new CameraSceneSync(), released=[];
    const frame = offset => ({captureAt:epoch+offset,release:()=>released.push(offset)});
    sync.push(frame(100),epoch+130);
    assert.equal(sync.takeFor(epoch),null);
    sync.push(frame(125),epoch+155);
    assert.equal(sync.takeLatest().captureAt,epoch+125);
    assert.deepEqual(released,[100]);
    sync.push(frame(150),epoch+180);
    assert.equal(sync.takeFor(epoch+245,true).captureAt,epoch+150);
});

test('one empty segmentation frame is ignored and a real exit clears after distinct captures', () => {
    const debounce = new MatteDebounce();
    const rgba = new Uint8Array(32*16*4);
    for (const [x,y] of [[12,4],[12,12],[20,4],[20,12]]) rgba[(y*32+x)*4+3]=255;
    const full = matteCoverage(rgba,16,16,[-8,0,32]);
    assert.equal(full,1);
    assert.equal(debounce.accept(full,epoch),true);
    assert.equal(debounce.accept(0,epoch+40),false);
    assert.equal(debounce.accept(full,epoch+80),true);
    assert.equal(debounce.accept(0,epoch+120),false);
    assert.equal(debounce.accept(0,epoch+120),false);
    assert.equal(debounce.accept(0,epoch+200),false);
    assert.equal(debounce.accept(0,epoch+240),true);
});

test('a calibrated station pairs an older scene pose with the closest camera exposure', () => {
    const sync = new CameraSceneSync(), released = [];
    for (const ms of [90, 130, 176, 203, 250]) sync.push({captureAt:epoch+ms,release:()=>released.push(ms)},epoch+250);
    const frame = sync.takeFor(epoch+95,false,-84);
    assert.equal(frame.captureAt,epoch+176);
    assert.deepEqual(released,[90,130]);
    assert.equal(sync.takeFor(epoch+100,false,-84,frame.captureAt),null);
    assert.equal(sync.takeFor(epoch+125,false,-84,frame.captureAt).captureAt,epoch+203);
    for(let i=0;i<100;i++)sync.releaseThrough(epoch+250,100,-84);
    assert.ok(sync.targetDelay>200);
});

test('a displayed phone frame keeps one source time despite clock corrections and releases on tracking loss', () => {
    const anchor=new BladeExposure();
    const meta={session:'a',sampledAt:epoch+100,sourceSampledAt:1000,state:{head:{position:[0,1.6,0]}}};
    assert.equal(anchor.sample(meta,epoch+170,-80,true),990);
    const next={...meta,sourceSampledAt:1030,sampledAt:epoch+133};
    assert.equal(anchor.sample(next,epoch+170,-80,true),990);
    assert.equal(anchor.sample(next,epoch+203,-80,true),1020);
    assert.equal(anchor.sample({...next,state:{}},epoch+203,-80,true),null);
    assert.equal(anchor.sample(next,epoch+203,-80,false),null);
    assert.equal(anchor.sample(next,epoch+203,-80,true),1020);
    assert.equal(anchor.sample({...next,session:'b'},epoch+204,-80,true),null);
    assert.equal(anchor.sample(next,epoch+203,-80,true),1020);
    assert.equal(anchor.sample({...next,state:{head:{position:[1,1.6,0]}}},epoch+204,-80,true),null);
});

test('phone image waits for the matching upper Quest sample even when within presentation lead', () => {
    for(const shift of [0,-80]) {
        const sync=new CameraSceneSync(), image={captureAt:epoch+20-shift};
        sync.push(image,epoch+120);
        assert.equal(sync.takeFor(epoch,false,shift,null,epoch+10),null);
        assert.equal(sync.queue.length,1);
        assert.equal(sync.takeFor(epoch,false,shift,null,epoch+20),image);
    }
});
