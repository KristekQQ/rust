import {externalCameraFeed,iphoneStation,stationOperator} from './external-camera-feed.mjs';

const $=selector=>document.querySelector(selector);
const frame=$('#observer'),params=new URLSearchParams(location.search);
const viewerOnly=params.get('viewer')==='1';
const cameraButtons=[...document.querySelectorAll('[data-camera]')];
const externalButtons=cameraButtons.filter(button=>button.dataset.camera==='external');
const calibrationLinks=[...document.querySelectorAll('[data-calibration-feed]')];
const viewUrl=new URL(frame.src);
let activeFeed=externalCameraFeed(params.get('feed'));
let activeCamera='side',floorCapture=null;
const stationCameras=new Map();
let stationCheckedAt=-Infinity,stationLoaded=false;

function showCamera(camera,feed){
    cameraButtons.forEach(button=>button.setAttribute('aria-pressed',String(
        button.dataset.camera===camera&&(camera!=='external'||button.dataset.feed===feed.id),
    )));
}

function loadView(camera,feed){
    viewUrl.searchParams.set('camera',camera);
    if(feed.id==='mobile')viewUrl.searchParams.set('feed',feed.id);
    else viewUrl.searchParams.delete('feed');
    if(frame.src!==viewUrl.href)frame.src=viewUrl.href;
}

