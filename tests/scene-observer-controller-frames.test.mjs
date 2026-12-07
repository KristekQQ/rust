import test from 'node:test';
import assert from 'node:assert/strict';
import {WebSocketServer} from 'ws';
import {createControllerFramePairer} from '../tools/scene-observer/controller-frames.mjs';
import {createObserverServer} from '../tools/scene-observer/server.mjs';

const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
const mcv2=(stamp,key=false)=>{const payload=Buffer.from(key?[0,0,1,0x65]:[0,0,1,0x41]),packet=Buffer.alloc(16+payload.length);packet.write('MCV2');packet.writeUInt16BE(640,4);packet.writeUInt16BE(960,6);packet.writeDoubleBE(stamp,8);payload.copy(packet,16);return packet;};

test('armed still capture pairs the closest mobile image to the normalized Quest sample',async t=>{
    let reads=0;
    const calibration={read:()=>({state:'complete',session:'floor-1',controllerRun:'run-1',controllerSamples:[{world:[1,2,3],sampledAt:2100}]})};
    const pairer=createControllerFramePairer({calibration,nativeBridge:{normalizeTimestamp:()=>({sampledAt:1000,clockUncertaintyMs:2})},stillUrl:'http://camera/still.jpg',fetchImpl:async url=>{
        reads++;assert.equal(url,'http://camera/still.jpg');
        return new Response(Buffer.from('jpeg'),{headers:{'content-type':'image/jpeg','X-Capture-Time-Ms':'1040','X-Camera-Id':'phone-7'}});
    }});
    t.after(()=>pairer.close());
    assert.deepEqual(pairer.arm(),{armed:true,buffered:0});
    let matched={status:425};
    for(let i=0;i<30&&matched.status!==200;i++){await wait(10);matched=await pairer.pair({index:0,run:'run-1',session:'floor-1'});}
    assert.equal(matched.status,200);assert.equal(matched.cameraId,'phone-7');assert.equal(matched.deltaMs,40);assert.equal(matched.bytes.toString(),'jpeg');assert.ok(reads>0);
});

test('pairing rejects a changed floor session, excessive clock uncertainty and unmatched image',async t=>{
    let uncertainty=1;
    const pairer=createControllerFramePairer({calibration:{read:()=>({state:'complete',session:'floor-1',controllerRun:'run-1',controllerSamples:[{world:[0,0,0],sampledAt:2000}]})},nativeBridge:{normalizeTimestamp:()=>({sampledAt:1000,clockUncertaintyMs:uncertainty})},fetchImpl:async()=>new Response(Buffer.from('jpeg'),{headers:{'content-type':'image/jpeg','X-Capture-Time-Ms':'1200','X-Camera-Id':'phone-7'}})});
    t.after(()=>pairer.close());pairer.arm();
    for(let i=0;i<20&&pairer.buffered===0;i++)await wait(10);
    assert.equal((await pairer.pair({index:0,run:'run-1',session:'other'})).status,409);
    uncertainty=30;assert.equal((await pairer.pair({index:0,run:'run-1',session:'floor-1'})).status,503);
    uncertainty=1;const unmatched=await pairer.pair({index:0,run:'run-1',session:'floor-1'});assert.equal(unmatched.status,425);assert.equal(unmatched.retry,true);
});

test('samples several seconds apart are paired during the run and survive until later retrieval',async t=>{
    const capture={session:'floor-2',controllerRun:'run-2',state:'active',controllerSamples:[]};let frameCount=0;
    const pairer=createControllerFramePairer({calibration:{read:()=>capture},nativeBridge:{normalizeTimestamp:stamp=>({sampledAt:stamp,clockUncertaintyMs:1})},fetchImpl:async()=>{
        frameCount++;return new Response(Buffer.from('still-'+frameCount),{headers:{'content-type':'image/jpeg','X-Capture-Time-Ms':String(Date.now()),'X-Camera-Id':'phone-9'}});
    }});
    t.after(()=>pairer.close());pairer.arm();
    capture.controllerSamples.push({world:[0,0,0],sampledAt:Date.now()});
    for(let i=0;i<30&&!((await pairer.pair({index:0,run:'run-2',session:'floor-2'})).status===200);i++)await wait(20);
    await wait(1800);
    capture.controllerSamples.push({world:[1,0,0],sampledAt:Date.now()});
    await wait(120);
    capture.controllerSamples.push(...Array.from({length:3},(_,i)=>({world:[i,1,0],sampledAt:Date.now()+i*20})));
    capture.state='complete';
    await wait(250);
    const first=await pairer.pair({index:0,run:'run-2',session:'floor-2'}),second=await pairer.pair({index:1,run:'run-2',session:'floor-2'});
    assert.equal(first.status,200);assert.equal(second.status,200);assert.ok(frameCount>10);
});

