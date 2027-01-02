import {initEngine} from '../shared/runtime-info.js';
import {createDread} from './dread.js';
import {installQuest} from './xr.js';
import {createScene} from './scene.js';

/** @param {string} id */
function el(id){
    const node=document.getElementById(id);
    if(!node)throw Error(id);
    return node;
}
const canvas=/** @type {HTMLCanvasElement} */(el('gpu-canvas'));
const guide=/** @type {HTMLDialogElement} */(el('guide'));
const params=new URLSearchParams(location.search);
const belfry=params.get('training')==='2';
const training=belfry||params.get('training')==='1';
if(training){
    document.title='Trénink řetězů · Strážce rokle';
    el('area').textContent='Trénink řetězů';
    el('hud').classList.add('training');
    canvas.setAttribute('aria-label','Trénink řetězů, pohled z první osoby');
    el('goal').textContent='Trénink';
    el('objective').textContent='Strážce neútočí a po porážce si doplní životy. Zachyť se za rameno, přehoupni se mu za záda a zasáhni pečeť na šíji.';
    el('close').textContent='Zpět do arény';
    const change=/** @type {HTMLAnchorElement} */(el('course'));
    change.hidden=false;
    const url=new URL(location.href);
    url.searchParams.set('training',belfry?'1':'2');
    change.href=url.href;
    change.textContent=belfry?'Trénink u bosse  ↗':'Koruna větrů  ↗';
    if(belfry){
        const south=params.get('route')==='south';
        const startLink=/** @type {HTMLAnchorElement} */(el('route'));
        const destination=new URL(location.href);
        if(south)destination.searchParams.delete('route');
        else destination.searchParams.set('route','south');
        startLink.hidden=false;
        startLink.href=destination.href;
        startLink.textContent=south?'Blízký start  ↗':'Jižní terasa  ↗';
        document.title='Koruna větrů · Strážce rokle';
        el('area').textContent=south?'Jižní terasa':'Koruna větrů';
        el('realm').textContent='THALASSA';
        el('guide-area').textContent='KORUNA VĚTRŮ';
        canvas.setAttribute('aria-label','Koruna větrů, let mezi sloupy');
        el('goal').textContent='Souboj';
        el('objective').textContent='Hák se zachytí i na zdi nebo na pohybujícím se Strážci do 26 m. Jeho rázovou vlnu přeskoč nebo vykryj štítem. Rychlý sek ubere 24 HP, zásah do pečeti na šíji za letu 100 HP.';
        el('cables').textContent='Pro přímý let miř mezi sloupy a drž Q + E. Pro ostrou zatáčku se zhoupni na levém háku, zamiř na pravý sloup, pusť Q a drž E. Stejnou rukou můžeš vystřelit znovu až po návratu háku. W navíjí řetěz, S ho povoluje. A / D řídí směr.';
        el('slow').textContent='Na zemi míříš skok. Za letu zpomalíš čas pro změnu úchytu. Obojí spotřebovává výdrž.';
        el('thrust').textContent='Krátký odraz vpřed za dílek výdrže. Část rychlosti získáš i pouhým načasováním puštění.';
    }
    guide.querySelector('figure')?.remove();
}
const engine=await initEngine(canvas,{backend:params.get('backend')==='webgl'?'webgl':'auto'});
const resize=()=>{
    if(engine.xr.isPresenting)return;
    const dpr=Math.min(devicePixelRatio,1.35);
    engine.resize(Math.max(1,Math.round(canvas.clientWidth*dpr)),Math.max(1,Math.round(canvas.clientHeight*dpr)));
};
resize();
const content=await createScene(engine,training,belfry).catch(error=>{
    el('hint').textContent='Mapu se nepodařilo načíst. '+String(error);
    el('result').textContent='FAIL: '+String(error);
    throw error;
});
let disposed=false,drag=false,locked=false;
let dragOnly=typeof canvas.requestPointerLock!=='function';
document.addEventListener('pointerlockerror',()=>{dragOnly=true;});
/** @param {import('../../js/engine.d.ts').RimInput} input */
function send(input){if(!disposed)engine.scene.rimInput(input);}
const held=new Set();
function movement(){
    send({movement:[Number(held.has('KeyD'))-Number(held.has('KeyA')),Number(held.has('KeyW'))-Number(held.has('KeyS'))],
        sprint:held.has('ShiftLeft')||held.has('ShiftRight')});
}
function cancel(){drag=false;held.clear();send({reset:true,sprint:false});}
function restart(){
    if(disposed)return;
    cancel();content.restart();canvas.focus();update();
}
function help(){
    cancel();document.exitPointerLock?.();send({pause:true});guide.showModal();
}
el('restart').onclick=restart;
el('help').onclick=help;
el('close').onclick=()=>guide.close();
guide.onclose=()=>{canvas.focus();send({pause:false});};
if(!document.fullscreenEnabled)el('full').style.display='none';
el('full').onclick=async()=>{
    if(document.fullscreenElement)await document.exitFullscreen();
    else await document.documentElement.requestFullscreen();
    canvas.focus();
};
const dread=createDread(belfry);
const sound=el('sound');
let muted=false;
function toggleSound(){
    muted=!muted;
    sound.setAttribute('aria-pressed',String(!muted));
    sound.title=muted?'Zapnout zvuk (M)':'Ztlumit zvuk (M)';
    dread.setMuted(muted);
    if(!muted)dread.start();
}
sound.onclick=toggleSound;
/** @param {string} code @param {boolean} down */
function hook(code,down){
    const hand=code==='KeyQ'?0:1;
    const attached=()=>!!engine.scene.rimState?.duel?.hooks[hand];
    const before=attached();
    send({hook:[hand,down]});
    const after=attached();
    if(before!==after)dread.hook(hand,after);
}
const motionKeys=['KeyW','KeyA','KeyS','KeyD','ShiftLeft','ShiftRight'];
window.addEventListener('keydown',e=>{
    if(disposed||engine.xr.isPresenting||e.altKey||e.ctrlKey||e.metaKey)return;
    const k=e.code;
    if(k==='KeyM'){if(!e.repeat)toggleSound();return;}
    if(guide.open){if(k==='KeyH'&&!e.repeat)guide.close();return;}
    if(k==='Space')e.preventDefault();
    if(e.repeat)return;
    if(motionKeys.includes(k)||['Space','KeyX','KeyZ','KeyC','KeyQ','KeyE','Digit1','Digit2'].includes(k))dread.start();
    if(motionKeys.includes(k)){held.add(k);movement();}
    if(k==='KeyH')help();
    if(k==='KeyR')restart();
    if(k==='KeyX')send({slash:1});
    if(k==='KeyZ')send({guard:true,slash:0});
    if(k==='KeyC')send({dash:true});
    if(k==='Space')send({aim:true});
    if(k==='KeyQ'||k==='KeyE')hook(k,true);
    if(k==='Digit1'||k==='Digit2')send({swap:k==='Digit1'?0:1});
});
window.addEventListener('keyup',e=>{
    if(guide.open||engine.xr.isPresenting)return;
    if(held.delete(e.code))movement();
    if(e.code==='KeyZ')send({guard:false});
    if(e.code==='Space')send({aim:false});
    if(e.code==='KeyQ'||e.code==='KeyE')hook(e.code,false);
});
canvas.oncontextmenu=e=>e.preventDefault();
canvas.onpointerdown=e=>{
    if(disposed||guide.open||engine.xr.isPresenting)return;
    dread.start();
    canvas.focus();
    if(!locked){
        drag=true;
        canvas.setPointerCapture(e.pointerId);
        if(e.button===0&&!dragOnly){
            // Embedded browsers can disable pointer lock. Keep drag-look available.
            try{canvas.requestPointerLock()?.catch(()=>{dragOnly=true;});}catch{dragOnly=true;}
            return;
        }
    }
    if(e.button===0)send({slash:1});
    if(e.button===2)send({guard:true,slash:0});
};
window.addEventListener('pointerup',e=>{drag=false;if(e.button===2)send({guard:false});});
canvas.addEventListener('pointercancel',cancel);
document.addEventListener('pointerlockchange',()=>{
    locked=document.pointerLockElement===canvas;
    if(!locked)cancel();
});
window.addEventListener('mousemove',e=>{
    if(!guide.open&&!engine.xr.isPresenting&&(locked||drag))send({look:[e.movementX,e.movementY]});
});
window.addEventListener('blur',cancel);
window.addEventListener('resize',resize);
document.addEventListener('visibilitychange',()=>{
    if(engine.xr.isPresenting)return;
    if(document.hidden)cancel();
    send({pause:document.hidden||guide.open});
});
const bars=Array.from(el('energy').children);
let nextFpsUpdate=0;
function update(){
    if(disposed)return;
    const state=engine.scene.rimState,d=state?.duel;
    if(!state||!d)return;
    const patrol=d.patrol;
    content.lightSeal((training||patrol?.phase==='battle') && d.hp>0);
    el('mission').hidden=!training&&(!patrol||d.awake);
    const count=d.hooks.filter(Boolean).length;
    if(belfry){
        if(!document.hidden && performance.now()>=nextFpsUpdate){
            nextFpsUpdate=performance.now()+500;
            const fps=Math.round(engine.renderer_stats().fps);
            el('realm').textContent=fps>0?'THALASSA  ·  '+fps+' FPS':'THALASSA';
        }
        const mode=d.swinging?'Let na laně':count===2?'Dvojitý úchop':count?'Zachyceno':d.speed?'Volný let':d.bossTravel>0?'Souboj se Strážcem':'Zlaté kruhy';
        el('mission').textContent=mode+(d.speed?'   ·   '+d.speed+' m/s':'');
        el('hook0').textContent=d.hooks[0]?'Držím':d.returning[0]?'Navíjím…':d.assist[0]?'Levý sloup':'Levý hák';
        el('hook1').textContent=d.hooks[1]?'Držím':d.returning[1]?'Navíjím…':d.assist[1]?'Pravý sloup':'Pravý hák';
        el('sight').classList.toggle('dive',d.dive);
    }else if(training){
        el('mission').textContent=['Oba háky připravené','Volný oblouk   ·   1 / 2','Dvojitý úchop   ·   2 / 2'][count];
    }else if(patrol && !d.awake){
        const target=patrol.target;
        el('mission').textContent=target
            ? 'Poraz hlídky   '+(patrol.total-patrol.remaining)+' / '+patrol.total+'    ·    '+
                ['↑','↗','→','↘','↓','↙','←','↖'][(Math.round(target.angle*4/Math.PI)+8)%8]+' '+target.distance+' m'
            : 'Strážce opouští trůn';
    }
    const focus=patrol?.focus;
    const king=d.awake||patrol?.phase==='leap';
    const target=king?{hp:d.hp,maxHp:d.maxHp,id:-1,hunter:false}:focus;
    const enemy=el('enemy');
    enemy.hidden=!target;
    if(target){
        const id=String(target.id);
        const fill=el('boss');
        if(enemy.dataset.id!==id){
            enemy.dataset.id=id;
            enemy.dataset.kind=king?'warden':target.hunter?'hunter':'sentry';
            el('foe').textContent=king?'Strážce rokle':target.hunter?'Havran':'Rudý rónin';
            fill.style.transition='none';
        }else fill.style.transition='';
        el('points').textContent=target.hp+' / '+target.maxHp+' HP';
        fill.style.width=(target.hp/target.maxHp*100)+'%';
    }
    el('life').style.width=state.health+'%';
    bars.forEach((b,i)=>{if(b instanceof HTMLElement)b.style.setProperty('--value',Math.min(100,Math.max(0,100*(state.player.stamina.value-i)))+'%');});
    el('sight').classList.toggle('near',!!d.anchor);
    el('hook0').classList.toggle('on',!!d.hooks[0]);
    el('hook1').classList.toggle('on',!!d.hooks[1]);
    el('off').textContent=d.shield?'Štít':'Meč';
    el('main').textContent=d.pistol?'Pistole':'Meč';
    el('message').textContent=state.dead?'Padl jsi · R pro nový pokus':!d.hp?'Strážce poražen · R pro nový pokus':
        d.feedback||(d.windup?'Přichází vlna':'');
    el('hint').textContent=state.player.aiming?(state.player.target?'Pusť mezerník pro skok':'Pusť mezerník pro skok na místě'):
        state.timeScale<.9?'Zpomalení času':d.guard?'Kryt':
        belfry?(d.swinging?(d.speed>=17?(count===1?'Přehoď hák na protější sloup':'Pusť háky a přeleť k bossovi'):'C  Odraz   ·   A / D  Směr'):
            count?'A / D  Oblet   ·   Druhý hák brzdí':
            d.speed?'Mezerník  Zpomalit   ·   X  Sek':
            d.assist.every(Boolean)?'Drž Q + E a mezi sloupy oba háky pusť':'Zamiř na kámen nebo na Strážce a drž Q nebo E'):
        training?(count===2?'X  Sek mečem   ·   S  Oddálit':
            count===1?'A / D  Oblouk   ·   W / S  Délka   ·   Puštěním vyletíš':
            'Drž Q nebo E a vyboč pomocí A / D'):
        !locked?(dragOnly?'Táhni myší pro rozhlížení':'Klikni do hry pro rozhlížení'):
        !d.awake?'X / Z · útok     /     Mezerník · skok':d.hp?'Najdi pečeť na šíji':'';
}
// Independent controller grip rays are available in the standalone Quest app.
if(!training)installQuest(engine,restart,resize,()=>{if(!muted)dread.start();});
const hud=setInterval(update,80);
update();
window.addEventListener('pagehide',()=>{
    disposed=true;dread.dispose();clearInterval(hud);window.removeEventListener('resize',resize);engine.dispose();
},{once:true});
window.addEventListener('pageshow',e=>{if(e.persisted&&disposed)location.reload();});
document.documentElement.dataset.rendererBackend=engine.renderer_backend();
document.documentElement.dataset.ready='true';
Reflect.set(window,'render_game_to_text',()=>JSON.stringify(engine.scene.rimState));
if(params.has('verify')){
    import('./verify.js').then(m=>m.verify(engine,canvas,content.restart,content.storm,content.prisoner,content.fire)).then(message=>{
        el('result').textContent='PASS: '+message;
    }).catch(error=>{el('result').textContent='FAIL: '+String(error);console.error(error);});
}
