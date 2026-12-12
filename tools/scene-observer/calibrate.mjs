import {setupControllerCalibration} from './calibration-controller-ui.mjs';
import {setupSpatialCapture} from './calibration-spatial-ui.mjs';
import {fitCameraCapture} from './calibration-fit.mjs';
import {externalCameraFeed,LEGACY_MOBILE_CAMERA_ID,readCameraStatus} from './external-camera-feed.mjs';
import {matchesCameraAspect} from './external-camera-viewport.mjs';
import {saveStationCamera} from './station-profile.mjs';
const $=s=>document.querySelector(s), img=$('#live'), pixels=[];
const feed=externalCameraFeed(new URLSearchParams(location.search).get('feed'));
const {draftKey}=feed;
const completedDraftKey=draftKey+'.complete';
document.title=$('h1').textContent=`Kalibrace ${feed.cameraName}`;
img.alt=`Živý obraz ${feed.cameraName}`;
if(feed.id==='mobile'){
    const link=$('#observer-link'),url=new URL(link.href);
    url.searchParams.set('feed',feed.id);
    link.href=url.href;
    $('#tv-link').hidden=!!feed.iphone;
}
let draft=null;
try{
    draft=JSON.parse(localStorage.getItem(draftKey));
    if(feed.id==='mobile'&&!draft?.session){
        // Quest world coordinates are shared. Image points and zoom belong to a single feed.
        const canonDraftKey=externalCameraFeed('canon').draftKey;
        const quest=JSON.parse(localStorage.getItem(canonDraftKey+'.complete')||localStorage.getItem(canonDraftKey));
        if(quest?.capture?.state==='complete')draft={...draft,session:quest.session,capture:quest.capture};
    }
}catch{}
let capture=draft?.capture??null, previousSession=draft?.session??null;
let size=draft?.size??null;
if(Array.isArray(draft?.pixels)&&draft.pixels.length<=5)pixels.push(...draft.pixels);
let imageCameraId=draft?.cameraId??(size&&feed.statusUrl?LEGACY_MOBILE_CAMERA_ID:null),cameraStatus=null;
let saving=false;
const cameraContext = () => ({
    capture, pixels, size, cameraId:imageCameraId,
    ready:!cameraError && img.naturalWidth > 0 && currentImageMatchesStatus(),
    horizontalFov:$('#fov').value ? $('#fov').valueAsNumber : null,
});
const spatial = setupSpatialCapture(feed, img, cameraContext);
const refreshController = setupControllerCalibration(feed,cameraContext);
function saveDraft(){
    try{
        const serialized=JSON.stringify({session:previousSession,capture:capture?.state==='complete'?capture:null,pixels,size,cameraId:imageCameraId});
        localStorage.setItem(draftKey,serialized);
        if(capture?.state==='complete')localStorage.setItem(completedDraftKey,serialized);
    }catch{}
}
let cameraError=!!feed.iphone,imageFrame=null,imageUrl=null,lastImageAt=-Infinity;
function connectCamera(){img.src=feed.liveUrl;}
img.onload=()=>{cameraError=false;draw();};
async function pollImage(){
    let retryMs=250;
    try{
        if(document.hidden)return;
        const url=new URL(feed.stillUrl);
        url.searchParams.set('after',String(imageFrame?.sequence??-1));
        const response=await fetch(url,{cache:'no-store',signal:AbortSignal.timeout(2500)});
        if(response.status===204){
            if(performance.now()-lastImageAt>2200)cameraError=true;
            return;
        }
        if(!response.ok)throw Error('Obraz kamery není dostupný.');
        const sequence=Number(response.headers.get('x-frame-sequence'));
        const cameraId=response.headers.get('x-camera-id');
        if(!Number.isSafeInteger(sequence)||!cameraId)throw Error('Snímek nemá identitu kamery.');
        const next=URL.createObjectURL(await response.blob());
        const decoded=new Image();
        decoded.src=next;
        try{await decoded.decode();}catch(error){URL.revokeObjectURL(next);throw error;}
        const updateControls=cameraError || !imageFrame || imageFrame.cameraId!==cameraId
            || img.naturalWidth!==decoded.naturalWidth || img.naturalHeight!==decoded.naturalHeight;
        const previous=imageUrl;
        img.src=next;
        imageUrl=next;
        if(previous)URL.revokeObjectURL(previous);
        imageFrame={sequence,cameraId};
        lastImageAt=performance.now();
        cameraError=false;
        if(updateControls)draw();
        // The gateway waits for a new sequence. Keep one request outstanding.
        retryMs=0;
    }catch{cameraError=true;}
    finally{
        if(cameraError&&!document.hidden)draw();
        setTimeout(pollImage,retryMs);
    }
}
function currentImageMatchesStatus(){
    if(!feed.statusUrl)return true;
    return !!cameraStatus&&(!feed.iphone||imageFrame?.cameraId===cameraStatus.cameraId)&&matchesCameraAspect(img.naturalWidth,img.naturalHeight,cameraStatus.width/cameraStatus.height);
}
function resetImagePoints(message){
    pixels.length=0;size=null;imageCameraId=null;
    saveDraft();
    $('#result').textContent=message;
}
function draw(){
    const w=img.naturalWidth,h=img.naturalHeight;
    if(size&&w&&h&&((size[0]!==w||size[1]!==h)||(cameraStatus&&imageCameraId!==cameraStatus.cameraId))){
        resetImagePoints('Změnil se objektiv nebo formát. Označ čtyři rohy znovu.');
    }
    $('#preview').querySelectorAll('i').forEach(n=>n.remove());
    if(w&&h)pixels.forEach(([u,v],i)=>{
        const m=document.createElement('i');m.textContent=i+1;m.style.left=(100*u/w)+'%';m.style.top=(100*v/h)+'%';$('#preview').append(m);
    });
    const ready=!cameraError&&w&&h&&currentImageMatchesStatus();
    spatial.refresh();
    refreshController();
    $('#points').textContent=!ready?feed.waiting:`${feed.label} · ${Math.min(4,pixels.length)}/4 rohů`+(pixels.length===5&&capture?.checkPoint?' + kontrolní bod':'');
    $('#undo').disabled=$('#reset-image').disabled=!pixels.length;
    $('#solve').disabled=saving||!(ready&&capture?.state==='complete'&&capture.points.length===4&&pixels.length>=4);
}
img.onclick=e=>{
    const rect=img.getBoundingClientRect();
    if(cameraError||!img.naturalWidth||!currentImageMatchesStatus()||pixels.length>=(capture?.checkPoint?5:4))return;
    size=[img.naturalWidth,img.naturalHeight];
    imageCameraId=cameraStatus?.cameraId??null;
    pixels.push([(e.clientX-rect.left)*img.naturalWidth/rect.width,(e.clientY-rect.top)*img.naturalHeight/rect.height]);saveDraft();draw();
};
$('#undo').onclick=()=>{pixels.pop();saveDraft();draw();};
$('#reset-image').onclick=()=>{resetImagePoints('Klikni na čtyři rohy v obraze ve stejném pořadí jako v Questu.');draw();};
if(feed.iphone){
    void pollImage();
    window.addEventListener('pagehide',()=>{if(imageUrl)URL.revokeObjectURL(imageUrl);},{once:true});
}else{
    img.onerror=()=>{cameraError=true;draw();setTimeout(connectCamera,2000);};
    connectCamera();
}
async function poll(){
    if(feed.statusUrl){
        try{cameraStatus=await readCameraStatus(feed);}catch{cameraStatus=null;}
    }
    try{
        const r=await fetch('/api/calibration',{cache:'no-store'}), data=await r.json();const live=data.capture;
        const available=live??(capture?.session===data.storedCapture?.session?capture:data.storedCapture);
        if(available?.state==='active'||available?.state==='complete'){
            if(previousSession&&previousSession!==available.session){
                let saved;
                try {saved=JSON.parse(localStorage.getItem(completedDraftKey));} catch {}
                pixels.length=0;
                if(saved?.session===available.session){
                    pixels.push(...saved.pixels);size=saved.size;
                    imageCameraId=saved.cameraId??(size&&feed.statusUrl?LEGACY_MOBILE_CAMERA_ID:null);
                }else{
                    size=null;imageCameraId=null;
                    $('#result').textContent='Nové měření. Vyber rohy znovu.';
                }
            }
            const changed=previousSession!==available.session||capture?.revision!==available.revision||capture?.state!==available.state;
            previousSession=available.session;capture=available;
            if(changed)saveDraft();
        }else if(capture?.state!=='complete'){
            capture=live;
        }
        let status;
        if(capture?.state==='complete'){
            status=(live?.state==='complete'?'Quest · 4/4 rohů uloženo':'Uložená podlaha · 4/4 rohů')+(capture.checkPoint?' + kontrolní bod':'');
            const sides=capture.points.map(([x,,z],i)=>{
                const j=(i+1)%4,[nextX,,nextZ]=capture.points[j];
                const cm=(100*Math.hypot(nextX-x,nextZ-z)).toLocaleString('cs-CZ',{minimumFractionDigits:1,maximumFractionDigits:1});
                return (i+1)+'–'+(j+1)+' '+cm+' cm';
            });
            status+=' · '+sides.join(' · ');
            if(live?.alignmentRequired)status+=' · drž levou spoušť, pak podrž pravé B a potvrď původní rohy 1 a 2 pravou spouští';
            else if(live?.state==='complete')status+=' · zarovnáno · B pro terče, levá spoušť + B pro novou podlahu';
            else status+=' · pro živou hru ověř zarovnání v brýlích';
        }else if(live?.state==='active')status='Quest · '+live.points.length+'/4 rohů';
        else if(live?.state==='cancelled')status='Quest · nedokončené měření přerušeno';
        else status=data.enabled?'Quest · čekám na zahájení kalibrace':'Příjem ladicích dat je vypnutý.';
        $('#quest').textContent=status;
    }catch{$('#quest').textContent=capture?.state==='complete'?'Quest odpojen · čtyři uložené rohy k dispozici':'Observer je odpojený.';}
    draw();setTimeout(poll,700);
}
poll();
$('#solve').onclick=async()=>{
    if(saving||$('#solve').disabled)return;
    saving=true;
    draw();
    try{
        const width=img.naturalWidth,height=img.naturalHeight;
        const best=fitCameraCapture({capture,pixels,width,height,horizontalFov:$('#fov').value ? $('#fov').valueAsNumber : null});
        const check=best.checkErrorPx===null?' · výška neověřena':' · zvednutý bod '+best.checkErrorPx.toFixed(1)+' px';
        const outcome=await saveStationCamera(feed,best,capture,imageCameraId);
        $('#result').textContent=outcome.message+(outcome.saved?' '+(best.fovRange?'Odhad úhlu ':'Úhel ')+best.fov.toFixed(1)+'° · chyba rohů '+best.rmsPx.toFixed(1)+' px'+check+`. V observeru vyber ${feed.label}. Po přesunu kamery nebo změně zoomu ji znovu zaměř.`:'');
    }catch(e){$('#result').textContent=e.message;}
    finally{saving=false;draw();}
};
