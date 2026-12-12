import assert from 'node:assert/strict';
import test from 'node:test';
import {CameraSceneSync, usableDepthPose, bodySample} from '../tools/scene-observer/camera-scene-sync.mjs';

test('body follows the exposure between real samples without crossing a reset or tracking gap',()=>{
    const frame=(session,t,y)=>({session,sampledAt:t,state:{head:{position:[0,y,0]}}});
    const a=frame('a',1000,1.5),b=frame('a',1060,1.2);
    assert.deepEqual(bodySample(a,b,1030),{sampledAt:1030,position:[0,1.35,0]});
    for (const other of [null,frame('b',1060,1.2),frame('a',1200,1.2),frame('a',1060,.3)])
        assert.equal(bodySample(a,other,1030).sampledAt,1000);
    for (const t of [null,990])assert.equal(bodySample(a,b,t).sampledAt,1000);
    assert.deepEqual(bodySample(a,b,1070),{sampledAt:1060,position:[0,1.2,0]});
    assert.equal(bodySample(null,null,null).position,undefined);
});

test('a late next image does not hide a better, already available one',()=>{
    const sync=new CameraSceneSync(), released=[];
    for (const t of [900,960,1030]) sync.push({captureAt:t,release:()=>released.push(t)},1050);
    const frame=sync.takeFor(920,false,-80,890);
    assert.equal(frame.captureAt,960);
    assert.deepEqual(released,[900]);
    assert.equal(sync.takeFor(923,false,-80,960),null);
    assert.equal(sync.takeFor(939,false,-80,960).captureAt,1030);
    sync.push({captureAt:1070},1100);
    assert.equal(sync.takeFor(991,false,-80,1072),null);
    sync.clear();
});

test('a clocked recovery holds future exposures even after 250 ms of lost matches',()=>{
    const sync=new CameraSceneSync();
    sync.push({captureAt:1000},1010);
    assert.equal(sync.takeFor(880,true,-80),null);
    assert.equal(sync.takeFor(915,true,-80).captureAt,1000);
    sync.push({captureAt:1040},1050);
    assert.equal(sync.takeFor(null,false,-80),null);
    assert.equal(sync.takeFor(null,true,-80).captureAt,1040);
});

test('timing reserve grows with Wi-Fi variation and disappears on a stable stream',()=>{
    const sync=new CameraSceneSync();
    function feed(t,age) {
        sync.push({captureAt:t},t+age);
        sync.releaseThrough(t+age,30,-80,33);
        sync.takeLatest();
    }
    for(let i=0;i<100;i++)feed(i*40,60);
    assert.equal(sync.cameraJitter,0);
    const regular=sync.targetDelay;
    for(let i=100;i<200;i++)feed(i*40,i%2?78:42);
    assert.ok(sync.targetDelay>regular+10&&sync.targetDelay<regular+23);
    for(let i=200;i<400;i++)feed(i*40,60);
    assert.ok(Math.abs(sync.targetDelay-regular)<1);
    sync.push({captureAt:20000},20110);
    assert.equal(sync.cameraAge,110);assert.equal(sync.cameraJitter,0);
    sync.clear();assert.equal(sync.targetDelay,120);
});

test('depth remains stable for deliberately buffered, aligned exposures only',()=>{
    assert.ok(usableDepthPose(100,5,false,null,null,null));
    assert.ok(!usableDepthPose(100,5,false,120,0,4));
    assert.ok(usableDepthPose(270,7,true,12,24,6));
    assert.ok(!usableDepthPose(270,7,false,12,24,6));
    assert.ok(!usableDepthPose(270,7,true,-48,32,6));
    assert.ok(!usableDepthPose(270,7,true,12,24,null));
    assert.ok(!usableDepthPose(270,Infinity,true,0,0,0));
    assert.ok(!usableDepthPose(450,4,true,2,6,4));
});