test('eight-target run keeps pairing beyond the fifth target and returns the held-out still',async t=>{
    const capture={session:'floor-8',controllerRun:'run-8',state:'complete',controllerTargetCount:8,controllerSamples:[]};
    const pairer=createControllerFramePairer({calibration:{read:()=>capture},nativeBridge:{normalizeTimestamp:stamp=>({sampledAt:stamp,clockUncertaintyMs:1})},fetchImpl:async()=>
        new Response(Buffer.from('still'),{headers:{'content-type':'image/jpeg','X-Capture-Time-Ms':String(Date.now()),'X-Camera-Id':'phone-8'}})});
    t.after(()=>pairer.close());
    pairer.arm();
    const pair=index=>pairer.pair({index,run:capture.controllerRun,session:capture.session});
    async function waitForMatch(index){
        let result;
        for(let i=0;i<50;i++){
            result=await pair(index);
            if(result.status===200)return;
            await wait(20);
        }
        assert.equal(result.status,200,result.error);
    }
    const addSample=()=>capture.controllerSamples.push({world:[0,1,0],sampledAt:Date.now()});
    while(capture.controllerSamples.length<5)addSample();
    await waitForMatch(4);
    await wait(2100);
    assert.equal((await pair(7)).status,425);
    while(capture.controllerSamples.length<8)addSample();
    await waitForMatch(7);
    assert.deepEqual(await Promise.all([5,6,7,8].map(async index=>(await pair(index)).status)),[200,200,200,400]);
});

test('controller frame endpoint recognizes the last index of the current run',async t=>{
    const capture={session:'floor',controllerRun:'run',state:'complete',controllerTargetCount:8,
        controllerSamples:[{world:[0,1,0],sampledAt:1000}]};
    const observer=await createObserverServer({port:0,calibration:{read:()=>capture,close(){}}});
    t.after(()=>observer.close());
    const get=index=>fetch(`${observer.url}/api/controller-frames/${index}?run=run&session=floor`);
    assert.equal((await get(7)).status,425);
    assert.equal((await get(8)).status,400);
    delete capture.controllerTargetCount;
    assert.equal((await get(4)).status,425);
    assert.equal((await get(5)).status,400);
});

test('MCV2 stream timestamps choose the nearest decoded color frame and retain its GOP',async t=>{
    const stream=new WebSocketServer({port:0,host:'127.0.0.1'});await new Promise(resolve=>stream.once('listening',resolve));
    const target=Date.now();let decodeCalls=0;
    stream.on('connection',socket=>setTimeout(()=>{socket.send(mcv2(target-90,true));socket.send(mcv2(target-20));socket.send(mcv2(target+20));},25));
    const capture={session:'floor-video',controllerRun:'run-video',controllerSamples:[{world:[0,0,0],sampledAt:target}]};
    const pairer=createControllerFramePairer({calibration:{read:()=>capture},nativeBridge:{normalizeTimestamp:stamp=>({sampledAt:stamp,clockUncertaintyMs:1})},videoUrl:`ws://127.0.0.1:${stream.address().port}`,pyavPython:'mock',fetchImpl:async()=>new Response(null,{status:404}),decodeClip:async({packets,target:sampleAt})=>{
        decodeCalls++;const nearest=packets.reduce((best,p)=>Math.abs(p.stamp-sampleAt)<Math.abs(best.stamp-sampleAt)?p:best,packets[0]);return {stamp:nearest.stamp,bytes:Buffer.from('decoded-color')};
    }});
    t.after(async()=>{pairer.close();await new Promise(resolve=>stream.close(resolve));});pairer.arm();
    let result={status:425};for(let i=0;i<60&&result.status!==200;i++){await wait(25);result=await pairer.pair({index:0,run:'run-video',session:'floor-video'});}
    assert.equal(result.status,200);assert.equal(result.cameraId,'browser-rear-1x');assert.equal(result.deltaMs,-20);assert.equal(result.bytes.toString(),'decoded-color');assert.equal(decodeCalls,1);
});