if(iphoneStation){
    viewUrl.searchParams.set('iphone','1');
    if(stationOperator)viewUrl.searchParams.set('operator','1');
    if(stationOperator && params.get('record')==='1')viewUrl.searchParams.set('record','1');
    document.querySelector('[data-camera="external"][data-feed="mobile"]').textContent='iPhone';
    document.querySelector('[data-calibration-feed="mobile"]').textContent='Kalibrace iPhonu';
}
if(viewerOnly){
    document.querySelector('.actions').style.display='none';
    for(const link of calibrationLinks)if(!stationOperator||link.dataset.calibrationFeed!=='mobile')link.remove();
}
if(params.get('backend')==='webgl')viewUrl.searchParams.set('backend','webgl');
if(params.get('tv')==='1'){
    viewUrl.searchParams.set('tv','1');
    document.body.classList.add('tv-dashboard');
}
if(params.get('source')==='native'){
    viewUrl.searchParams.set('source','native');$('#mode').textContent='BRÝLE';
    $('#notice').textContent='Skutečný stav scény z brýlí: ovoce, řezy, objekty a jejich pohyb. Čekám na nativní přenos.';
}
if(params.get('camera')==='external')activeCamera='external';
showCamera(activeCamera,activeFeed);
loadView(activeCamera,activeFeed);
let worker=null,metrics={},lastMode='';
const stage=document.querySelector('.stage'),fullscreenButton=$('#fullscreen');
function fullscreenState(){
    const active=document.fullscreenElement===stage||stage.classList.contains('stage-expanded');
    fullscreenButton.setAttribute('aria-pressed',String(active));
    const label=active?'Ukončit celou obrazovku':'Celá obrazovka';
    fullscreenButton.title=label;fullscreenButton.setAttribute('aria-label',label);
    document.body.classList.toggle('observer-expanded',active);
    // The camera is a same-origin iframe. Preserve its live layers and recorder.
    frame.contentDocument?.body?.classList.toggle('observer-clean',active);
}
function closeExpanded(){stage.classList.remove('stage-expanded');fullscreenState();}
fullscreenButton.onclick=async()=>{
    if(document.fullscreenElement===stage){await document.exitFullscreen();return;}
    if(stage.classList.contains('stage-expanded')){closeExpanded();return;}
    try{if(!stage.requestFullscreen)throw Error('Fullscreen unavailable');await stage.requestFullscreen();}
    catch{stage.classList.add('stage-expanded');}
    fullscreenState();
};
document.addEventListener('fullscreenchange',fullscreenState);
function exitPresentation(){
    if(document.fullscreenElement===stage)void document.exitFullscreen();
    else if(stage.classList.contains('stage-expanded'))closeExpanded();
}
function exitExpandedOnEscape(event){
    if(event.key==='Escape')exitPresentation();
}
document.addEventListener('keydown',exitExpandedOnEscape);
const wsUrl=new URL('/observer',location.href);wsUrl.protocol=location.protocol==='https:'?'wss:':'ws:';
$('#demo').onclick=()=>{
    if(viewerOnly)return;
    if(params.get('source')==='native'){location.href='./?demo=1';return;}
    worker?.terminate();worker=new Worker(new URL('./demo-worker.js',import.meta.url),{type:'module',name:'observer-demo-source'});
    worker.onmessage=({data})=>{if(data.error)$('#error').textContent=data.error;};
    worker.postMessage({type:'start',url:wsUrl.href});$('#demo').textContent='Spustit znovu';$('#pause').disabled=false;$('#error').textContent='';
    $('#pause').textContent='Pozastavit zdroj';$('#pause').dataset.paused='0';
};
$('#pause').onclick=()=>{const value=$('#pause').dataset.paused!=='1';$('#pause').dataset.paused=value?'1':'0';worker?.postMessage({type:'pause',value});$('#pause').textContent=value?'Pokračovat':'Pozastavit zdroj';};
cameraButtons.forEach(button=>button.onclick=()=>{
    activeCamera=button.dataset.camera;
    const feed=button.dataset.feed?externalCameraFeed(button.dataset.feed):activeFeed;
    showCamera(activeCamera,feed);
    if(feed!==activeFeed){activeFeed=feed;loadView(activeCamera,feed);}
    else frame.contentWindow.postMessage({type:'camera',camera:activeCamera},location.origin);
});
const glowButton=$('#glow');
glowButton.onclick=()=>{
    const enabled=glowButton.getAttribute('aria-pressed')!=='true';
    glowButton.setAttribute('aria-pressed',String(enabled));
    frame.contentWindow.postMessage({type:'glow',enabled},location.origin);
};
$('#compare').onclick=()=>{const view=new URL(frame.src);view.searchParams.set('camera','player');window.open(view,'apollo-observer-second','width=960,height=640');};
frame.addEventListener('load',()=>{
    fullscreenState();
    const view=frame.contentDocument;
    view?.addEventListener('keydown',exitExpandedOnEscape);
    // The regular exit button is hidden during presentation.
    view?.addEventListener('dblclick',exitPresentation);
    view?.addEventListener('click',event=>{
        if(event.pointerType==='touch' && stage.classList.contains('stage-expanded'))closeExpanded();
    });
    frame.contentWindow.postMessage({type:'camera',camera:activeCamera},location.origin);
    frame.contentWindow.postMessage({type:'calibrated-floor',capture:floorCapture},location.origin);
    if(glowButton.getAttribute('aria-pressed')==='false')frame.contentWindow.postMessage({type:'glow',enabled:false},location.origin);
});
window.addEventListener('message',event=>{
    if(event.origin!==location.origin||event.source!==frame.contentWindow)return;
    if(event.data.type==='observer-debug-capabilities'){
        let button=$('#debug-bounds-toggle');
        if(!event.data.bounds){button?.remove();return;}
        if(!button){button=document.createElement('button');button.id='debug-bounds-toggle';button.textContent='Debug AABB';button.setAttribute('aria-pressed','false');button.title='Hranice objektů, částí, glow a oblasti SSR. Jen debug sestavení.';
            button.onclick=()=>{const enabled=button.getAttribute('aria-pressed')!=='true';button.setAttribute('aria-pressed',String(enabled));frame.contentWindow.postMessage({type:'debug-bounds',enabled},location.origin);};
            $('#glow').before(button);
        }return;
    }
    if(event.data.type==='error'){$('#error').textContent=event.data.error;return;}
    if(event.data.type!=='observer-metrics')return;
    metrics=event.data;
    if(metrics.healthy&&$('#error').textContent)$('#error').textContent='';
    const age=Number.isFinite(metrics.ageMs)?Math.max(0,Math.round(metrics.ageMs)):null;
    $('#age').innerHTML=(age===null?'—':age)+' <small>ms</small>';
    const state=metrics.presentation??'waiting';
    const label=state==='paused'?'Přenos pozastaven · poslední zobrazený stav':state==='delayed'?'Zpoždění přenosu':metrics.replay?'Záznam':'Přenos v pořádku';
    const indicator=$('#connection');indicator.dataset.state=state;
    indicator.textContent=state==='paused'?'Ⅱ':state==='waiting'?'○':'●';
    indicator.title=label;indicator.setAttribute('aria-label',label);
    $('#age').title=`Nejistota ±${Math.ceil(metrics.uncertaintyMs??0)} ms`;
    $('#rate').innerHTML=(metrics.kibPerSec??0).toFixed(0)+' <small>KiB/s</small>';
    if($('#fruit'))$('#fruit').textContent=metrics.state?.flying?.length??0; if($('#pieces'))$('#pieces').textContent=metrics.state?.fragments??0;
    $('#swords').textContent=metrics.state?.swords??0;$('#head').textContent=metrics.state?.head?1:0;
    const mode=metrics.replay?'ZÁZNAM':metrics.mode==='demo'?'UKÁZKA':'BRÝLE';
    if(mode!==lastMode){$('#mode').textContent=mode;lastMode=mode;}
});
window.addEventListener('pagehide',()=>{worker?.postMessage({type:'stop'});worker?.terminate();},{once:true});
globalThis.observerDemo={get metrics(){return metrics;},get source(){return worker;},start:()=>$('#demo').click(),pause:()=>$('#pause').click()};
if(!viewerOnly&&params.has('demo')&&params.get('source')!=='native')$('#demo').click();

