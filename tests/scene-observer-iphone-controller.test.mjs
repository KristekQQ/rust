import {createIphoneController} from '../tools/scene-observer/iphone-controller.mjs';
import {WebSocketServer} from 'ws';
import {setTimeout as wait} from 'node:timers/promises';
import {once} from 'node:events';
import assert from 'node:assert/strict';
const wss=new WebSocketServer({host:'127.0.0.1',port:0});await once(wss,'listening');
let ready=0, seq=0, offline=false, mismatch=false;
wss.on('connection',ws=>{
  let active=false;
  ws.on('message',d=>{
    if(JSON.parse(d).type==='ready'){
      ready++;
      if(ready===1){ws.send(JSON.stringify({type:'session'}));return;}
      active=true;
    }
    if(!active)return;
    const sampledAt=Date.now(),m=Buffer.from(JSON.stringify({sampledAt,sourceSampledAt:sampledAt+345,clockUncertaintyMs:4}));
    const b=Buffer.alloc(m.length+4);b.writeUInt32LE(m.length);m.copy(b,4);ws.send(b);
  });
});
let capture={session:'test',state:'complete',alignmentRequired:false,controllerRun:'old',controllerSamples:Array(8).fill({sampledAt:1}),controllerTargetCount:8};
let stamp=0;
const request=async url=>{
  if(url.pathname==='/api/calibration')return offline?new Response(null,{status:503}):Response.json({capture});
  if(url.pathname==='/raw.jpg'){
    seq++;stamp=Date.now()-55;
    return new Response('fixtureJPEG',{headers:{'content-type':'image/jpeg','x-camera-id':'iphone-rear-1x','x-frame-sequence':String(seq),'x-capture-time-ms':String(stamp)}});
  }
  return Response.json({sequence:seq+Number(mismatch),capturedAt:stamp,timing:{clockBoundMs:15}});
};
const c=createIphoneController('http://127.0.0.1:'+wss.address().port,{request});
try{
  await wait(450);assert.equal(seq,0);
  capture={...capture,controllerRun:'now',controllerSamples:[]};await wait(700);assert.ok(ready>=2);
  const pair=index=>c.pair({index,run:'now',session:'test'});
  for(let n=0;n<8;n++){
    capture.controllerSamples.push({sampledAt:Date.now()+345});await wait(650);
    const r=await pair(n);assert.equal(r.status,200);assert.ok(Math.abs(r.deltaMs)<100);
  }
  assert.equal((await c.pair({index:1,run:'wrong',session:'test'})).status,409);
  capture={...capture,controllerRun:'new',controllerSamples:[]};mismatch=true;await wait(650);
  capture.controllerSamples.push({sampledAt:Date.now()+345});await wait(600);
  assert.notEqual((await c.pair({index:0,run:'new',session:'test'})).status,200);
  offline=true;await wait(1900);const stopped=seq;await wait(450);assert.equal(seq,stopped);
  console.log('PASS session change, 8/8, stale run, wrong frame sequence, lease expiry');
}finally{c.close();wss.close()}
