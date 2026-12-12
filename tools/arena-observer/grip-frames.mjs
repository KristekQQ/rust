import {resolve,dirname} from 'node:path';

// Reuse station pairing with the Birds publisher's clock and floor stream.
export async function gripFrames(root,profile,readFloor,readClock){
    const shared=name=>import(resolve(root,'tools/scene-observer',name+'.mjs'));
    const {createControllerFramePairer}=await shared('controller-frames');
    const {createStationProfiles,readStationPoseBody}=await shared('station-profile-store');
    const profiles=createStationProfiles(dirname(profile),()=>{const f=readFloor();return f?.aligned?{...f,state:'complete'}:null;});
    let active;
    const pairer=createControllerFramePairer({
        calibration:{read(){
            const f=readFloor();
            if(!f?.controllerRun || !f.controllerSamples || f.captured!==f.total)return null;
            if(f.controllerSamples.length<f.controllerTargetCount)active=f.controllerRun;
            return active===f.controllerRun?f:null;
        }},
        nativeBridge:{normalizeTimestamp(sample){
            const clock=readClock();
            if(!clock || Date.now()-clock.at>60000 || !Number.isFinite(sample))return null;
            return {sampledAt:sample+clock.offset,clockUncertaintyMs:clock.bound};
        }},
        stillUrl:'http://127.0.0.1:19006/raw.jpg',
        async fetchImpl(url,options){
            const [r,info]=await Promise.all([fetch(url,options),fetch(new URL('/status',url),options).then(r=>r.json())]);
            const bound=info.timing?.clockBoundMs;
            if(r.status===200 && (r.headers.get('x-camera-id')!=='iphone-rear-1x' ||
                !Number.isFinite(bound) || bound>35 || Number(r.headers.get('x-frame-sequence'))!==info.sequence ||
                Number(r.headers.get('x-capture-time-ms'))!==info.capturedAt)){
                await r.body?.cancel();return new Response(null,{status:204});
            }
            return r;
        }
    });
    return async(req,res,url)=>{
        if(url.pathname==='/api/station-camera'){
            if(req.headers.origin!==url.origin || url.searchParams.get('feed')!=='mobile' || !readFloor()?.aligned)
                return res.writeHead(403).end();
            const input=await readStationPoseBody(req);
            if(input.cameraId!=='iphone-rear-1x')return res.writeHead(400).end();
            const pose=await profiles.save('mobile',{...input,sceneOffsetMs:-80});
            return res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify({pose}));
        }
        const target=url.pathname.match(/^\/api\/controller-frames\/([0-7])$/);
        if(!target)return res.writeHead(404).end();
        const q=url.searchParams;
        const result=await pairer.pair({index:Number(target[1]),run:q.get('run'),session:q.get('session')});
        if(result.status!==200)return res.writeHead(result.status).end();
        res.writeHead(200,{'Content-Type':'image/jpeg','X-Camera-Id':result.cameraId,'X-Pair-Delta-Ms':String(result.deltaMs)});
        res.end(result.bytes);
    };
}
