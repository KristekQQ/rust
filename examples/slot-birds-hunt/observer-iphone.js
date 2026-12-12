import {floorPrompt} from './observer-floor.js';
import {normalizeExternalCamera} from '/tools/scene-observer/external-camera-gltf.mjs';
import {cameraViewport,personFrameReadback,matchesCameraAspect,TV_ASPECT} from '/tools/scene-observer/external-camera-viewport.mjs';
import {CameraSceneSync,MatteDebounce,usableDepthPose,MAX_SYNC_SKEW_MS} from '/tools/scene-observer/camera-scene-sync.mjs';
import {PersonFrameSource,torsoDepthPlane} from '/tools/scene-observer/person-depth.mjs';

export async function iphoneView(engine,canvas,{standby=false}={}) {
    const sync=new CameraSceneSync(), matte=new MatteDebounce();
    const controls=document.createElement('div');
    controls.id='iphone-info';
    function slider(name,value){
        const row=document.createElement('label');
        const range=document.createElement('input'),readout=document.createElement('output');
        range.type='range';range.min='0';range.max='100';range.value=value;
        readout.textContent=value+' %';
        range.addEventListener('input',()=>{readout.textContent=range.value+' %';});
        row.append(name+' ',range,' ',readout);
        controls.append(row);
        return range;
    }
    const raw=slider('Obraz z kamery',0), person=slider('Osoba',100);
    const room=document.createElement('img');
    room.alt='';
    room.id='room-preview';
    document.body.append(room);
    function showRoom(){
        room.style.opacity=Number(raw.value)/100;
        if(active && Number(raw.value)>0 && !document.hidden){
            if(!room.hasAttribute('src'))room.src='/camera/mobile/live';
        }else room.removeAttribute('src');
    }
    raw.addEventListener('input',showRoom);
    document.addEventListener('visibilitychange',showRoom);
    const guide=document.querySelector('#floor-guide');
    function showFloor(floor){
        guide.style.display='none';
        if(!active || floor?.session!==config.pose.session || floor.points.length!==4)return;
        const points=floor.points.map(p=>engine.worldToScreen(p));
        if(points.some(p=>!p))return;
        const vertices=points.map(([x,y])=>[x*1280,y*720].join(','));
        const [sides,front]=guide.querySelectorAll('polyline');
        sides.setAttribute('points',[vertices[1],vertices[2],vertices[3],vertices[0]].join(' '));
        front.setAttribute('points',vertices.slice(0,2).join(' '));
        guide.querySelector('g').setAttribute('stroke-dasharray',floor.aligned?'none':'9 5');
        guide.style.display='block';
    }
    const label=document.createElement('output');
    controls.append(label);document.body.append(controls);
    let config={clock:null}, camera, active=false, displayed=null, interval, uploads=0;
    async function refresh(){
        const response=await fetch('/camera/config',{cache:'no-store',signal:AbortSignal.timeout(2500)});
        if(!response.ok)throw Error('iPhone station unavailable');
        const next=await response.json();
        const pose=normalizeExternalCamera(next.pose);
        if(next.cameraId!==next.pose.cameraId || !matchesCameraAspect(next.width,next.height,pose.aspect))
            throw Error('Check iPhone lens and orientation');
        config=next;
        camera={...pose,...cameraViewport(pose,TV_ASPECT),sourceAspect:pose.aspect};
    }
    // Let the station arm the recorder before a calibrated phone comes online.
    // No camera frame or recording is accepted until refresh succeeds.
    if(!standby)await refresh();
    const source=new PersonFrameSource(new URL('/camera/mobile/frame',location.href),
        (width,height,rgba,{captureAt,coverage},release)=>{
            if(!active)return false;
            return sync.push({width,height,rgba,captureAt,coverage,release},Date.now());
        },({width,height,cameraId})=>cameraId===config.pose.cameraId && matchesCameraAspect(width,height,camera.sourceAspect)
            ? personFrameReadback(width,height,camera) : null);
    let tracking=null, lastPlane=null, lastMatch=-Infinity, lastUpload=-Infinity;
    let previousStamp=null,sourcePeriod=0,arrivalAge=0,emptySince=null,anchor=null;
    function arrive(state){
        const span=state.sampledAt-previousStamp;
        if(previousStamp!==null && span>0 && span<=200)
            sourcePeriod=sourcePeriod ? .9*sourcePeriod+.1*span : span;
        previousStamp=state.sampledAt;
        if(config.clock)arrivalAge=Math.max(0,Date.now()-config.clock.offset-state.sampledAt);
    }
    function reset(){
        tracking=lastPlane=previousStamp=emptySince=anchor=null;
        sourcePeriod=arrivalAge=0;
        lastMatch=lastUpload=-Infinity;
        sync.clear();matte.clear();displayed=null;
        engine.setPersonLayer(0,0);
    }
    function select(on){
        active=on;
        controls.hidden=!active;
        showRoom();
        guide.style.display='none';
        canvas.classList.toggle('iphone',active);
        clearInterval(interval);
        source.stop();reset();
        if(!on)return;
        const apply=()=>engine.setFixedCamera(camera.eye,camera.forward,camera.up,camera.yfov,camera.aspect);
        let started=false;
        const connect=()=>{
            apply();
            if(!started){source.start();started=true;}
        };
        const retry=async()=>{
            try {await refresh();if(active && interval===id)connect();}
            catch(error){if(active && interval===id){config.clock=null;label.textContent=error.message;}}
        };
        const id=interval=setInterval(retry,3000);
        if(camera)connect();
        else {label.textContent='Čekám na iPhone';void retry();}
    }
    const playoutDelay=()=>Math.min(300,sync.targetDelay+34);
    function cursor(latest){
        if(!active || !latest || !config.clock || !Number(person.value))return undefined;
        const now=Date.now(),offset=config.clock.offset;
        if(!sync.active(now))return undefined;
        const shift=config.pose.sceneOffsetMs??-80;
        sync.releaseThrough(now,arrivalAge,shift,sourcePeriod);
        // Birds already interpolates an available pair in JS. The shared
        // release boundary includes extra lookahead for Neon's Rust queue.
        // Unlike deferred publication, continuous interpolation can outrun
        // a late phone image. Keep one extra camera frame in reserve.
        return now-offset-playoutDelay();
    }
    function draw(state,trackingAt){
        if(!active || !camera)return false;
        const now=Date.now(),clock=config.clock;
        const sceneTime=state && clock ? state.sampledAt+clock.offset : null;
        const shift=config.pose.sceneOffsetMs??-80;
        const ready=sync.active(now);
        const allowDegraded=sceneTime===null || now-lastMatch>250;
        const frame=ready ? sync.takeFor(sceneTime,allowDegraded,shift,displayed) : null;
        if(frame){
            try{
                // Short segmentation dropouts shouldn't punch a hole in a recording.
                if(frame.coverage>.001)emptySince=null;
                else emptySince??=frame.captureAt;
                if(matte.accept(frame.coverage,frame.captureAt) &&
                    (displayed===null || emptySince===null || frame.captureAt-emptySince>=300)){
                    engine.setPersonFrame(frame.width,frame.height,new Uint8Array(frame.rgba.buffer,frame.rgba.byteOffset,frame.rgba.byteLength));
                    displayed=frame.captureAt;
                    anchor=clock ? displayed+shift-clock.offset : null;
                    tracking=null;
                    lastUpload=now;
                    uploads++;
                }
            }finally{frame.release?.();}
        }
        showFloor(state?.floor);
        const aligned=state?.floor?.aligned && state.floor.session===config.pose.session;
        const skew=displayed!==null && sceneTime!==null ? sceneTime-displayed-shift : null;
        const matched=ready && Number.isFinite(skew) && Math.abs(skew)<=MAX_SYNC_SKEW_MS;
        if(matched)lastMatch=now;
        const visible=displayed!==null && now-lastUpload<1000 && Number(person.value)>0;
        if(!visible || !aligned || !clock || now-lastUpload>300)tracking=null;
        else if(matched && !tracking)tracking=trackingAt(anchor);
        const body=tracking??state;
        const poseAt=body && clock ? body.sampledAt+clock.offset : null;
        const depth=visible && aligned && matched && usableDepthPose(now-poseAt,clock.bound,true,skew,sceneTime-poseAt,config.uncertainty)
            && torsoDepthPlane(camera,body.head.slice(12,15));
        if(depth)lastPlane=depth;
        if(!aligned || !visible || now-lastMatch>300)lastPlane=null;
        const [z,x,y]=lastPlane||[0,0,0];
        engine.setPersonLayer(z,visible?Number(person.value)/100:0,x,y);
        const prompt=state ? floorPrompt(state.floor,config.pose.session) : 'Čekám na brýle';
        const status=prompt || (!Number(person.value)?'Osoba vypnuta':!visible?'Čekám na iPhone':
            matched?'Rozdíl scéna − obraz '+Math.round(skew)+' ms':'Čekám na synchronizaci');
        const text='iPhone · '+status;
        if(label.textContent!==text)label.textContent=text;
        label.dataset.frames=uploads;
        label.title=Number.isFinite(skew) ?
            'Rozdíl scéna − obraz '+Math.round(skew)+' ms · stáří scény '+Math.round(now-sceneTime)+
            ' ms · iPhone '+Math.round(now-displayed)+' ms · vyrovnávací paměť '+Math.round(playoutDelay())+' ms' : '';
        return Boolean(visible && aligned && sceneTime && now-sceneTime<400 && now-lastMatch<250);
    }
    const age=state=>config.clock ? Date.now()-state.sampledAt-config.clock.offset : null;
    const uncertainty=()=>config.clock?.bound;
    return {select,arrive,cursor,draw,reset,age,uncertainty,get tracking(){return tracking;},get eye(){return camera?.eye;}};
}
