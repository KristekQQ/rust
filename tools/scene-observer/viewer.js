import {installRoundRecorder,mixedRoundIssue,playerMatteAt} from './round-recorder.mjs';
import {BIRD_FLIGHTS,FEATHER_SPECIES} from '../../examples/neon-arena/bird-flight.js';
import {createArenaCabinet} from '../../examples/neon-arena/cabinet.js';
import {installAudioControls} from '../../examples/shared/audio-controls.js';
import {initEngine} from '../../js/engine.js';
import {WireCache,decodePacket,decodeRecording} from './protocol.mjs';
import {createHelmet,createNativeSwords} from './scene.js';
import {decodeByteDelta,isByteDelta} from './byte-delta.mjs';
import {InterpolationCadence} from './interpolation-policy.mjs';
import {SceneInbox,canReuseSceneAssets} from './scene-inbox.mjs';
import {PersonFrameSource,torsoDepthPlane} from './person-depth.mjs';
import {normalizeExternalCamera} from './external-camera-gltf.mjs';
import {stationOperator,externalCameraFeed,LEGACY_MOBILE_CAMERA_ID,readCameraStatus} from './external-camera-feed.mjs';
import {cameraViewport,matchesCameraAspect,personFrameReadback,TV_ASPECT} from './external-camera-viewport.mjs';
import {BladeExposure,CameraSceneSync,MatteDebounce,MAX_SYNC_SKEW_MS,playbackServerTime,usableDepthPose,bodySample} from './camera-scene-sync.mjs';
const params=new URLSearchParams(location.search),canvas=document.querySelector('canvas'),veil=document.querySelector('#veil');
const externalFeed=externalCameraFeed(params.get('feed'));
// Mobile external-camera views use the calibrated 16:9 presentation by default.
const tvMode=externalFeed.id==='mobile';
const caption=document.querySelector('#caption'),guide=document.querySelector('#floor-guide');
let engine,helmet,socket,session=null,pending=null,initializing=false,closed=false,replay=null;
let requestedSession=null,initRequest=0,transportBase=null,fatalError=null,appliedWireSequence=0n,appliedRevisions=null;
let inbox=new SceneInbox(),firstSnapshot=false,reconnectTimer=null,lastMessageAt=0;
let cadence=new InterpolationCadence();
const PLAYBACK_DELAY_MS=50,PLAYBACK_EXTRAPOLATION_MS=80;
let playbackMetadata=[],playbackState=null;
let waitingScene=null,lastEnqueuedMeta=null,clockedPlayback=false,questArrivalAge=0;
let previousSourceTime=null,sourcePeriod=0;
let deferredAck=null;
const cameraSync=new CameraSceneSync();
const bladeExposure=new BladeExposure();
let pinnedExposure=null,collectingBlades=false;
function pinBlades(at,collect=false){
    if(at===pinnedExposure && collect===collectingBlades)return;
    engine?.setBladeExposure?.(at,collect);
    pinnedExposure=at;
    collectingBlades=collect;
}
const matteDebounce=new MatteDebounce();
let syncMetrics=null,lastPlayerAt=-Infinity;
let lastMatchAt=-Infinity,firstTimedMatteAt=-Infinity,unclockedMatte=null;
function clearCameraSync(){
    lastPlayerAt=-Infinity;
    bladeExposure.reset();pinBlades(null);
    cameraSync.clear();lastMatchAt=-Infinity;firstTimedMatteAt=-Infinity;
    unclockedMatte?.release?.();unclockedMatte=null;
}
const bufferedPlayback=()=>requestedScene&&!replay;
const sourceTime=meta=>meta.sourceSampledAt??meta.sampledAt;
function presentPlaybackMetadata(state){
    const presented=BigInt(state.sequence);
    while(playbackMetadata.length&&playbackMetadata[0].sequence<=presented){
        const frame=playbackMetadata.shift();
        appliedWireSequence=frame.sequence;appliedRevisions=frame.revisions;
        lastMeta=frame.meta;lastApplied=performance.now();
        audio.mixer?.ingest(lastMeta.state?.audio,{suppressInitial:true,transportAge:Math.max(0,(state.timeMs-sourceTime(lastMeta))/1000)});
    }
    // Rust can advance after the previous JS RAF. Rebase from the actual commit.
    appliedWireSequence=presented;
}
function resetPlayback(enabled){
    deferredAck=null;
    if(engine){const state=engine.scenePlaybackState();if(state.enabled)presentPlaybackMetadata(state);}
    playbackMetadata=[];playbackState=null;
    waitingScene=null;lastEnqueuedMeta=null;clockedPlayback=false;
    previousSourceTime=null;sourcePeriod=0;
    clearCameraSync();
    engine?.setScenePlayback({delayMs:0});
    if(enabled){
        engine.setScenePrediction({horizonMs:0});
        engine.setSceneInterpolation({durationMs:0,maxDistance:2});
        engine.setScenePlayback({delayMs:PLAYBACK_DELAY_MS,maxExtrapolationMs:PLAYBACK_EXTRAPOLATION_MS,maxDistance:2});
    }
}
let glowEnabled=true,debugBounds=null,debugBoundsEnabled=false;
let presentation='waiting',staleTransitions=0,renderFrames=0;
let requestedNative=false,requestedScene=false,nativeMode=false,nativeSwords=[];
let camera=params.get('camera')??'side',lastMeta=null,lastApplied=0,offset=0,uncertainty=Infinity,receivedBytes=0,rateAt=performance.now(),rate=0;
let sharedStationPose=null,stationPollTimer=null;
let externalCameraSession=null,cameraStatus=null,cameraStatusTimer=null,floorCaptureTimer=null;
const samples=[],frameGaps=[],receiptCosts=[],renderSpikes=[];
let lastRenderAt=null;
const audio=installAudioControls();
const cameraOverlay=document.createElement('img');
cameraOverlay.alt='';cameraOverlay.setAttribute('aria-hidden','true');
Object.assign(cameraOverlay.style,{position:'fixed',display:'none',pointerEvents:'none',objectFit:'fill',zIndex:'1'});
document.body.append(cameraOverlay);
const personOverlay=document.createElement('img');
personOverlay.alt='';personOverlay.setAttribute('aria-hidden','true');
Object.assign(personOverlay.style,{position:'fixed',display:'none',pointerEvents:'none',objectFit:'fill',zIndex:'2'});
document.body.append(personOverlay);
caption.style.zIndex='2';veil.style.zIndex='4';
const overlayControls=document.createElement('div');
Object.assign(overlayControls.style,{position:'fixed',right:'14px',top:'14px',zIndex:'3',display:'none',padding:'8px 10px',border:'1px solid #354152',borderRadius:'6px',background:'#101825e8',color:'#e4edf7',font:'12px system-ui',flexDirection:'column',gap:'6px'});
document.body.append(overlayControls);
function makeLayerControl(label,id,alt){
    const row=document.createElement('label');row.htmlFor=id;row.textContent=label;
    const range=document.createElement('input');range.id=id;range.type='range';range.min='0';range.max='100';range.step='1';range.value='0';range.setAttribute('aria-label',alt);
    const value=document.createElement('output');value.textContent='0 %';
    row.append(' ',range,' ',value);overlayControls.append(row);
    return {range,value};
}
const rawLayer=makeLayerControl('Obraz z kamery','camera-overlay-opacity',`Průhlednost surového obrazu ${externalFeed.cameraName}`);
if(externalFeed.iphone && !stationOperator)rawLayer.range.closest('label').hidden=true;
if(tvMode&&!externalFeed.iphone){rawLayer.range.value='20';rawLayer.value.textContent='20 %';}
const personLayer=makeLayerControl('Osoba','person-overlay-opacity','Průhlednost průhledného výřezu osoby');
personLayer.range.value='100';personLayer.value.textContent='100 %';
const syncLabel=document.createElement('output');
if(externalFeed.statusUrl)overlayControls.append(syncLabel);
if(tvMode && (!externalFeed.iphone||stationOperator)){
    const calibration=document.createElement('a');
    calibration.className='button';calibration.href='./calibrate.html?feed=mobile';
    calibration.target='_blank';calibration.rel='noopener';calibration.textContent='Kalibrace '+externalFeed.cameraName;
    overlayControls.append(calibration);
}
const recordRound=tvMode && stationOperator && params.get('record')==='1'?installRoundRecorder(canvas,overlayControls,{allowStandby:true}):null;
let floorCapture=null,personCamera=null,personFrameAt=-Infinity,personLayerKey='',personFrameDiagnostics=null;
let depthCapability=false,personUploads=0,personDisplayTicks=0,lastDisplayedPersonAt=-Infinity;
let rateWindowAt=performance.now(), rateWindowTicks=0, personFps=0;
function uploadPersonFrame(width,height,rgba,metrics){
    if(!engine || !personCamera || camera!=='external' || Number(personLayer.range.value)===0)return;
    if(externalFeed.statusUrl&&!matteDebounce.accept(metrics.coverage,metrics.captureAt??Date.now()+offset))return;
    const started=performance.now();
    engine.setPersonFrame(width,height,new Uint8Array(rgba.buffer,rgba.byteOffset,rgba.byteLength));
    personFrameAt=performance.now();
    const head=lastMeta?.state?.head?.position;
    if(recordRound && head?.length===3){
        const torso=engine.worldToScreen([head[0],head[1]-.32,head[2]]);
        if(playerMatteAt(rgba,width,height,torso))lastPlayerAt=personFrameAt;
    }
    personUploads++;
    personFrameDiagnostics={...metrics,uploadMs:personFrameAt-started,width,height,at:personFrameAt};
}
const personFrames=new PersonFrameSource(externalFeed.frameUrl,(width,height,rgba,metrics,release)=>{
    if(bufferedPlayback()&&externalFeed.statusUrl){
        const now=Date.now()+offset;
        if(Number.isFinite(metrics.captureAt)){
            if(firstTimedMatteAt===-Infinity)firstTimedMatteAt=performance.now();
            if(cameraSync.push({width,height,rgba,metrics,release,captureAt:metrics.captureAt},now))return true;
            if(cameraSync.active(now)||performance.now()-Math.max(lastMatchAt,firstTimedMatteAt)<=250)return false;
            unclockedMatte?.release?.();
            unclockedMatte={width,height,rgba,metrics:{...metrics,captureAt:null,degraded:true},release};
            return true;
        }
        if(cameraSync.active(now))return false;
    }
    uploadPersonFrame(width,height,rgba,metrics);
},frame=>{
    if(!personCamera)return null;
    if(externalFeed.statusUrl && ((frame.cameraId && frame.cameraId!==personCamera.cameraId)
        || !matchesCameraAspect(frame.width,frame.height,personCamera.sourceAspect))){
        cameraStatus=null;
        setExternalCamera();
        return null;
    }
    return personFrameReadback(frame.width,frame.height,personCamera);
});
function presentPerson(now){
    if(!depthCapability)return;
    const enabled=!document.hidden && camera==='external' && personCamera && Number(personLayer.range.value)>0;
    const serverNow=Date.now()+offset;
    const active=enabled&&bufferedPlayback()&&externalFeed.statusUrl&&cameraSync.active(serverNow);
    const sceneTime=active?playbackServerTime(playbackState,lastMeta):null;
    const sceneAt=Number.isFinite(sceneTime)&&serverNow-sceneTime<400?sceneTime:null;
    const allowDegraded=enabled&&(sceneAt===null||now-Math.max(lastMatchAt,firstTimedMatteAt)>250);
    const aligned=floorCapture?.state==='complete' && !floorCapture.alignmentRequired
        && floorCapture.session===externalCameraSession;
    if(enabled){
        // Keep a leading image queued until Rust also has the upper tracking sample.
        const through=aligned && clockedPlayback && !allowDegraded && Number.isFinite(sceneAt)
            && Number.isFinite(lastEnqueuedMeta?.sourceSampledAt)
            ? lastMeta.sampledAt + (lastEnqueuedMeta.sourceSampledAt - lastMeta.sourceSampledAt) : Infinity;
        let frame=active?cameraSync.takeFor(sceneAt,allowDegraded,personCamera.sceneOffsetMs,personFrameDiagnostics?.captureAt,through):null;
        if(!active&&allowDegraded)frame=unclockedMatte;
        if(frame){
            if(frame!==unclockedMatte)unclockedMatte?.release?.();
            unclockedMatte=null;
            try{uploadPersonFrame(frame.width,frame.height,frame.rgba,frame.metrics);}
            finally{frame.release?.();}
        }
    }
    const captureAt=personFrameDiagnostics?.captureAt;
    const skew=Number.isFinite(sceneAt)&&Number.isFinite(captureAt)?sceneAt-(captureAt+(personCamera?.sceneOffsetMs??0)):null;
    const matched=active&&Number.isFinite(skew)&&Math.abs(skew)<=MAX_SYNC_SKEW_MS;
    if(matched)lastMatchAt=now;
    const hadTimedVideo=bufferedPlayback()&&cameraSync.latest!==null;
    const degraded=!matched&&(hadTimedVideo||personFrameDiagnostics?.degraded)&&allowDegraded&&now-personFrameAt<400;
    // Keep the last uploaded texture through timing mismatches or a source stall.
    // Camera/opacity/visibility changes still go through updateCameraOverlay.
    const ready=enabled&&Number.isFinite(personFrameAt);
    const opacity=ready?Number(personLayer.range.value)/100:0;
    const state=!enabled?'off':matched?'matched':degraded?'unsynced':active?'aligning':Number.isFinite(captureAt)?'stale':'unstamped';
    const questUncertainty=uncertainty+(lastMeta?.clockUncertaintyMs??Infinity);
    // A legacy camera relay has only a periodic clock bound. An explicitly
    // unclocked frame must never inherit the bound from a different image.
    const cameraUncertainty=personFrameDiagnostics?.clockBoundMs===undefined
        ?cameraStatus?.timing?.clockBoundMs:personFrameDiagnostics.clockBoundMs;
    syncMetrics={state,opacity,matchedBlades:playbackState?.matchedBlades??0,sceneOffsetMs:personCamera?.sceneOffsetMs??0,skewMs:skew,cameraAgeMs:Number.isFinite(captureAt)?serverNow-captureAt:null,
        sceneAgeMs:Number.isFinite(sceneAt)?serverNow-sceneAt:null,targetDelayMs:active?cameraSync.targetDelay:null,
        questArrivalAgeMs:questArrivalAge,cameraArrivalAgeMs:cameraSync.latest===null?null:cameraSync.cameraAge,
        questClockUncertaintyMs:Number.isFinite(questUncertainty)?questUncertainty:null,
        cameraClockUncertaintyMs:Number.isFinite(cameraUncertainty)?cameraUncertainty:null};
    if(ready && personFrameAt!==lastDisplayedPersonAt){
        lastDisplayedPersonAt=personFrameAt;personDisplayTicks++;
    }
    if(now-rateWindowAt>=1500){
        personFps=(personDisplayTicks-rateWindowTicks)*1000/(now-rateWindowAt);
        rateWindowAt=now;rateWindowTicks=personDisplayTicks;
    }
    if(!syncLabel.dataset.updatedAt||now-Number(syncLabel.dataset.updatedAt)>300){
        syncLabel.dataset.updatedAt=String(now);
        syncLabel.textContent=state==='matched'?`Rozdíl scéna − obraz ≈ ${Math.round(skew)} ms`
            :state==='aligning'?'Čekám na společný čas obrazu a scény'
                :state==='unsynced'?'Živý obraz mimo společný čas'
                    :state==='unstamped'?'Obraz bez času snímku':state==='stale'?'Čas obrazu není aktuální':'';
        if(ready)syncLabel.textContent+=` · osoba ${Math.round(personFps)} FPS`;
        syncLabel.title=[
            'Meče synchronizované se snímkem: '+syncMetrics.matchedBlades,
            Number.isFinite(questUncertainty)?`Odhad nejistoty hodin Questu ±${Math.ceil(questUncertainty)} ms.`:'',
            Number.isFinite(cameraUncertainty)?`Odhad nejistoty hodin kamery ±${Math.ceil(cameraUncertainty)} ms.`:'',
        ].filter(Boolean).join(' ');
    }
    // A previous headset pose can put the virtual floor in front of the player's legs.
    const tracking=!!(enabled && aligned && clockedPlayback && lastMeta?.state?.head
        && params.get('source')==='native');
    const valid=tracking && ready && matched && Number.isFinite(cameraUncertainty)
        && questUncertainty + cameraUncertainty <= MAX_SYNC_SKEW_MS;
    syncMetrics.synchronized=valid;
    const pin=bladeExposure.sample(lastMeta,captureAt,personCamera?.sceneOffsetMs,valid);
    pinBlades(pin,tracking && (!valid || pin!==null));
    const next=playbackMetadata[0]?.meta??waitingScene?.meta;
    const body=bodySample(lastMeta,next,matched?sceneAt-skew:null);
    const poseCurrent=replay || usableDepthPose(serverNow-body.sampledAt,questUncertainty,matched,skew,
        Number.isFinite(sceneAt)?sceneAt-body.sampledAt:null,cameraUncertainty);
    const plane=ready && aligned && poseCurrent && torsoDepthPlane(personCamera,body.position);
    syncMetrics.depthActive=!!plane;
    syncMetrics.cameraJitterMs=active?cameraSync.cameraJitter:null;
    const [depth,slopeX,slopeY]=plane || [0,0,0];
    const key=[opacity,depth,slopeX,slopeY].join(',');
    if(key!==personLayerKey){
        engine.setPersonLayer(depth,opacity,slopeX,slopeY);personLayerKey=key;
    }
    const mode=ready?(plane?'depth':'untracked'):(enabled?(hadTimedVideo?'syncing':'loading'):'off');
    if(personOverlay.dataset.mode!==mode){
        personOverlay.dataset.mode=mode;
        if(ready||hadTimedVideo){personOverlay.removeAttribute('src');personOverlay.style.display='none';}
        else if(enabled){personOverlay.src=externalFeed.personUrl;personOverlay.style.display='block';}
        personLayer.range.title=mode==='depth'?'Výřez s hloubkou podle polohy hráče':mode==='untracked'?'Čekám na sledování hlavy':'Průhlednost výřezu osoby';
    }
}
function updateFloorGuide(){
    guide.style.display='none';
    if(camera!=='external'||!personCamera||floorCapture?.state!=='complete'||floorCapture.points.length!==4)return;
    if(externalCameraSession!==floorCapture.session)return;
    const screen=floorCapture.points.map(point=>engine.worldToScreen(point));
    if(screen.some(point=>!point))return;
    const height=720,width=height*personCamera.aspect;
    const pixels=screen.map(([u,v])=>[u*width,v*height].join(','));
    guide.setAttribute('viewBox',`0 0 ${width} ${height}`);
    const [sides,front]=guide.querySelectorAll('polyline');
    sides.setAttribute('points',[pixels[1],pixels[2],pixels[3],pixels[0]].join(' '));
    front.setAttribute('points',pixels.slice(0,2).join(' '));
    guide.style.display='block';
    guide.querySelector('g').setAttribute('stroke-dasharray',floorCapture.alignmentRequired?'9 5':'none');
    caption.textContent=floorCapture.alignmentRequired?'Quest · drž levou spoušť, pak podrž pravé B a potvrď rohy 1 a 2 pravou spouští':externalCameraCaption();
}
function updateCameraOverlay(){
    updateFloorGuide();
    const enabled=!document.hidden&&camera==='external'&&personCamera;
    overlayControls.style.display=camera==='external'?'flex':'none';
    for(const [layer,img,url] of [[rawLayer,cameraOverlay,externalFeed.liveUrl],[personLayer,personOverlay,externalFeed.personUrl]]){
        layer.value.textContent=`${layer.range.value} %`;
        if(enabled&&Number(layer.range.value)>0 && !(layer===personLayer && (Number.isFinite(personFrameAt)||bufferedPlayback()&&cameraSync.latest!==null))){
            if(!img.hasAttribute('src'))img.src=url;
            img.style.display='block';img.style.opacity=String(Number(layer.range.value)/100);
        }else{
            img.removeAttribute('src');img.style.display='none';
        }
    }
    if(enabled && Number(personLayer.range.value)>0 && depthCapability){
        const {cameraId,imageWidth,imageHeight}=personCamera;
        const direct=externalFeed.videoUrl&&cameraId===LEGACY_MOBILE_CAMERA_ID;
        personFrames.start(direct?{
            key:`${cameraId}:${imageWidth}:${imageHeight}`,url:externalFeed.videoUrl,cameraId,
            viewport:{imageWidth,imageHeight},
        }:null);
    }
    else{clearCameraSync();matteDebounce.clear();personFrames.stop();personFrameAt=-Infinity;}
}
for(const image of [cameraOverlay,personOverlay]){
    image.addEventListener('error',()=>{
        const failed=image.getAttribute('src');
        if(!failed)return;
        setTimeout(()=>{
            if(image.getAttribute('src')===failed&&!image.naturalWidth)image.src=failed;
        },2000);
    });
}
rawLayer.range.addEventListener('input',updateCameraOverlay);
personLayer.range.addEventListener('input',updateCameraOverlay);
document.addEventListener('visibilitychange',updateCameraOverlay);
const notify=value=>{if(parent!==window)parent.postMessage(value,location.origin);};
// CSS size, camera projection and GPU attachments must change together.
// Checking before presentation also catches DPR changes when moving displays.
function resizeView(){
    if(!engine||initializing)return;
    applyExternalLetterbox();
    const width=canvas.clientWidth,height=canvas.clientHeight;
    if(width<=0||height<=0)return;
    const ratio=window.devicePixelRatio||1;
    const pixelsWide=Math.max(1,Math.round(width*ratio));
    const pixelsHigh=Math.max(1,Math.round(height*ratio));
    if(canvas.width!==pixelsWide||canvas.height!==pixelsHigh)engine.resize(pixelsWide,pixelsHigh);
}
function applyExternalLetterbox(){
    const aspect=tvMode&&camera==='external'?TV_ASPECT:personCamera?.aspect;
    if(aspect){
        const width=Math.min(innerWidth,innerHeight*aspect),height=width/aspect;
        placeCentered(canvas,width,height);
        placeCentered(guide,width,height);
        if(personCamera){
            const imageWidth=width*personCamera.imageWidth,imageHeight=height*personCamera.imageHeight;
            placeCentered(cameraOverlay,imageWidth,imageHeight);
            placeCentered(personOverlay,imageWidth,imageHeight);
        }
    }else{
        canvas.style.position='';canvas.style.width='';canvas.style.height='';canvas.style.left='';canvas.style.top='';canvas.style.transform='';
    }
}
function placeCentered(element,width,height){
    Object.assign(element.style,{position:'fixed',width:`${width}px`,height:`${height}px`,left:'50%',top:'50%',transform:'translate(-50%,-50%)'});
}
function readExternalCamera(){
    let raw;try{raw=sharedStationPose ? JSON.stringify(sharedStationPose) : localStorage.getItem(externalFeed.poseKey);}catch{throw Error('Prohlížeč nepovolil přístup ke kalibraci');}
    if(!raw)throw Error('Uložte nejdřív kalibraci externí kamery');
    const saved=JSON.parse(raw);
    const sceneOffsetMs = externalFeed.statusUrl && Number.isFinite(saved.sceneOffsetMs) && Math.abs(saved.sceneOffsetMs)<=200 ? saved.sceneOffsetMs : 0;
    return {...normalizeExternalCamera(saved),sceneOffsetMs,session:saved.session,cameraId:saved.cameraId??LEGACY_MOBILE_CAMERA_ID};
}
function externalCameraCaption(){return tvMode?`${externalFeed.label} · TV 16:9`:`${externalFeed.label} · kalibrovaný pohled`;}
function setExternalCamera(){
    if(!engine)return;
    try{
        const pose=readExternalCamera();
        if(sharedStationPose && !floorCapture)throw Error('Čekám na potvrzení polohy z Questu');
        if(floorCapture && floorCapture.state!=='complete')throw Error('Čekám na zarovnání herního prostoru Questu');
        if(floorCapture?.session && pose.session!==floorCapture.session)throw Error('Kalibrace patří k jiné relaci Questu');
        if(externalFeed.statusUrl){
            if(!cameraStatus)throw Error('Čekám na živý obraz');
            if(cameraStatus.cameraId!==pose.cameraId||!matchesCameraAspect(cameraStatus.width,cameraStatus.height,pose.aspect)){
                throw Error(`Změnil se objektiv nebo formát. Otevři kalibraci ${externalFeed.cameraName} a označ čtyři rohy.`);
            }
        }
        const viewport=cameraViewport(pose,tvMode?TV_ASPECT:pose.aspect);
        engine.setFixedCamera(pose.eye,pose.forward,pose.up,viewport.yfov,viewport.aspect);
        personCamera={...pose,...viewport,sourceAspect:pose.aspect};
        externalCameraSession=pose.session;
        caption.textContent=externalCameraCaption();
        applyExternalLetterbox();updateCameraOverlay();
    }catch(error){
        personCamera=null;externalCameraSession=null;
        if(externalFeed.statusUrl)engine.setOrbitView([3.4,2,1.8],[0,1.25,-1.1]);
        applyExternalLetterbox();updateCameraOverlay();
        caption.textContent=`${externalFeed.label} · ${error.message}`;
    }
}
function setCamera(name){
    camera=name;
    const views={side:[[3.4,2,1.8],[0,1.25,-1.1],'Z boku'],player:[[0,1.7,1.3],[0,1.4,-1.6],'Od hráče'],wide:[[4.2,3.5,5.5],[0,1.1,-1],'Celá aréna'],top:[[.05,6,.7],[0,.5,-1.2],'Shora']};
    if(name==='external'){
        setExternalCamera();
        return;
    }
    const [position,target,label]=views[name]??views.side;engine?.setOrbitView(position,target);
    personCamera=null;applyExternalLetterbox();
    updateCameraOverlay();
    externalCameraSession=null;
    caption.textContent=label+' · tažením myši otoč kameru';
}
window.addEventListener('storage',event=>{
    if(event.key!==externalFeed.poseKey||camera!=='external')return;
    if(event.newValue===null){setCamera('side');return;}
    if(engine&&!initializing)setExternalCamera();
});
window.addEventListener('resize',applyExternalLetterbox);
async function pollCameraStatus(){
    let status=null;
    if(camera==='external'){
        try{status=await readCameraStatus(externalFeed);}catch{}
    }
    if(closed)return;
    const changed=status?.cameraId!==cameraStatus?.cameraId||status?.width!==cameraStatus?.width||status?.height!==cameraStatus?.height;
    cameraStatus=status;
    // A disconnected camera can keep its last calibrated pose and texture.
    if(changed&&camera==='external'&&!initializing&&(status||!personCamera))setExternalCamera();
    cameraStatusTimer=setTimeout(pollCameraStatus,800);
}
async function pollStationProfile(){
    if(camera==='external'){
        try{
            const r=await fetch('/api/station-camera?feed='+encodeURIComponent(externalFeed.id),{cache:'no-store',signal:AbortSignal.timeout(2000)});
            if(r.ok){
                const {pose}=await r.json();
                if(!closed && JSON.stringify(pose)!==JSON.stringify(sharedStationPose)){
                    sharedStationPose=pose;
                    if(engine && !initializing){clearCameraSync();setExternalCamera();}
                }
            }
        }catch{}
    }
    if(!closed)stationPollTimer=setTimeout(pollStationProfile,4000);
}
function useFloorCapture(capture){
    const changed=floorCapture?.session!==capture?.session || floorCapture?.state!==capture?.state
        || floorCapture?.alignmentRequired!==capture?.alignmentRequired;
    floorCapture=capture;
    if(camera==='external' && changed){clearCameraSync();setExternalCamera();}
    else updateFloorGuide();
}
async function pollFloorCapture(){
    try{
        const response=await fetch('/api/calibration',{cache:'no-store',signal:AbortSignal.timeout(2000)});
        if(response.ok){const {capture,storedCapture}=await response.json();if(!closed)useFloorCapture(capture??storedCapture);}
    }catch{}
    if(!closed)floorCaptureTimer=setTimeout(pollFloorCapture,1500);
}
async function initScene(newSession,isNative=false,isScene=false){
    resetPlayback(false);engine?.setScenePrediction({horizonMs:0});
    if(isScene&&engine&&!initializing&&requestedScene===isScene&&canReuseSceneAssets(session,newSession)){
        audio.reset();transportBase=null;fatalError=null;pending=null;
        session=requestedSession=newSession;cadence=new InterpolationCadence();firstSnapshot=true;
        inbox=new SceneInbox({sequence:appliedWireSequence,revisions:appliedRevisions,buffered:!replay});
        resetPlayback(!replay);
        socket?.readyState===WebSocket.OPEN&&socket.send(JSON.stringify({type:'ready'}));return;
    }
    audio.reset();fatalError=null;appliedWireSequence=0n;appliedRevisions=null;
    personCamera=null;personFrameAt=-Infinity;personLayerKey='';externalCameraSession=null;applyExternalLetterbox();updateCameraOverlay();
    inbox=new SceneInbox({buffered:isScene&&!replay});firstSnapshot=true;
    requestedSession=newSession;requestedNative=isNative;requestedScene=isScene;transportBase=null;initRequest++;
    if(initializing)return;
    initializing=true;
    try{
      while(!closed){
        const request=initRequest;
        nativeMode=requestedNative;
        veil.hidden=false;veil.textContent='Připravuji scénu…';session=requestedSession;pending=null;lastMeta=null;
        debugBounds?.dispose();debugBounds=null;
        engine?.dispose();engine=null;
        depthCapability=false;
        engine=await initEngine(canvas,{backend:params.get('backend')==='webgl'?'webgl':'auto'});
        // Tabs can briefly load bindings from an earlier build during a local update.
        try{engine.setPersonLayer(0,0);depthCapability=typeof engine.setPersonFrame==='function';}
        catch{depthCapability=false;}
        if(typeof engine.debugSceneBounds==='function'){
            const {installDebugBounds}=await import('./debug-bounds.mjs');
            debugBounds=installDebugBounds(engine);debugBounds?.setEnabled(debugBoundsEnabled);
        }
        notify({type:'observer-debug-capabilities',bounds:!!debugBounds});
        engine.setCameraHandedness('right');
        document.documentElement.dataset.rendererBackend=engine.renderer_backend();
        engine.setDebugOverlay(false);engine.set_grid_visible(!requestedScene);engine.set_light_helpers_visible(false);engine.set_render_effects(false,false);
        engine.postprocessing.disable('ssr');engine.postprocessing.disable('bloom');engine.postprocessing.disable('fxaa');
        engine.setBackgroundColor([0,0,0]);engine.setNeonGlow({strength:glowEnabled ? .4 : 0,radius:.045});
        // Match the native Neon spotlight profile for authoritative scene playback.
        // RenderPublication carries scene objects, not renderer/postprocess settings.
        // Keep this explicit until the publisher transmits its render profile.
        if(requestedScene&&params.get('source')==='native'){
            const assetRoot=new URL('./assets/neon-spotlight/',import.meta.url);
            const [profileResponse,maskResponse]=await Promise.all([
                fetch(new URL('neon-spotlight-profile.json',assetRoot)),
                fetch(new URL('neon-spotlight-mask.bin',assetRoot))]);
            if(!profileResponse.ok||!maskResponse.ok)throw Error('Chybí společný profil osvětlení');
            const profile=await profileResponse.json(),maskPixels=new Uint8Array(await maskResponse.arrayBuffer());
            const floor=await engine.scene.loadModel(new URL('neon-spotlight.gltf',assetRoot));
            floor.setRenderOptions({isStatic:true,castsShadow:false,receivesShadow:false,reflectivity:.94});
            await createArenaCabinet(engine.scene,new URL('./assets/apollo-stellar/apollo-stellar.glb',import.meta.url));
            const cat=await engine.scene.loadModel(new URL('./assets/stealth-cat/stealth-cat.gltf',import.meta.url));
            cat.bindSprite(1);
            for(const [i,name] of FEATHER_SPECIES.entries()) {
                const feathers=await engine.scene.loadModel(new URL('./assets/slot-birds/slot-bird-feathers-'+name+'.gltf',import.meta.url));
                for(const {config} of BIRD_FLIGHTS.filter(f=>f.config.cutEffectKey===900+i)) feathers.createInstance().bindSprite(config.key+3000);
                feathers.bindSprite(900+i);
            }
            const birdTemplates=new Map();
            for(const flight of BIRD_FLIGHTS){
                const name=flight.asset.split('/').pop();
                let template=birdTemplates.get(name);
                if(!template){
                    template=await engine.scene.loadModel(new URL('./assets/slot-birds/'+name,import.meta.url));
                    template.setScale([0.000001,0.000001,0.000001]);
                    birdTemplates.set(name,template);
                }
                // bindSprite consumes the instance root; retain a hidden source for later copies.
                for(const offset of [0,1000,2000]) {
                    const bird=template.createInstance();
                    bird.bindSprite(flight.config.key+offset);
                }
            }
            for(const template of birdTemplates.values())template.remove();
            engine.setNeonGlowResolution(.5);
            engine.setFontGlowAtlas(true);
            engine.prewarmFontGlowAtlas('0123456789+-');
            engine.postprocessing.configureSSR(profile.ssr);
            engine.postprocessing.setReflectionMask({...profile.mask,pixels:maskPixels});
            engine.postprocessing.enable('ssr',{strength:profile.ssr.strength});
            document.documentElement.dataset.lightingProfile='neon-spotlight-0.13.31';
        }
        cadence=new InterpolationCadence();engine.setSceneInterpolation({durationMs:60,maxDistance:2});
        helmet=requestedScene?null:createHelmet(engine.scene);
        nativeSwords=nativeMode?createNativeSwords(engine.scene):[];
        engine.setSceneAuthoringPaused(false);setCamera(camera);resetPlayback(bufferedPlayback());
        if(request!==initRequest)continue;
        if(replay)replay.ready=true;else socket?.readyState===WebSocket.OPEN&&socket.send(JSON.stringify({type:'ready'}));
        break;
      }
    }finally{initializing=false;}
}
function fail(error){fatalError=String(error);veil.hidden=false;veil.textContent=String(error);notify({type:'error',error:String(error)});console.error(error);}
function reconnect(){
    const old=socket;socket=null;
    deferredAck=null;
    if(old){old.onclose=null;old.onmessage=null;old.close();}
    if(!closed&&!replay&&reconnectTimer===null)reconnectTimer=setTimeout(()=>{reconnectTimer=null;connect();},250);
}
function connect(){
    if(closed||replay)return;
    const endpoint=new URL('/observer?role=viewer',location.href);endpoint.protocol=location.protocol==='https:'?'wss:':'ws:';
    if(params.get('source')==='native'){endpoint.searchParams.set('source','native');endpoint.searchParams.set('encoding','ndp1');}
    transportBase=null;const ws=socket=new WebSocket(endpoint);ws.binaryType='arraybuffer';lastMessageAt=Date.now();
    ws.onopen=()=>{if(socket===ws)ws.send(JSON.stringify({type:'clock',sentAt:Date.now()}));};
    ws.onmessage=({data})=>{
        if(replay||socket!==ws)return;
        lastMessageAt=Date.now();
        try{
            if(typeof data==='string'){
                const value=JSON.parse(data);
                if(value.type==='clock'){const now=Date.now();offset=value.serverAt-(value.sentAt+now)/2;uncertainty=(now-value.sentAt)/2;}
                else if(value.type==='session')void initScene(value.session,value.native===true&&!value.scene,value.scene===true).catch(error=>{fail(error);reconnect();});
                else if(value.type==='pose-frame'){
                    receivedBytes+=data.length;pending={meta:value.meta,native:true};
                    ws.send(JSON.stringify({type:'ack'}));
                }
                else if(value.type==='error')throw Error(value.error??value.message);
            }else{
                const receiptStart=performance.now();
                receivedBytes+=data.byteLength;
                const packet=new Uint8Array(data);let frame;
                if(isByteDelta(packet)){transportBase=decodeByteDelta(transportBase,packet);frame=decodePacket(transportBase.bytes);}
                else frame=decodePacket(packet);
                if(frame.meta.session!==session)throw Error('Stav z jiné relace');
                const stamp=sourceTime(frame.meta);
                const interval=stamp-previousSourceTime;
                // Only a camera-clocked stream needs to rejoin its exposure timeline.
                // Normal Rust playback rebuffers gaps and must keep the first valid delta.
                if(clockedPlayback&&previousSourceTime!==null&&interval>1500){
                    reconnect();return;
                }
                inbox.receive(frame);
                if(previousSourceTime!==null && interval>0 && interval<120){
                    sourcePeriod=sourcePeriod?sourcePeriod*.9+interval*.1:interval;
                }
                previousSourceTime=stamp;
                questArrivalAge=Math.max(0,Date.now()+offset-frame.meta.sampledAt);
                receiptCosts.push({at:Date.now(),ms:performance.now()-receiptStart,bytes:data.byteLength});
                if(receiptCosts.length>120)receiptCosts.shift();
                // Hidden tabs can receive WebSocket data while RAF is stopped.
                // Keep one packet in flight; the relay coalesces later updates.
                if(bufferedPlayback()&&(document.hidden||inbox.queue.length>=12||inbox.queuedBytes>8*1024*1024))deferredAck=ws;
                else ws.send(JSON.stringify({type:'ack'}));
            }
        }catch(error){fail(error);reconnect();}
    };
    ws.onclose=()=>{if(socket===ws)reconnect();};
}
// Data may legitimately stop with tracking. A clock reply distinguishes that
// from a silent dead connection; do not wait for a TCP close handshake to retry.
const heartbeat=setInterval(()=>{
    if(closed||replay||!socket)return;
    if(Date.now()-lastMessageAt>6000){reconnect();return;}
    if(socket.readyState===WebSocket.OPEN)socket.send(JSON.stringify({type:'clock',sentAt:Date.now()}));
},2000);
function age(){return lastMeta?Math.max(0,Date.now()+offset-lastMeta.sampledAt):Infinity;}
function renderUpdate(now){
    if(closed)return;
    if(lastRenderAt!==null){const gap=now-lastRenderAt;frameGaps.push(gap);if(frameGaps.length>120)frameGaps.shift();if(gap>40&&lastMeta){renderSpikes.push({at:Date.now(),gap,age:age(),shots:lastMeta.state?.round?.shots,receiptMs:receiptCosts.at(-1)?.ms,applyMs:samples.at(-1)?.applyMs});if(renderSpikes.length>30)renderSpikes.shift();}}
    lastRenderAt=now;
    try{
        resizeView();
        debugBounds?.update(now);
        if(audio.mixer&&engine){
            const view=engine.cameraViewState(),position=view.position,target=view.orbitTarget;
            if(target)audio.mixer.listener.setPose(position,target.map((v,i)=>v-position[i]));
        }
        if(replay?.ready){
            const position=replay.startTime===null?0:now-replay.startTime;
            if(replay.startTime===null)replay.startTime=now;
            let latest=null;
            while(replay.index<replay.packets.length&&replay.packets[replay.index].meta.sampledAt-replay.firstAt<=position){
                latest=replay.packets[replay.index++];replay.cache.ingest(latest.wire);
            }
            if(latest)pending={meta:latest.meta,wire:replay.cache.packetFor(replay.peer)};
        }
        if(!replay&&!initializing){
            if(bufferedPlayback()){
                const serverNow=Date.now()+offset;
                const timed=personCamera&&camera==='external'&&Number(personLayer.range.value)>0&&!document.hidden&&Number.isFinite(uncertainty)&&cameraSync.active(serverNow);
                const releaseThrough=timed?cameraSync.releaseThrough(serverNow,questArrivalAge,personCamera.sceneOffsetMs,sourcePeriod):Infinity;
                if(!timed&&clockedPlayback){
                    engine.setScenePlayback({delayMs:PLAYBACK_DELAY_MS,maxExtrapolationMs:PLAYBACK_EXTRAPOLATION_MS,maxDistance:2});
                    clockedPlayback=false;
                }
                const currentTime=timed&&!clockedPlayback?engine.scenePlaybackState().timeMs:null;
                // A zero prediction cap must cover the existing clock before we switch.
                // Otherwise the engine would clamp an already extrapolated pose backward.
                function enableClockedPlayback(){
                    if(timed&&!clockedPlayback&&(currentTime===null||(lastEnqueuedMeta&&sourceTime(lastEnqueuedMeta)>=currentTime))){
                        engine.setScenePlayback({delayMs:24,maxExtrapolationMs:0,maxDistance:2});
                        clockedPlayback=true;
                    }
                }
                enableClockedPlayback();
                let frame;
                while((frame=waitingScene??inbox.take())){
                    if(clockedPlayback&&frame.meta.sampledAt>releaseThrough){waitingScene=frame;break;}
                    waitingScene=null;
                    const started=performance.now();
                    engine.enqueueScenePublication(frame.wire,sourceTime(frame.meta));
                    lastEnqueuedMeta=frame.meta;
                    enableClockedPlayback();
                    const header=new DataView(frame.wire.buffer,frame.wire.byteOffset,frame.wire.byteLength);
                    playbackMetadata.push({sequence:header.getBigUint64(8,true),revisions:[16,24,32,40].map(at=>header.getBigUint64(at,true)),meta:frame.meta});
                    if(playbackMetadata.length>256)throw Error('Observer metadata backlog exceeded');
                    samples.push({ageMs:Math.max(0,Date.now()+offset-frame.meta.sampledAt),uncertaintyMs:uncertainty+(frame.meta.clockUncertaintyMs??0),applyMs:performance.now()-started,at:now});
                    if(samples.length>1800)samples.shift();
                }
                playbackState=engine.scenePlaybackState();
                if(playbackState.error)throw Error(playbackState.error);
                if(deferredAck && deferredAck===socket && !document.hidden &&
                    inbox.queue.length<12 && inbox.queuedBytes<=8*1024*1024 && socket.readyState===WebSocket.OPEN){
                    socket.send(JSON.stringify({type:'ack'}));deferredAck=null;
                }
                // Scene metadata and sound commit on the same delayed timeline as geometry.
                presentPlaybackMetadata(playbackState);
                document.documentElement.dataset.interpolationMs=String(timed?Math.round(cameraSync.targetDelay):PLAYBACK_DELAY_MS);
            }else{const latest=inbox.take();if(latest)pending=latest;}
        }
        if(pending&&!initializing){
            const frame=pending;pending=null;
            const started=performance.now();
            if(frame.native){
                for(const [i,name] of ['left','right'].entries()){
                    const pose=frame.meta.state[name];
                    if(pose)nativeSwords[i].setPosition(pose.position).setRotation(pose.rotation);
                    else nativeSwords[i].setPosition([0,-10000,0]);
                }
            }else {
                let wire=frame.wire;
                if(firstSnapshot)engine.setSceneInterpolation({durationMs:0,maxDistance:2});
                const duration=cadence.sample(frame.meta.sampledAt,replay?undefined:now);
                if(duration!==null&&!firstSnapshot)engine.setSceneInterpolation({durationMs:duration,maxDistance:2});
                engine.applySimulationPublication(wire,helmet?[helmet]:[]);
                if(firstSnapshot){firstSnapshot=false;engine.setSceneInterpolation({durationMs:cadence.duration,maxDistance:2});}
                document.documentElement.dataset.interpolationMs=String(cadence.duration);
                const header=new DataView(wire.buffer,wire.byteOffset,wire.byteLength);
                appliedWireSequence=header.getBigUint64(8,true);
                appliedRevisions=[16,24,32,40].map(at=>header.getBigUint64(at,true));
            }
            const head=frame.meta.state?.head;
            if(head&&helmet){
                if(!Array.isArray(head.position)||!Array.isArray(head.rotation)||head.position.length!==3||head.rotation.length!==3||![...head.position,...head.rotation].every(Number.isFinite))throw Error('Neplatná póza hlavy');
                helmet.setPosition(head.position).setRotation(head.rotation);
            }else helmet?.setPosition([0,-10000,0]);
            lastMeta=frame.meta;lastApplied=performance.now();
            audio.mixer?.ingest(frame.meta.state?.audio,{suppressInitial:!replay,delay:cadence.duration/1000,transportAge:replay?0:Math.max(0,Date.now()+offset-frame.meta.sampledAt)/1000});
            const ageMs=age(),bound=uncertainty+(frame.meta.clockUncertaintyMs??0);
            if(!replay){samples.push({ageMs,uncertaintyMs:bound,applyMs:lastApplied-started,at:now});if(samples.length>1800)samples.shift();}
        }
        presentPerson(now);
        if(recordRound){
            const checkedAt=performance.now();
            const issue=mixedRoundIssue({
                live:!replay&&lastMeta&&!fatalError&&age()<1500&&!document.hidden,
                floor:floorCapture,pose:camera==='external'?personCamera:null,cameraId:cameraStatus?.cameraId,
                synchronized:syncMetrics?.synchronized,
                opacity:depthCapability?syncMetrics?.opacity:0,frameAge:checkedAt-personFrameAt,
                coverage:personFrameDiagnostics?.coverage,playerAge:checkedAt-lastPlayerAt,
            });
            recordRound(lastMeta,!issue,issue);
        }
        const elapsed=now-rateAt;if(elapsed>=1000){rate=receivedBytes/1024/(elapsed/1000);receivedBytes=0;rateAt=now;}
        const sceneAge=age(),bound=uncertainty+(lastMeta?.clockUncertaintyMs??0);
        if(document.hidden||(!replay&&sceneAge>1500))audio.mixer?.stopAll();
        const nextPresentation=fatalError?'error':!lastMeta?'waiting':replay?'replay':sceneAge+bound>1500?'paused':sceneAge+bound>250?'delayed':'live';
        if(nextPresentation!==presentation&&nextPresentation==='paused')staleTransitions++;
        presentation=nextPresentation;renderFrames++;
        const stale=presentation==='paused'||presentation==='waiting';
        // A brief transport delay must not cover or destroy the last rendered scene.
        veil.hidden=!!lastMeta&&!fatalError;
        if(fatalError)veil.textContent=fatalError;else if(!lastMeta&&!initializing)veil.textContent='Čeká na zdroj scény…';
        let badge=document.querySelector('#delivery-state');
        if(!badge){badge=document.createElement('div');badge.id='delivery-state';badge.setAttribute('role','status');document.body.append(badge);}
        badge.hidden=!lastMeta||!['paused','delayed'].includes(presentation);
        badge.dataset.state=presentation;
        const deliveryLabel=presentation==='paused'?'Přenos pozastaven · poslední zobrazený stav':bufferedPlayback()&&playbackState?.extrapolating?'Zpoždění přenosu · dopočítávám pohyb':'Zpoždění přenosu';
        badge.textContent=presentation==='paused'?'Ⅱ':'●';
        badge.title=deliveryLabel;badge.setAttribute('aria-label',deliveryLabel);
        badge.setAttribute('role','img');
        if(now-(renderUpdate.lastDiagnostics??0)>1000){
            renderUpdate.lastDiagnostics=now;
            const recent=samples.slice(-120),sorted=key=>recent.map(v=>v[key]).sort((a,b)=>a-b),ages=sorted('ageMs'),applies=sorted('applyMs');
            const gaps=recent.slice(1).map((v,i)=>v.at-recent[i].at).sort((a,b)=>a-b);
            document.documentElement.dataset.observerDiagnostics=JSON.stringify({sprite:debugBounds?engine.scene.spriteState(1):undefined,presentation,glowEnabled,renderSpikes,renderGapMax:Math.max(0,...frameGaps),receiptMaxMs:Math.max(0,...receiptCosts.map(v=>v.ms)),applyMaxMs:Math.max(0,...applies),interpolationMs:bufferedPlayback()?PLAYBACK_DELAY_MS:cadence.duration,predictionHorizonMs:bufferedPlayback()?PLAYBACK_EXTRAPOLATION_MS:0,playback:playbackState,staleTransitions,renderFrames,samples:recent.length,ageP50:ages[Math.floor(ages.length*.5)],ageP95:ages[Math.floor(ages.length*.95)],applyP95:applies[Math.floor(applies.length*.95)],gapP50:gaps[Math.floor(gaps.length*.5)],gapP95:gaps[Math.floor(gaps.length*.95)],kibPerSec:rate});
        }
        if(lastMeta&&now-(renderUpdate.lastReport??0)>100){
            renderUpdate.lastReport=now;
            notify({type:'observer-metrics',presentation,healthy:!fatalError&&!stale,ageMs:replay?null:sceneAge,uncertaintyMs:Number.isFinite(bound)?bound:null,
                stale,replay:!!replay,mode:lastMeta.mode,state:lastMeta.state,kibPerSec:rate,personSync:syncMetrics});
        }
    }catch(error){fail(error);pending=null;if(!replay)reconnect();}
    requestAnimationFrame(renderUpdate);
}
window.addEventListener('message',event=>{
    if(event.origin!==location.origin)return;
    if(event.source===parent&&event.data.type==='calibrated-floor'){
        useFloorCapture(event.data.capture);
    }else if(event.data.type==='camera')setCamera(event.data.camera);
    else if(event.data.type==='glow'){glowEnabled=event.data.enabled===true;engine?.setNeonGlow({strength:glowEnabled ? .4 : 0,radius:.045});}
    else if(event.data.type==='debug-bounds'&&debugBounds){debugBoundsEnabled=event.data.enabled===true;debugBounds.setEnabled(debugBoundsEnabled);}
    else if(event.data.type==='replay')void loadReplay(event.data.bytes).catch(fail);
});
async function loadReplay(bytes){
    const raw=decodeRecording(new Uint8Array(bytes));
    const packets=raw.map(packet=>decodePacket(packet));if(!packets.length)throw Error('Prázdný záznam');
    replay={packets,index:0,firstAt:packets[0].meta.sampledAt,startTime:null,cache:new WireCache(),peer:{sequence:0,known:[new Map(),new Map(),new Map()]},ready:false};
    socket?.close();await initScene(packets[0].meta.session);
}
globalThis.sceneObserver={get engine(){return engine;},get helmet(){return helmet;},get swords(){return nativeSwords;},get meta(){return lastMeta;},get stale(){return ['waiting','paused'].includes(presentation);},get camera(){return camera;},get samples(){return samples;},get replay(){return replay;},get playback(){return playbackState;},get personSync(){return syncMetrics;},get personFrame(){return personFrameDiagnostics&&{...personFrameDiagnostics,uploads:personUploads,displayTicks:personDisplayTicks};},setCamera,loadReplay};
window.addEventListener('pagehide',()=>{closed=true;personFrames.stop();clearInterval(heartbeat);clearTimeout(reconnectTimer);clearTimeout(cameraStatusTimer);clearTimeout(floorCaptureTimer);clearTimeout(stationPollTimer);audio.dispose();socket?.close();engine?.dispose();},{once:true});
void pollStationProfile();
if(externalFeed.statusUrl)void pollCameraStatus();
if(tvMode&&parent===window)void pollFloorCapture();
connect();requestAnimationFrame(renderUpdate);
