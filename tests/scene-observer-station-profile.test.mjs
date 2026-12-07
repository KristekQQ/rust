import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdtemp, readFile, readdir, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createObserverServer} from '../tools/scene-observer/server.mjs';
import {CANON_CAMERA_ID, saveStationCamera} from '../tools/scene-observer/station-profile.mjs';

const floor = {session:'floor-1', revision:8, state:'complete', alignmentRequired:false,
    points:[[-1,0,-1],[1,0,-1],[1,0,1],[-1,0,1]], controllerRun:'transient', controllerSamples:[{world:[0,1,0]}]};
const mobile = {cameraId:'browser-rear-1x', session:floor.session, eye:[0,1,4], forward:[0,0,-1], up:[0,1,0],
    width:432, height:768, fy:610, sceneOffsetMs:-43};

async function stationFixture(t) {
    const directory = await mkdtemp(path.join(tmpdir(),'observer-station-'));
    const stationRoot = path.join(directory,'station');
    let live = floor;
    let receiver;
    async function restart() {
        if (receiver) await receiver.close();
        receiver = await createObserverServer({root:directory, port:0, stationRoot,
            calibration:{read:() => live, close() {}}});
    }
    t.after(async () => {if (receiver) await receiver.close(); await rm(directory,{force:true,recursive:true});});
    await restart();
    return {
        stationRoot, restart, setLive:value => {live=value;},
        get:async (feed='mobile') => (await fetch(receiver.url + '/api/station-camera?feed=' + feed)).json(),
        capture:async () => (await fetch(receiver.url + '/api/calibration')).json(),
        post:(value, {feed='mobile', headers={}, body=JSON.stringify(value), duplex}={}) => fetch(
            receiver.url + '/api/station-camera?feed=' + feed,
            {method:'POST', headers:{'Content-Type':'application/json',...headers}, body, duplex}),
    };
}

test('station camera and floor survive receiver restart while live alignment remains separate', async t => {
    const station = await stationFixture(t);
    assert.deepEqual(await station.get(), {pose:null});
    const save = await station.post(mobile);
    assert.equal(save.status,200);
    const saved = await save.json();
    assert.equal(saved.pose.sceneOffsetMs,-43);
    assert.deepEqual((await station.capture()).capture,floor);
    assert.deepEqual(await station.get('canon'),{pose:null});
    station.setLive(null);
    await station.restart();
    assert.deepEqual(await station.get(),saved);
    assert.deepEqual(await station.capture(),{enabled:true,capture:null,
        storedCapture:{session:floor.session,revision:8,points:floor.points,checkPoint:null,state:'complete',alignmentRequired:true}});
    const {sceneOffsetMs,...next} = mobile;
    assert.equal((await station.post({...next, eye:[0,2,4]})).status,200);
    assert.equal((await station.get()).pose.sceneOffsetMs,sceneOffsetMs);
    assert.equal((await station.post({...next, cameraId:'another lens'})).status,200);
    assert.equal((await station.get()).pose.sceneOffsetMs,undefined);
    assert.equal((await station.post({...next,cameraId:CANON_CAMERA_ID,sceneOffsetMs:0},{feed:'canon'})).status,200);
    assert.equal((await station.get('canon')).pose.sceneOffsetMs,0);
    assert.equal((await station.get()).pose.cameraId,'another lens');
    const newFloor = {...floor,session:'new-floor',revision:4};
    station.setLive(newFloor);
    assert.equal((await station.post({...next,cameraId:CANON_CAMERA_ID,session:newFloor.session},{feed:'canon'})).status,200);
    station.setLive(null);
    assert.equal((await station.capture()).storedCapture.session,newFloor.session);
    assert.equal((await station.get('canon')).pose.sceneOffsetMs,undefined);
    assert.equal((await station.post(next)).status,409);
});

test('station rejects malformed, oversized, cross-origin and stale-floor writes', async t => {
    const station = await stationFixture(t);
    assert.equal((await station.post(mobile)).status,200);
    const original = await readFile(path.join(station.stationRoot,'mobile.json'),'utf8');
    for (const [changes, status] of [
        [{sceneOffsetMs:-201},400], [{sceneOffsetMs:'23'},400], [{sceneOffsetMs:null},400],
        [{width:0},400], [{cameraId:''},400], [{up:[0,0,1]},400],
        [{session:'other-floor'},409], [{floor:{...floor,points:floor.points.slice().reverse()}},409],
    ]) {
        const response = await station.post({...mobile,...changes});
        assert.equal(response.status,status,await response.text());
    }
    assert.equal((await station.post(mobile,{feed:'../mobile'})).status,400);
    assert.equal((await station.post(mobile,{feed:'canon'})).status,400);
    assert.equal((await station.post(mobile,{headers:{Origin:'https://example.com'}})).status,403);
    assert.equal((await station.post(mobile,{headers:{'Sec-Fetch-Site':'cross-site'}})).status,403);
    assert.equal((await station.post(mobile,{headers:{'Content-Type':'text/plain'}})).status,415);
    assert.equal((await station.post(mobile,{body:'{'})).status,400);
    assert.equal((await station.post({...mobile,padding:'x'.repeat(9000)})).status,413);
    const stream = new ReadableStream({start(controller) {
        controller.enqueue(new Uint8Array(8200));
        controller.close();
    }});
    assert.equal((await station.post(null,{body:stream,duplex:'half'})).status,413);
    station.setLive({...floor,session:'new-floor',state:'reset',points:[]});
    assert.equal((await station.post(mobile)).status,409);
    assert.equal(await readFile(path.join(station.stationRoot,'mobile.json'),'utf8'),original);
});

test('concurrent saves expose complete profiles and preserve previously measured offsets', async t => {
    const station = await stationFixture(t);
    assert.equal((await station.post(mobile)).status,200);
    const {sceneOffsetMs,...candidate} = mobile;
    const writes = Array.from({length:12},(_,i) => station.post({...candidate,eye:[0,i+2,4]}));
    const reads = Array.from({length:18},() => station.get());
    for (const response of await Promise.all(writes)) {
        assert.equal(response.status,200);
        assert.equal((await response.json()).pose.sceneOffsetMs,sceneOffsetMs);
    }
    for (const {pose} of await Promise.all(reads)) {
        assert.ok(pose.eye[1]>=1 && pose.eye[1]<=13);
        assert.equal(pose.sceneOffsetMs,sceneOffsetMs);
    }
    assert.deepEqual(await readdir(station.stationRoot),['mobile.json']);
});

test('calibration save falls back locally with explicit feedback when offline', async t => {
    let local = JSON.stringify(mobile);
    t.mock.method(globalThis,'fetch',async()=>{throw Error('offline');});
    const previous = Object.getOwnPropertyDescriptor(globalThis,'localStorage');
    Object.defineProperty(globalThis,'localStorage',{configurable:true,value:{getItem:()=>local,setItem:(_,value)=>{local=value;}}});
    t.after(() => previous ? Object.defineProperty(globalThis,'localStorage',previous) : delete globalThis.localStorage);
    const {sceneOffsetMs,...pose} = mobile;
    const outcome = await saveStationCamera({id:'mobile',poseKey:'mobile'},pose,floor,mobile.cameraId);
    assert.deepEqual(outcome,{saved:true,message:'Uloženo jen v tomto prohlížeči.'});
    assert.equal(JSON.parse(local).sceneOffsetMs,sceneOffsetMs);
});
