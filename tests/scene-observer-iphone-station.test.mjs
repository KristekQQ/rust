import test from 'node:test';
import assert from 'node:assert/strict';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {mkdtemp,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {createLanViewer} from '../tools/scene-observer/lan-viewer.mjs';
import {createIphoneStation} from '../tools/scene-observer/iphone-station.mjs';
import {createObserverServer} from '../tools/scene-observer/server.mjs';

const floor={session:'test-floor',revision:2,state:'complete',alignmentRequired:false,
    points:[[-1,0,-1],[1,0,-1],[1,0,1],[-1,0,1]],privateData:'hidden'};
const phone={cameraId:'iphone-rear-1x',session:floor.session,eye:[0,1,4],forward:[0,0,-1],
    up:[0,1,0],width:432,height:768,fy:610,floor};

test('iPhone station pairs, routes calibrated views and shares only the latest cutout',async t=>{
    const temp=await mkdtemp(path.join(tmpdir(),'iphone-observer-'));
    const upstream=await createObserverServer({port:0,stationRoot:path.join(temp,'android'),
        calibration:{read:()=>floor,close(){}}});
    const routes=[];
    const feed=createServer((req,res)=>{
        const route=req.url.split('?')[0];routes.push(route);
        if(route==='/status')return res.end(JSON.stringify({cameraId:phone.cameraId,sequence:7}));
        res.writeHead(200,{'Content-Type':'application/x-neon-matte','X-Capture-Time-Ms':String(Date.now()),
            'X-Camera-Id':phone.cameraId,'X-Frame-Sequence':'7','X-Clock-Bound-Ms':'unknown'}).end('packed matte');
    });
    feed.listen(0,'127.0.0.1');await once(feed,'listening');
    const gateway=await createLanViewer({host:'127.0.0.1',port:0,upstream:upstream.url,
        iphoneStation:path.join(temp,'iphone'),iphonePort:feed.address().port,recordingDir:path.join(temp,'videos')});
    t.after(async()=>{
        await gateway.close();await upstream.close();feed.closeAllConnections();feed.close();
        await rm(temp,{recursive:true,force:true});
    });
    const origin=new URL(gateway.url).origin;
    const pair=await fetch(gateway.url,{redirect:'manual'});
    const cookie=pair.headers.get('set-cookie').split(';')[0];
    const get=route=>fetch(origin+route,{headers:{cookie}});
    const save=(pose,from=origin)=>fetch(origin+'/api/station-camera?feed=mobile',
        {method:'POST',headers:{cookie,origin:from,'Content-Type':'application/json'},body:JSON.stringify(pose)});
    const view=await get('/observer');
    assert.equal(view.status,200);
    assert.match(view.url,/feed=mobile&iphone=1&operator=1&record=1/);
    const calibration=await get('/tools/scene-observer/calibrate.html?feed=mobile');
    assert.equal(calibration.status,200);assert.match(calibration.url,/iphone=1/);
    for(const name of ['external-camera-feed.mjs','person-depth.mjs','camera-scene-sync.mjs','round-recorder.mjs',
        'calibration-controller-ui.mjs','calibration-spatial-ui.mjs','calibrate.mjs']){
        const js=await get('/tools/scene-observer/'+name);
        assert.equal(js.status,200,name);assert.match(js.headers.get('content-type'),/javascript/);
    }
    assert.equal((await get('/tools/scene-observer/iphone-camera/server.mjs')).status,404);
    assert.equal((await fetch(origin+'/camera/mobile/frame')).status,401);
    assert.equal((await fetch(origin+'/api/round/begin',{method:'POST',headers:{origin}})).status,403);
    assert.equal((await save(phone,'http://other.invalid')).status,403);
    assert.equal((await save({...phone,cameraId:'browser-rear-1x'})).status,400);
    assert.equal((await save({...phone,session:'old',floor:undefined})).status,409);
    assert.equal((await (await save(phone)).json()).pose.sceneOffsetMs,-80);
    assert.equal((await (await save({...phone,sceneOffsetMs:0})).json()).pose.sceneOffsetMs,0);
    assert.equal((await (await get('/api/station-camera?feed=mobile')).json()).pose.sceneOffsetMs,0);
    assert.equal((await (await get('/api/calibration')).json()).capture.privateData,undefined);
    assert.equal((await (await fetch(upstream.url+'/api/station-camera?feed=mobile')).json()).pose,null);
    assert.equal((await get('/camera/mobile/frame?after=bad')).status,400);
    const pairFrames=await Promise.all([get('/camera/mobile/frame?packed=1'),get('/camera/mobile/frame?packed=1')]);
    for(const f of pairFrames){
        assert.equal(f.headers.get('x-clock-bound-ms'),'unknown');
        assert.equal(f.headers.get('x-frame-sequence'),'7');assert.equal(await f.text(),'packed matte');
    }
    assert.deepEqual(routes,['/packed']);
});

test('a remote viewer cannot request room video, saves or controller stills via query flags',async t=>{
    const station=createIphoneStation({source:'http://127.0.0.1:1',directory:'unused',recordingDir:'unused'});
    t.after(()=>station.close());
    for(const pathname of ['/camera/mobile/live','/camera/mobile/still.jpg','/api/controller-frames/0','/api/round/begin','/api/station-camera']){
        const method=pathname.startsWith('/api/round')||pathname==='/api/station-camera'?'POST':'GET';
        let code;
        const res={writeHead(status){code=status;return this;},end(){}};
        await station.handle({method},res,new URL(pathname+'?operator=1','http://localhost'),false);
        assert.equal(code,403,pathname);
    }
});