function updateExternalButtons(){
    for(const button of externalButtons){
        const {label,poseKey}=externalCameraFeed(button.dataset.feed);
        let saved=stationCameras.get(button.dataset.feed);
        if(!saved)try{saved=JSON.parse(localStorage.getItem(poseKey));}catch{}
        button.hidden=!saved||(iphoneStation&&button.dataset.feed!=='mobile');
        const aligned=saved&&floorCapture?.state==='complete'&&floorCapture.session===saved.session&&!floorCapture.alignmentRequired;
        button.title=aligned?`${label} · kalibrovaný pohled`:`${label} · ověř zarovnání herní plochy v Questu`;
    }
    if(stationLoaded&&activeCamera==='external'&&externalButtons.find(button=>button.dataset.feed===activeFeed.id).hidden){
        activeCamera='side';showCamera(activeCamera,activeFeed);
        frame.contentWindow.postMessage({type:'camera',camera:activeCamera},location.origin);
    }
}
updateExternalButtons();
window.addEventListener('storage',updateExternalButtons);
async function checkCalibration() {
    try {
        if(performance.now()-stationCheckedAt>5000){
            stationCheckedAt=performance.now();
            const profiles=await Promise.all(externalButtons.map(async button=>{
                const feed=button.dataset.feed;
                const r=await fetch('/api/station-camera?feed='+encodeURIComponent(feed),{cache:'no-store',signal:AbortSignal.timeout(2000)});
                if(r.ok)stationCameras.set(feed,(await r.json()).pose);
                return r.ok;
            }));
            stationLoaded=profiles.every(Boolean);
        }
        const {enabled,capture,storedCapture}=await (await fetch('/api/calibration',{cache:'no-store'})).json();
        // Keep the calibrated tripod view during Quest realignment. The viewer
        // uses alignmentRequired to mark the guide and gate depth compositing.
        floorCapture=capture??storedCapture??null;
        for(const link of calibrationLinks)link.hidden=!enabled&&link.dataset.calibrationFeed!=='mobile';
        frame.contentWindow.postMessage({type:'calibrated-floor',capture:floorCapture},location.origin);
        updateExternalButtons();
    } catch {}
    setTimeout(checkCalibration,1500);
}
checkCalibration();
