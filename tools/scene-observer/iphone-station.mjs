// Only created by the opt-in LAN gateway. The Quest receiver remains private.
import {createIphoneController} from './iphone-controller.mjs';
import {createIphoneFrames} from './iphone-matte.mjs';
import {createStationProfiles, readStationPoseBody} from './station-profile-store.mjs';
import {createRoundStore} from './round-store.mjs';

const floorFields = ['session','state','revision','alignmentRequired','points','checkPoint'];
const handFields = ['controllerRun','controllerSamples','controllerTargetCount'];
const pictureRoutes = new Map([
    ['/camera/mobile/frame','/frame'], ['/camera/mobile/person','/frame'],
    ['/camera/mobile/live','/raw.jpg'], ['/camera/mobile/still.jpg','/raw.jpg'],
]);
function publicFloor(item, local) {
    return item && Object.fromEntries(Object.entries(item).filter(([key]) =>
        floorFields.includes(key) || (local && handFields.includes(key))));
}

export function createIphoneStation({source, directory, recordingDir, port=19006, sceneOffsetMs=-80}) {
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw Error('Invalid iPhone feed port');
    if (!Number.isFinite(sceneOffsetMs) || Math.abs(sceneOffsetMs)>200) throw Error('Invalid camera time offset');
    const camera = new URL('http://127.0.0.1:'+port);
    const controller = createIphoneController(source,{camera});
    const frames = createIphoneFrames(camera);
    const record = recordingDir && createRoundStore(recordingDir);
    let liveFloor;
    const profiles = createStationProfiles(directory,()=>liveFloor);
    const timed = pose => pose && pose.cameraId === 'iphone-rear-1x'
        ? {...pose,sceneOffsetMs:pose.sceneOffsetMs ?? sceneOffsetMs} : null;
    async function read(path,origin) {
        const response = await fetch(new URL(path,origin),{signal:AbortSignal.timeout(2500), redirect:'error'});
        if(!response.ok)throw Error('Station source unavailable');
        return response.json();
    }
    async function handle(req,res,url,local) {
        const {pathname,searchParams:q}=url;
        const finish=status=>res.writeHead(status).end();
        const json=value=>res.writeHead(200,{'Content-Type':'application/json'}).end(req.method==='HEAD'?undefined:JSON.stringify(value));
        if(req.method==='POST'){
            if(!local)return finish(403);
            if(record && /^\/api\/round\/(begin|chunk|end)$/.test(pathname))return record(req,res,url);
            if(pathname!=='/api/station-camera')return finish(405);
            const input=await readStationPoseBody(req);
            if(q.get('feed')!=='mobile'||q.size!==1||input.cameraId!=='iphone-rear-1x')return finish(400);
            const data=await read('/api/calibration',source);
            liveFloor=data.capture??data.storedCapture;
            if(!liveFloor)return finish(409);
            return json({pose:timed(await profiles.save('mobile',input))});
        }
        if(pathname==='/api/station-camera'){
            const feed=q.get('feed');
            if(!['mobile','canon'].includes(feed)||q.size!==1)return finish(400);
            return json({pose:feed==='mobile'?timed(await profiles.pose('mobile')):null});
        }
        if(pathname==='/api/calibration'){
            const data=await read(pathname,source);
            return json({enabled:data.enabled,capture:publicFloor(data.capture,local),
                storedCapture:publicFloor(data.storedCapture??await profiles.floor(),local)});
        }
        const target=pathname.match(/^\/api\/controller-frames\/([0-7])$/);
        if(target){
            if(!local)return finish(403);
            const result=await controller.pair({index:Number(target[1]),run:q.get('run'),session:q.get('session')});
            if(result.status!==200)return finish(result.status);
            res.writeHead(200,{'Content-Type':'image/jpeg','X-Camera-Id':result.cameraId,'X-Pair-Delta-Ms':String(result.deltaMs)});
            return res.end(req.method==='HEAD'?undefined:result.bytes);
        }
        if(pathname==='/camera/mobile/status')return json(await read('/status',camera));
        const picture=pictureRoutes.get(pathname);
        if(picture){
            if(picture==='/raw.jpg'&&!local)return finish(403);
            const after=q.get('after')??'-1';
            if(!/^(?:-1|\d{1,15})$/.test(after))return finish(400);
            const packed=pathname.endsWith('/frame')&&q.get('packed')==='1';
            return frames(req,res,packed?'/packed':picture,pathname.endsWith('/person')||pathname.endsWith('/live'),Number(after));
        }
        return finish(404);
    }
    return {handle,close:()=>controller.close()};
}
