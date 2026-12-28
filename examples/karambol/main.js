import {playVR,preferGL,reportXR} from './xr.js';
/** @param {string} selector */
const $ = selector => /** @type {HTMLElement} */ (document.querySelector(selector));
const film=/** @type {HTMLVideoElement} */ ($('#film'));
const canvas=/** @type {HTMLCanvasElement} */ ($('#club'));
const loading=$('#load'), note=$('#note');
const views=/** @type {HTMLButtonElement[]} */ ([...document.querySelectorAll('[data-view]')]);
const rates=[1,0.5,0.25,2];
const phases=['AI míří','Koule v pohybu','Zásah žluté','Zásah červené','Karambol +1'];
/** @type {() => void} */
let resize;
/** @type {import('./karambol_web.js').Demo | undefined} */
let scene;
/** @type {AudioContext | undefined} */
let audio;
let animation=0, noticeTimer=0, immersive=false, capable=false;
let paused=false, last=0, status=-1, speed=0, recording=false, sound=false;
/** @param {string} text */
function notify(text){
    clearTimeout(noticeTimer);
    note.textContent=text;
    note.hidden=false;
    noticeTimer=setTimeout(()=>note.hidden=true,2400);
}
/** @param {HTMLElement} button @param {string} text */
function label(button,text){
    button.setAttribute('aria-label',text);
    button.title=text;
}
/** @param {boolean} value */
function play(value){
    paused=!value;
    label($('#pause'),paused?'Pokračovat':'Pozastavit');
    $('#pause path').setAttribute('d',paused?'M4 2L18 10L4 18Z':'M4 3h4v14H4zm8 0h4v14h-4z');
    last=0;
    if(recording){
        if(!value)film.pause();
        else film.play().catch(()=>{play(false);notify('Spusť záznam tlačítkem přehrávání.');});
    }
}
function fallback(){
    if(recording)return;
    recording=true;
    vr.disabled=false;
    canvas.hidden=true;
    $('#score').hidden=$('#cameras').hidden=$('#sound').hidden=true;
    loading.hidden=true;
    $('#phase').textContent='Záznam hry AI';
    film.hidden=false;
    film.src='./karambol.mp4';
    film.playbackRate=rates[speed];
    film.onerror=()=>{loading.textContent='Záznam se nepodařilo načíst. Zkus obnovit stránku.';loading.hidden=false;};
    play(!paused);
}
/** @param {number} kind @param {number} force */
function impact(kind,force){
    if(!sound||force<0.035||audio?.state!=='running')return;
    const t=audio.currentTime, [lo,hi,decay]=[[610,1860,.055],[1340,3240,.038],[167,438,.085]][kind];
    for(const freq of [lo,hi]){
        const osc=audio.createOscillator(), gain=audio.createGain();
        osc.frequency.value=freq;
        gain.gain.setValueAtTime(Math.min(.13,.072*Math.sqrt(force)),t);
        gain.gain.exponentialRampToValueAtTime(.0001,t+decay);
        osc.connect(gain).connect(audio.destination);osc.start(t);osc.stop(t+decay);
    }
}
/** @param {number} dt */
function paint(dt){
    if(!scene||recording||immersive)return;
    const next=scene.frame(dt);
    for(let i=0;i<3;i++)impact(i,scene.impact(i));
    if(next===status)return;
    status=next;
    $('#phase').textContent=phases[status&7];
    $('#points').textContent=String(status>>>17);
    $('#shots').textContent=String((status>>>3)&16383);
}
/** @param {number} time */
function frame(time){
    if(recording||immersive)return;
    try{
        if(!paused&&!document.hidden)paint(last?Math.min((time-last)/1000,.1)*rates[speed]:0);
        last=time;
        animation=requestAnimationFrame(frame);
    }catch(error){reportXR('error',error);fallback();}
}
$('#pause').onclick=()=>play(paused);
$('#restart').onclick=()=>{
    if(recording)film.currentTime=0;
    else if(scene){scene.reset();paint(0);}
    play(true);
};
$('#rate').onclick=()=>{
    speed=(speed+1)%rates.length;
    film.playbackRate=rates[speed];
    $('#rate').textContent=String(rates[speed]).replace('.',',')+'×';
};
$('#sound').onclick=async()=>{
    try{
        audio??=new AudioContext();await audio.resume();sound=!sound;
        label($('#sound'),sound?'Vypnout zvuk':'Zapnout zvuk');
        $('#waves').setAttribute('d',sound?'M16 8Q20 12 16 16M19 5Q26 12 19 19':'M16 9l6 6m0-6-6 6');
    }catch{notify('Zvuk není v tomto prohlížeči dostupný.');}
};
$('#share').onclick=async()=>{
    const url=location.origin+location.pathname;
    try{
        if(navigator.share){await navigator.share({title:document.title,url});return;}
        await navigator.clipboard.writeText(url);
        notify('Odkaz zkopírován');
    }catch(error){if(!(error instanceof Error && error.name==='AbortError'))window.prompt('Zkopíruj odkaz',url);}
};
if(!document.fullscreenEnabled)$('#expand').hidden=true;
$('#expand').onclick=async()=>{
    try{if(document.fullscreenElement)await document.exitFullscreen();
    else await document.documentElement.requestFullscreen();}catch{notify('Celá obrazovka není dostupná.');}
};
document.addEventListener('fullscreenchange',()=>label($('#expand'),document.fullscreenElement?'Ukončit celou obrazovku':'Celá obrazovka'));
for(const button of views)button.onclick=()=>{
    if(recording)return;
    for(const v of views)v.setAttribute('aria-pressed',String(v===button));
    if(scene){scene.view(Number(button.dataset.view));paint(0);}
};
addEventListener('keydown',e=>{
    if(immersive || guide.open)return;
    if(e.code==='Space'&&!e.repeat&&!(e.target instanceof HTMLButtonElement)){e.preventDefault();play(paused);}
    if(['1','2','3','4'].includes(e.key))views[Number(e.key)-1].click();
});
document.addEventListener('visibilitychange',()=>{last=0;});
async function start(){
    const xr=/** @type {Navigator & {xr?: {isSessionSupported(mode:string):Promise<boolean>}}} */ (navigator).xr;
    try{capable=!!(await xr?.isSessionSupported('immersive-vr'));}catch{}
    const gpuBinding=/** @type {typeof globalThis & {XRGPUBinding?:unknown}} */ (globalThis).XRGPUBinding;
    const gl=preferGL(capable,new URLSearchParams(location.search).get('backend'),navigator.userAgent);
    reportXR('support',[capable,!!navigator.gpu,!!gpuBinding,gl]);
    if(gl || (capable && (!navigator.gpu || !gpuBinding)))canvas.dataset.backend='webgl';
    else if(!navigator.gpu)return fallback();
    else if(capable)canvas.dataset.xrWebgpu='true';
    const timeout=setTimeout(fallback,22000);
    try{
        const {createScene}=await import('./scene.js');
        ({scene,resize}=await createScene(canvas,()=>paint(0)));
        if(recording){scene.free();return;}
        scene.view(Number($('[data-view][aria-pressed=true]').dataset.view));
        paint(0);
        reportXR('ready',scene.backend());
        loading.hidden=true;
        animation=requestAnimationFrame(frame);
    }catch(error){reportXR('error',error);fallback();}
    finally{clearTimeout(timeout);vr.disabled=false;}
}
const vr=/** @type {HTMLButtonElement} */ ($('#vr'));
const guide=/** @type {HTMLDialogElement} */ ($('#guide'));
$('#address').textContent=location.host+location.pathname;
$('#send').onclick=()=>{guide.close();$('#share').click();};
/** @param {string} message */
function explain(message,compat=false){
    $('#guide-text').textContent=message;
    $('#compat').hidden=!compat;
    $('#address').hidden=$('#send').hidden=compat;
    if(!guide.open)guide.showModal();
}
vr.onclick=async()=>{
    if(immersive)return;
    if(!capable)return explain('Otevři tento odkaz v prohlížeči Meta Quest Browser přímo v brýlích. Klepni na „Hrát ve VR“ a povol vstup do virtuální reality.');
    const gpu=canvas.dataset.backend!=='webgl';
    if(recording || !scene || !scene.xr_supported())return explain(gpu?
        'Prohlížeč nespojil WebGPU s brýlemi. Přepni na WebGL 2 a znovu klepni na „Hrát ve VR“.':
        '3D stůl se nenačetl. Obnov stránku v aktuálním prohlížeči Meta Quest Browser.',gpu);
    immersive=true;
    vr.disabled=true;
    canvas.dataset.presenting='true';
    cancelAnimationFrame(animation);
    try{
        await playVR(scene,impact,canvas);
    }catch(error){
        reportXR('session-error',error);
        console.warn('Karambol WebXR',error);
        const name=error instanceof Error ? error.name : '';
        if(['SecurityError','NotAllowedError'].includes(name))
            explain('Povol tomuto webu přístup k VR v nastavení prohlížeče v brýlích a zkus to znovu.');
        else if(name!=='AbortError')
            explain(gpu?'WebXR se s WebGPU nespustilo. Přepni na WebGL 2 a znovu zvol „Hrát ve VR“.':
                'Vstup do VR se nezdařil. Ukonči jiné VR aplikace a otevři odkaz přímo v prohlížeči brýlí.',gpu);
    }finally{
        immersive=false;
        vr.disabled=false;
        delete canvas.dataset.presenting;
        last=0;
        resize();
        animation=requestAnimationFrame(frame);
    }
};
start();
