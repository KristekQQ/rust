import {initEngine} from '../../js/engine.js';
import {installVR,hasHeadset} from './vr.js';
import {createScene} from './scene.js';
import {createSound} from './sound.js';
import {createInspector,gripNames} from './inspect.js';
import {createBanter} from './banter.js';
/** @typedef {import('./scene.js').Move} Move */
/** @param {string} id */
function el(id){
    const node=document.getElementById(id);
    if(!node)throw Error(id);
    return node;
}
/** @param {HTMLElement} button @param {boolean} value */
function pressed(button,value){button.setAttribute('aria-pressed',String(value));}
const icons=[
    'M9 33 26 10M6 31l6 5M18 7l7 3 6-5q1 8 6 11l-9-1-3 6q-3-7-10-8ZM16 31l7-1 3-5 3 5 8 1-7 2-3 4-2-4Z',
    'M30 7C15-1-2 17 10 29q9 8 19 1-14 3-17-7C8 14 20 7 28 11l-4 3 9-1-1-9ZM12 33C30 46 46 15 28 15c-10-1-11 10-4 10l-2-4 7 2-2 6',
    'M11 20 20 4l9 16-9-6ZM20 16v13m-9-5 5 7m13-7-5 7M3 32l10 1 7 4 7-4 10-1M8 28l-4-7m28 7 4-7',
    'M7 6l7 3 17 20-3 3L8 13ZM24 31l7-7m-2 7 6 5M33 6l-7 3-8 9m-4 5-6 7 3 2 7-6m5-6 9-7ZM9 24l7 7m-5 0-6 5',
    'M9 35l15-19m-4-5 1 9 10-1M25 5l7-2 3 7-8 7-5-5zM10 6l1 5 5 1-5 1-1 5-1-5-5-1 5-1zM30 24l1 4 5 1-5 1-1 5-1-5-5-1 5-1Z'
,
    'M20 5c1 10-13 12-13 22a13 10 0 0 0 26 0C33 18 20 15 20 5Zm-7 19h14m-7-7v14',
    'M20 3 35 9v9q-1 12-15 19Q6 30 5 18V9ZM20 10l6 9-6 10-6-10Z',
    'M24 2 7 22h11l-3 15 18-21H22ZM6 10l5 3m21 14 4 4',
    'M19 3 15 16 3 12l9 9-8 9 13-5 3 13 4-13 13 4-9-9 10-10-14 6ZM20 16l3 5-3 3-3-3Z',
    'M37 3 26 24a11 11 0 1 1-13-10ZM17 19a7 7 0 1 0 5 6l-4 1Z M10 7l4-4M30 33l6-6',
    'M31 27A15 15 0 0 1 13 5 16 16 0 1 0 31 27ZM27 7l2 5 5 2-5 2-2 5-2-5-5-2 5-2Z',
    'M5 31 28 8l8-3-3 8-23 23M5 21l14 14M3 19C6 3 22 3 29 4 19 5 12 9 9 14',
    'M3 20h28m-7-6 12 6-12 6M10 12v16m6-17 10-3m-10 21 10 3',
    'M8 36 27 9l8-6-2 10-20 23m-6-13 15 11M5 19 3 9l10 3m-8-3 10 11',
    'M20 4 6 9v10q1 10 14 17 10-6 13-14M10 29l18-18 8-4-3 8-18 18m-5-14 13 11',
    'M20 2v29l-4-7V8l4-6 4 6v16l-4 7M8 12h24M4 23l10 9m22-9-10 9M6 35h28'
];
const canvas=/** @type {HTMLCanvasElement} */(el('gpu-canvas'));
const outfit=el('outfit'),finishes=el('finishes');
const staffSkin=/** @type {HTMLSelectElement} */(el('staffSkin'));
const size=/** @type {HTMLSelectElement} */(el('size'));
const actor=/** @type {HTMLSelectElement} */(el('actor'));
const seek=/** @type {HTMLInputElement} */(el('seek'));
const params=new URLSearchParams(location.search);
const verify=params.has('verify');
const promo=params.get('promo')==='1';
const detail=params.get('detail');
const checkReplay=verify&&detail==='manga';
const audio=createSound();
const effects=Array.from(document.querySelectorAll(/** @type {'button'} */('button[data-fx]')));
const speeds=Array.from(document.querySelectorAll(/** @type {'button'} */('button[data-rate]')));
const body=document.body;

async function start(){
    const headset=await hasHeadset();
    const legacy=headset&&typeof Reflect.get(globalThis,'XRGPUBinding')!=='function';
    const engine=await initEngine(canvas,{backend:legacy||params.get('backend')==='webgl'?'webgl':'auto',
        profiling:checkReplay&&params.has('profile')});
    document.documentElement.dataset.rendererBackend=engine.renderer_backend();
    const [arena,banter]=await Promise.all([createScene(engine,()=>canvas.clientWidth/Math.max(1,canvas.clientHeight)),createBanter(el('manga'))]);
    /** @type {Move[]} */
    const moves=(await Promise.all(['attacks','spells','swords','basic','tachi'].map(async name=>{
        const response=await fetch(new URL(name+'.json',import.meta.url));
        if(!response.ok)throw Error('Chybí soubor '+name);
        return response.json();
    }))).flat();
    const mapSelect=/** @type {HTMLSelectElement} */(el('map'));
    let level=['city','cathedral'].find(s=>s===params.get('map'))??'court';
    mapSelect.value=level;
    const weapons=Array.from(document.querySelectorAll(/** @type {'button'} */('button[data-weapon]')));
    const choose=params.get('actor');
    if(choose&&Array.from(actor.options).some(o=>o.value===choose))actor.value=choose;
    const colony=()=>actor.value==='amber';
    let previousActor=colony()?'mukade':actor.value;
    if(colony())level=mapSelect.value='cathedral';
    const finish=params.get('staffSkin');
    if(finish==='moon'||finish==='star')staffSkin.value=finish;
    const height=params.get('size');
    if(height&&Array.from(size.options).some(o=>o.value===height))size.value=height;
    // Standing height, not the current knee bend. The body GLB is in metres.
    const mukade=()=>actor.value==='mukade';
    const customBody=()=>mukade()||actor.value==='porcelain';
    function ratio(){return customBody()&&Number(size.value)>0?Number(size.value)*1.8/((mukade()?1.946:1.97494)*3.36):1;}
    const initial=params.get('move')??(mukade()||colony()?'fangs':actor.value==='porcelain'?'tide':'sunder');
    let index=Math.max(0,moves.findIndex(m=>m.id===initial));
    let move=moves[index],time=0,last=0,rate=1,playing=!params.has('t')&&!verify;
    let fightWeapon=move.weapon,previewPlaying=playing;
    let byWeapon=params.has('move')||customBody();
    // Skin defaults apply until the viewer chooses a weapon or a motion.
    let keepMotion=params.has('move')||params.has('duel');
    let repeat=false,unmuted=false,manual=false,disposed=false;
    // Manga is a spectator effect. Replaying a seeded encounter is opt-in
    // only, including for previously shared links with detail=manga.
    let replayNeck=false,printedHit=false;
    let palette=move.palette;
    if(effects.some(e=>e.dataset.fx===params.get('fx'))){manual=true;palette=String(params.get('fx'));}
    const direct=(!verify||checkReplay)&&(params.has('duel')||colony());
    const firstWeapon=direct?/** @type {Move['weapon']} */(weapons.find(w=>w.dataset.weapon===params.get('duel'))?.dataset.weapon??move.weapon):move.weapon;
    const opening=direct?level:'court';
    const title=opening==='city'?'Město':opening==='cathedral'?'Katedrála':'Nádvoří';
    const status=el('status');
    status.textContent=title;
    await Promise.all([
        arena.prepare(opening,true,(name,done,total)=>{
            body.classList.add('building');
            status.textContent=done===total?'Připravuji postavy…':title+'  ·  '+done+' / '+total;
            el('loading').style.setProperty('--loaded',String(done/total));
        }),
        arena.equip(firstWeapon,actor.value,staffSkin.value,direct,!direct&&ratio()!==1,palette)
    ]);
    // The full contact-sheet test steps all outfits synchronously in one
    // session. Prime those combinations explicitly, through the same cache.
    if(verify&&!checkReplay){
        await arena.prepare(level);
        for(const who of ['warden','hunter','mukade','porcelain']){
            for(const w of weapons)
                await arena.equip(/** @type {Move['weapon']} */(w.dataset.weapon),who,'auto',true);
        }
    }
    const change=el('change');
    let revision=0,waiting=false,wantFight=direct,immersive=false;
    // A newer map, weapon or clip selection supersedes pending work. The
    // old live duel is stepped normally until the new selection is complete.
    /** @param {(Promise<void>|undefined)[]} jobs @param {()=>void} apply @param {string} [label] */
    function whenReady(jobs,apply,label='Načítám výbavu…'){
        const id=++revision;
        waiting=jobs.some(Boolean);
        change.hidden=!waiting;
        if(!waiting){apply();return;}
        change.textContent=label;
        return Promise.all(jobs).then(()=>{
            if(disposed||id!==revision)return;
            waiting=false;change.hidden=true;
            apply();
        }).catch(error=>{
            if(disposed||id!==revision)return;
            waiting=false;wantFight=!!fight;
            mapSelect.value=level;
            change.hidden=false;
            change.textContent='Nepodařilo se načíst výběr. Zkus to znovu.';
            console.error(error);
        });
    }
    const defaultYaw=-.52,defaultPitch=.158;
    let portrait=false,poseClock=0,portraitClock=0;
    const portraitPeriod=15.5;
    const portraitSeed=verify?17:params.has('seed')?Number(params.get('seed'))>>>0:Math.floor(Math.random()*4294967296);
    function maskLabel(){
        el('portraitName').textContent=mukade()?(portrait?'Zpět k útokům':'Detail stonožky'):'Detail masky';
        el('mask').title=mukade()?'Přepnout animovaný detail obličeje':'Pozastavit a přiblížit obličej';
    }
    maskLabel();
    function leavePortrait(){
        if(!portrait)return;
        portrait=false;pressed(el('mask'),false);
        maskLabel();seek.max=String(move.duration);el('hits').hidden=false;
        yaw=0;pitch=defaultPitch;zoom=1;
    }
    let yaw=Number(params.get('yaw')??defaultYaw),pitch=defaultPitch,zoom=1;
    /** @type {ReturnType<typeof arena.battle>|undefined} */
    let fight;
    /** @type {import('../../js/engine.d.ts').DuelState|undefined} */
    let state;
    const requestedHunters=params.get('hunters');
    let hunters=requestedHunters==='1'||requestedHunters==='2'||requestedHunters==='4'?
        Number(requestedHunters):params.get('duo')==='1'?2:1;
    let chains=params.get('chains')!=='0',seed=Number(params.get('seed')||17)>>>0;
    let hunterFx=params.get('hunterFx')!=='0',bossFx=params.get('bossFx')!=='0';
    let probeX=-1,probeY=-1;
    const inspector=createInspector();
    inspector.bind(camera);
    el('stepTick').onclick=()=>{if(fight){play(false);updateFight(1/90);}};
    const armView=detail==='tug';
    let normalCamera=params.get('camera')==='normal';
    const cameraToggle=el('duelCamera');
    const cameraMode=el('duelCameraMode');
    function showCameraMode(){
        pressed(cameraToggle,!normalCamera);
        cameraMode.textContent=normalCamera?'široká':'auto';
    }
    showCameraMode();
    cameraToggle.onclick=()=>{
        normalCamera=!normalCamera;
        showCameraMode();
        camera();
    };
    const hunterPins=[el('pin0'),el('pin1'),el('pin2'),el('pin3')];
    const teamVitals=el('teamVitals');
    const teamMeters=hunterPins.map((_,i)=>({row:el('teamHp'+i),health:el('health'+i)}));
    for(const [i,pin] of hunterPins.entries()){
        const color='rgb('+arena.hunterColors[i].join(' ')+')';
        pin.style.setProperty('--hunter-color',color);
        teamMeters[i].row.style.setProperty('--hunter-color',color);
    }
    const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    function camera(){
        const width=canvas.clientWidth,height=canvas.clientHeight,aspect=width/height;
        const compact=width<=760,clean=body.classList.contains('clean');
        if(fight&&state){
            const view=normalCamera?state.wide:state;
            const tugCamera=armView&&!normalCamera;
            const cinematic=!normalCamera&&!tugCamera;
            const [x,y,z]=tugCamera?state.hunter:view.target;
            const angle=view.yaw+yaw-defaultYaw;
            const nave=level==='cathedral'&&!tugCamera&&!state.colony;
            const reveal=nave?Math.max(0,Math.min(1,(view.span-4)/4)):0;
            const tilt=pitch-defaultPitch+(cinematic?(state.tilt??.263):normalCamera?state.wide.tilt:.263)*(1-reveal)-.11*reveal;
            // Widen the landing lens to keep the crown above the hunter.
            // On tall screens open the lens instead of dollying below the floor.
            const low=cinematic&&state.tilt<0;
            const span=(tugCamera?1.14:view.span)*zoom;
            // Keep the lens inside the innermost columns at every orbit angle.
            const distance=state.colony?Math.min(span*1.35,10.75-Math.abs(x)):
                nave?Math.min(span*1.35,9.45*zoom):span*1.35;
            const widthFactor=Math.max(1,(state.colony?1.57:1.08)/aspect);
            const lens=normalCamera?1:low?1.44:1+Math.min(1,state.over*7)*state.nape*.24;
            const fov=2*Math.atan(span*widthFactor*lens/(2*distance));
            const dx=distance*Math.sin(angle)*Math.cos(tilt),dz=distance*Math.cos(angle)*Math.cos(tilt),dy=Math.max(.07-y,distance*Math.sin(tilt));
            const roll=cinematic?(state.bank??state.hurt*.135):0;
            engine.setFixedCamera([x+dx,y+dy,z+dz],[-dx,-dy,-dz],[roll*Math.cos(angle),1,-roll*Math.sin(angle)],fov,aspect);
            for(const [i,pin] of hunterPins.entries()){
                const h=state.team?.[i];
                const pos=h?.position;
                const uv=h&&pos&&h.hp&&!state.over&&span>5.5&&!clean?
                    engine.worldToScreen([pos[0],pos[1]+.50,pos[2]]):null;
                pin.hidden=!uv;
                if(uv)pin.style.transform='translate('+Math.round(uv[0]*width)+'px,'+Math.round(uv[1]*height)+'px) translate(-50%,-100%)';
            }
            const mask=inspector.mask;
            if(mask)inspector.draw(fight.debugShapes(mask,width,height,probeX,probeY));
            return;
        }
        if(portrait){
            // The common guard pose gives a stable centre even when orbiting
            // the mask. Only the camera moves during this inspection.
            const scale=ratio(),distance=(mukade()?2.84:3.54)*zoom*Math.max(1,.9/aspect);
            const dx=distance*Math.sin(yaw)*Math.cos(pitch),dz=distance*Math.cos(yaw)*Math.cos(pitch);
            const inset=clean||compact?0:distance*aspect*.074;
            const dy=distance*Math.sin(pitch);
            const [cx,cy,cz]=mukade()?[0,5.75,.39]:[.20,5.88,.45];
            engine.setFixedCamera([(dx+cx-inset*Math.cos(yaw))*scale,(dy+cy)*scale,(dz+cz+inset*Math.sin(yaw))*scale],
                [-dx,-dy,-dz],[0,1,0],.565,aspect);
            return;
        }
        // A gentle pedestal follows the wind-up. Each clip starts and ends
        // with the same lens and aim, including when cycling the whole set.
        const arc=(/** @type {number} */ start,/** @type {number} */ rise,/** @type {number} */ fall,/** @type {number} */ end)=>{
            const u=Math.max(0,Math.min(1,(time-start)/(rise-start),(end-time)/(end-fall)));
            return u*u*(3-2*u);
        };
        const leap=move.id==='petal'?arc(.21,.76,1.04,1.69):move.id==='leap'?arc(.24,.91,1.30,1.91):0;
        const lift=move.id==='sunder'?arc(.2,.87,1.32,1.79):move.id==='cast'?arc(.24,1.11,1.68,2.4):move.id==='cross'?arc(1.37,1.8,2.17,2.83)*.49:0;
        const travel=move.id==='petal'?arc(.21,1.16,1.79,3.04):move.id==='needle'?arc(.54,.91,1.18,1.99)*.77:move.id==='leap'?arc(.12,1.27,2.74,3.98):0;
        const spin=move.id==='spin'?arc(.23,.94,2.05,3.21):0;
        const overhead=move.id==='swallow'?arc(.51,.96,1.44,2.1)*1.32:
            move.id==='fangs'?arc(1.04,1.36,1.54,1.92)*.88:
            move.id==='tachi-1'?arc(.03,.29,.39,.69)*.64:
            move.id==='tachi-3'?arc(.36,.66,.97,1.56)*.9:
            move.id==='execution'?arc(.18,.95,1.35,1.88):move.id==='rising'?arc(.74,1.19,1.66,2.4):0;
        const highCast=['meteor','bolt'].includes(move.id)?arc(.28,.92,move.clip.strikes[0].at-.1,move.clip.strikes[0].at+.51):0;
        const span=13.12+(move.weapon==='tachi'?.82:0)+leap*2.73+lift*1.52+travel*.65+spin*.9+overhead*1.46+highCast*1.99;
        const tall=Math.max(1,1.05/aspect);
        const area=span*zoom*(customBody()?.87:1)*(compact&&!clean?Math.max(1.33,tall*.93):tall);
        // The long upward cuts need a wider lens, without dollying
        // through a foreground arch on narrow windows.
        const dist=move.weapon==='tachi'?Math.min(17.6,area*1.38):area*1.38;
        const offset=clean||compact?0:Math.min(3.2,area*aspect*.085);
        const y=3.57+leap*(move.id==='petal'?3.25:2.5)+lift*1.14+travel*.23+overhead*1.57+highCast*1.29-(compact&&!clean?area*.117:0);
        const cx=-Math.cos(yaw)*offset,cz=Math.sin(yaw)*offset+.8+travel*1.63;
        const tilt=pitch+spin*.22;
        const ex=dist*Math.sin(yaw)*Math.cos(tilt),ez=dist*Math.cos(yaw)*Math.cos(tilt),ey=dist*Math.sin(tilt);
        const factor=ratio();
        engine.setFixedCamera([(cx+ex)*factor,(y+ey)*factor,(cz+ez)*factor],[-ex,-ey,-ez],[0,1,0],2*Math.atan(area/(2*dist)),aspect);
    }
    function resize(){
        if(immersive)return;
        const dpr=Math.min(1.75,window.devicePixelRatio||1);
        engine.resize(Math.max(1,Math.round(canvas.clientWidth*dpr)),Math.max(1,Math.round(canvas.clientHeight*dpr)));
        camera();
    }
    resize();window.addEventListener('resize',resize);
    function play(value=playing){
        if(value&&!mukade())leavePortrait();
        playing=value;last=performance.now();
        body.classList.toggle('playing',value);
        el('play').setAttribute('aria-label',value?'Pozastavit':'Přehrát');
        if(!playing)audio.stop();
    }
    function loop(value=repeat){
        repeat=value;
        const toggle=el('repeat');
        const label=fight?'Opakovat nálet na zátylek (M)':'Opakovat vybraný útok';
        toggle.title=label;toggle.setAttribute('aria-label',label);
        pressed(toggle,fight?replayNeck:repeat);
        el('mode').textContent=repeat?'Jeden útok':byWeapon?'Série zbraně':'Všechny útoky';
    }
    const titles=new Map(moves.map(m=>[m.id,m.title]));
    titles.set('reach','Sahá za krk');
    titles.set('grab','Sevření');
    titles.set('throw','Hod o zem');
    titles.set('ground-hit','Náraz do země');
    titles.set('miss','Chvat naprázdno');
    titles.set('shove','Odstrčení dlaní');
    titles.set('cover','Kryt zátylku');
    titles.set('fallen','Poražen');
    titles.set('brood','Obrana hnízda');
    titles.set('shake','Setřesení z hřbetu');
    titles.set('turn-bite','Otočka za lovcem');
    titles.set('mandibles','Sevření kusadel');
    titles.set('brood-wave','Rázová vlna');
    const actions=new Map(Object.entries({raid:'Lov léčitelek',guard:'Boj s dělnicemi',approach:'Přiblížení',retreat:'Odstup',dodge:'Úhyb',hurt:'Zásah',dive:'Sek na slabinu',pass:'Sek v průletu',floor:'Hák do země',dash:'Úhyb na laně',slide:'Dojezd',fire:'Výstřel háku',hip:'Přitažení k pasu',foot:'Hák na botě',shin:'Hák na holeni',thigh:'Hák na stehně',coast:'Volný let',winch:'Přitažení',hook:'Oblet obra',second:'Výstřel na pečeť',transfer:'Přitažení k pečeti',retract:'Návrat háků',slash:'Sek mečem'}));
    const gauges=Array.from(document.querySelectorAll(/** @type {'i'} */('#combat .life i')));
    const swish=el('swish');
    const shade=/** @type {HTMLElement} */(document.querySelector('.shade'));
    /** @type {HTMLElement|undefined} */
    let panelText;
    /** @param {import('../../js/engine.d.ts').DuelState} s */
    function lettering(s){
        const inking=s.wipe>0&&s.wipe<2;
        canvas.classList.toggle('ink',inking);
        // Keep the vignette off the ink and bring it back after the split expands.
        if(inking)shade.style.setProperty('--sweep',String(s.wipe));
        shade.classList.toggle('returning',inking&&s.wipe>1);
        const cue=s.lettering||s.quip||s.retort;
        const sides=banter(s);
        const mark=!cue?undefined:s.lettering?swish:sides[Number(cue[0])];
        if(mark!==panelText){
            if(panelText)panelText.hidden=true;
            panelText=mark;
            if(mark)mark.hidden=false;
        }
        if(!mark||!cue)return;
        mark.classList.toggle('right',cue[0]);
        mark.style.transform='scale('+cue[1]+')';
        mark.style.opacity=String(cue[2]);
    }
    /** @param {number} dt */
    function updateFight(dt,live=false){
        if(!fight)return;
        probeX=probeY=-1;
        const s=live?fight.playFrame(dt,rate):fight.step(dt);
        if(unmuted&&state&&dt){
            if(s.heroHits>state.heroHits)audio.play('slash','frost');
            if(s.bossHits>state.bossHits)audio.play(s.action==='throw'?'swing':'slam','ember');
            if(s.cables.some(([phase],i)=>phase==='out'&&state?.cables[i][0]!=='out'))audio.play('swing','frost');
            const m=moves.find(m=>m.id===s.action);
            if(m)for(const [at,cue] of m.cues)if(s.phase>=at&&(state.action!==s.action||state.phase<at))audio.play(cue,m.palette);
        }
        state=s;camera();lettering(s);
        if(promo)body.classList.toggle('curtain',s.over>=2.12);
        const team=s.team;
        teamVitals.hidden=!team;
        el('combat').classList.toggle('has-team',!!team);
        if(team){
            for(const [i,{row,health}] of teamMeters.entries()){
                const h=team[i];
                row.hidden=!h;
                if(!h)continue;
                health.textContent=h.hp>0?h.hp+' / '+fight.heroHp:'Padl';
                row.style.setProperty('--health',(100*h.hp/fight.heroHp)+'%');
                row.classList.toggle('fallen',h.hp<=0);
                row.classList.toggle('focused',i===s.focusHunter);
                row.classList.toggle('targeted',i===s.bossTarget&&h.hp>0&&!s.over);
            }
        }else el('hpHero').textContent=s.hero+' / '+fight.heroHp;
        el('hpBoss').textContent=s.boss+' / '+s.bossMax+(s.shield?'  +'+s.shield:'');
        gauges[0].style.width=100*s.hero/fight.heroHp+'%';
        gauges[1].style.width=100*s.boss/s.bossMax+'%';
        el('buffA').classList.toggle('on',s.charge);el('buffB').classList.toggle('on',s.empower);
        el('heroMove').textContent=s.heroAction==='hook'?'Oblet obra · '+s.arc+'°':s.weakHit&&s.heroAction!=='retract'?'Zásah slabiny':actions.get(s.heroAction)||'';
        if(s.heroAction==='carapace')el('heroMove').textContent=s.weakHit?'Sek do kokonu':'Na hřbetě';
        const isWall=s.heroAction==='wall'||s.heroAction==='wallShot';
        const masonry=level==='city'?'Fasáda':'Pilíř';
        if(isWall)el('heroMove').textContent=s.heroAction==='wall'?'Přítah do výšky':'Výstřel na stavbu';
        const onFloor=['floor','dash','slide'].includes(s.heroAction);
        const firing=s.cables.findIndex(([phase])=>phase==='out');
        if(firing>=0&&s.grappling)el('heroMove').textContent=firing===0?'Přehmat doleva':'Přehmat doprava';
        else if(s.airHit!=null)el('heroMove').textContent='Zásah · '+gripNames[s.airHit].toLowerCase();
        else if(s.escaping&&s.heroAction==='coast')el('heroMove').textContent='Odepnutí · volný let';
        else if(s.heroAction==='coast'&&s.arc>0&&s.arc<65)el('heroMove').textContent='Dolet · '+s.arc+'°';
        else if(s.tugging&&s.grappling)el('heroMove').textContent='Záběr rukou';
        if(s.heroAction==='caught')el('heroMove').textContent='V sevření';
        else if(s.action==='throw'&&s.heroAction==='coast')el('heroMove').textContent='Odhozen';
        else if(!armView&&s.slow>.15){
            const speed=(rate+(.1-rate)*s.slow).toFixed(2).replace(/0$/,'').replace('.',',');
            el('heroMove').textContent=(s.hurt>0?'Zásah lovce':s.weakHit?'Zásah zátylku':s.cut>0?'Zásah těla':'Sek na zátylek')+' · '+speed+'×';
        }
        el('flightSpeed').textContent=!s.over&&(s.grappling||onFloor||s.heroAction==='coast'||s.heroAction==='second'||s.heroAction==='pass')?s.speed.toFixed(1).replace('.',',')+' m/s':'';
        el('flightSpeed').classList.toggle('boost',s.tugging);
        const lineLabels=['L','P'];
        const grips=s.grips??[s.grip];
        const trail=grips.slice(0,2).reverse().flatMap(id=>id===null?[]:[gripNames[id]]);
        if(s.grippedSeal)trail.push('Zátylek');
        el('route').textContent=isWall?(s.heroAction==='wallShot'?masonry:masonry+' · úchyt '+s.buildingHooks):onFloor?'Zemní úchyt · úhyby '+s.dashes:
            !s.over&&(s.grappling||s.gripAge<2.4)?trail.slice(-2).join(' → '):'';
        el('cables').textContent=s.cables.map(([phase,length,wrapped],i)=>{
            if(phase==='idle'||s.over)return '';
            const mark=phase==='back'?' ↩':phase==='out'?' ↗':'';
            const bend=wrapped>.09?' · ohyb '+wrapped.toFixed(1).replace('.',',')+' m':'';
            return lineLabels[i]+mark+' '+length.toFixed(1).replace('.',',')+' m'+bend;
        }).filter(Boolean).join('     ');
        el('weak').textContent=[s.destroyedBlocks?'Domy × '+s.destroyedBlocks:'',s.buildingHooks?masonry+' × '+s.buildingHooks:'',s.airHits?'Průlet × '+s.airHits:'',s.weakHits?'Slabina × '+s.weakHits:''].filter(Boolean).join('\n');
        el('weak').classList.toggle('lit',s.weakHit);
        el('enemyMove').textContent=titles.get(s.action)??(s.action==='stomp'?'Dupnutí':'Pronásledování');
        if(s.action==='chase'&&s.brace)el('enemyMove').textContent=s.brace>0?'Kryje pravý bok':'Kryje levý bok';
        else if(s.action==='chase'&&s.opening)el('enemyMove').textContent='Odkrytý bok';
        if(team&&s.action==='chase'&&s.bossTarget!=null&&!s.opening&&!s.brace){
            el('enemyMove').textContent='Pronásleduje lovce '+(s.bossTarget+1);
        }
        if(s.colony){
            const {guards,nurses,casting,nextReady,recentHeal}=s.colony;
            el('guardCount').textContent=String(guards);
            el('nurseCount').textContent=String(nurses);
            const recovered=recentHeal?'+'+recentHeal+' HP':'';
            el('sapRate').textContent=s.over?'':!nurses?'Léčení přerušeno':
                casting?'Léčení ×'+casting+(recovered?' · '+recovered:''):
                recovered||(nextReady>0?'Obnova · '+(Math.ceil(nextReady*10)/10).toFixed(1).replace('.',',')+' s':'');
            if(!s.boss)el('enemyMove').textContent='Královna padla';
        }
        el('round').textContent='Kolo '+s.round;
        el('clock').textContent=Math.floor(s.time/60)+':'+String(Math.floor(s.time)%60).padStart(2,'0');
        el('winner').hidden=!s.over;
        if(s.over){const hunterAlive=team?team.some(h=>h.hp>0):s.hero>0;el('winner').textContent=(!s.boss&&!hunterAlive?'Remíza':hunterAlive?(team?'Lovci vítězí':'Lovec vítězí'):s.colony?'Královna vítězí':'Obr vítězí')+'  ·  '+Math.ceil(3-s.over);}
        return s;
    }
    function battleMode(enabled=false){
        const hive=enabled&&colony();
        body.classList.toggle('colony',hive);el('brood').hidden=el('sapRate').hidden=!hive;
        el('bossFx').textContent=hive?'Matka':'Obr';
        if(hive)replayNeck=false;
        body.classList.toggle('duelling',enabled);el('combat').hidden=!enabled;el('winner').hidden=true;
        pressed(el('solo'),!enabled);pressed(el('battle'),enabled);
        printedHit=false;loop();
    }
    /** @param {Move['weapon']} weapon */
    function begin(weapon=wantFight?fightWeapon:move.weapon){
        wantFight=true;fightWeapon=weapon;
        if(colony())mapSelect.value='cathedral';
        const key=mapSelect.value;
        const loading=arena.prepare(key,false,(_,n,total)=>{
            if(waiting&&wantFight&&mapSelect.value===key)change.textContent='Načítám mapu · '+n+' / '+total;
        });
        const kit=arena.equip(weapon,actor.value,staffSkin.value,true);
        return whenReady([loading,kit],()=>{
            leavePortrait();
            if(!fight)previewPlaying=playing;
            audio.stop();
            fight=arena.battle(moves,weapon,actor.value,chains,seed,staffSkin.value,hunters,key);
            if(level!==key||colony()||body.classList.contains('colony')){
                level=key;
                const link=new URL(location.href);
                link.searchParams.set('map',level);
                link.searchParams.set('actor',actor.value);
                link.searchParams.set('duel',colony()?'brood':weapon);
                link.searchParams.set('hunters',String(hunters));
                link.searchParams.set('chains',String(+chains));
                link.searchParams.set('hunterFx',String(+hunterFx));
                link.searchParams.set('bossFx',String(+bossFx));
                link.searchParams.set('seed',String(seed));
                link.searchParams.delete('detail');
                history.replaceState(null,'',link);
            }
            fight.setHitEffects(hunterFx,bossFx);
            state=undefined;battleMode(true);
            el('enemyName').textContent=actor.selectedOptions[0].textContent;
            pressed(el('chains'),chains);
            for(const b of weapons)pressed(b,b.dataset.weapon===weapon);
            const brood=updateFight(0)?.colony;
            if(brood){
                el('guardMaxHp').textContent=String(brood.guardMaxHp);
                el('nurseMaxHp').textContent=String(brood.nurseMaxHp);
            }
            play(!verify||checkReplay);
        },loading?'Načítám mapu…':undefined);
    }
    mapSelect.onchange=()=>{
        if(colony()&&mapSelect.value!=='cathedral')actor.value=previousActor;
        return begin();
    };
    function resumeClips(){
        if(colony()){actor.value=previousActor;maskLabel();}
        wantFight=false;
        mapSelect.value=level;
        const kit=arena.equip(move.weapon,actor.value,staffSkin.value,false,ratio()!==1,palette);
        return whenReady([arena.prepare('court'),kit],()=>{
            if(body.classList.contains('colony')){
                const link=new URL(location.href);
                link.searchParams.set('actor',actor.value);
                link.searchParams.delete('duel');history.replaceState(null,'',link);
            }
            fight=undefined;state=undefined;battleMode(false);
            select(index,time);play(previewPlaying);
        },'Načítám animace…');
    }
    /** @param {number} from */
    function seekFight(from){
        // Enter the same deterministic fight without skipping contact checks.
        // Only the subsequent live playback runs on the spectator clock.
        for(let i=0;i<Math.floor(Math.min(85,from)*10);i++){
            const shot=updateFight(.1);
            if(!shot||shot.over)break;
        }
    }
    el('battle').onclick=()=>{if(!wantFight)begin();};
    const huntModes=[{size:1,button:el('single')},{size:2,button:el('extreme')},{size:4,button:el('squad')}];
    function showHuntMode(){
        for(const mode of huntModes)pressed(mode.button,mode.size===hunters);
    }
    showHuntMode();
    for(const mode of huntModes)mode.button.onclick=()=>{
        if(mode.size===hunters)return;
        hunters=mode.size;
        showHuntMode();
        if(fight)begin();
    };
    const hunterFxButton=el('hunterFx'),bossFxButton=el('bossFx');
    function showHitEffects(){
        pressed(hunterFxButton,hunterFx);
        pressed(bossFxButton,bossFx);
    }
    function applyHitEffects(){
        showHitEffects();
        if(fight){fight.setHitEffects(hunterFx,bossFx);updateFight(0);}
    }
    showHitEffects();
    hunterFxButton.onclick=()=>{hunterFx=!hunterFx;applyHitEffects();};
    bossFxButton.onclick=()=>{bossFx=!bossFx;applyHitEffects();};
    el('solo').onclick=()=>{if(wantFight)resumeClips();};
    el('restart').onclick=()=>{seed=(seed+7919)>>>0;begin();};
    el('chains').onclick=()=>{chains=!chains;begin();};
    function rebind(){
        wantFight=false;
        const kit=arena.equip(move.weapon,actor.value,staffSkin.value,false,ratio()!==1,palette);
        whenReady([kit],()=>{
            arena.bind(move,actor.value,palette,staffSkin.value,ratio());
            for(const e of effects)pressed(e,e.dataset.fx===palette);
            render();
        });
    }
    function render(){
        if(waiting)return;
        const face=portrait&&mukade();
        arena.sample(time,face?portraitClock:poseClock,face,portraitSeed);camera();
        if(face){
            const phase=portraitClock%portraitPeriod;
            seek.value=String(phase);
            el('rail').style.setProperty('--progress',100*phase/portraitPeriod+'%');
            el('support').hidden=true;
            el('phase').textContent='Paní Mukade  ·  Stonožka';
            el('time').textContent=(phase.toFixed(2)+' s').replace('.',',');
            return;
        }
        seek.value=String(time);
        el('rail').style.setProperty('--progress',100*time/move.duration+'%');
        const hits=move.clip.strikes;
        const hit=hits.find(e=>time<=e.end)??hits[hits.length-1];
        const magic=move.weapon==='staff'&&!move.basic;
        const support=hit.kind==='heal'||hit.kind==='ward';
        const phase=time>hit.end?'Návrat':time>=hit.at?(support?'Aktivace':'Zásah'):magic?'Soustředění':time<hit.start?'Nápřah':'Švih';
        el('support').hidden=!support;
        if(support){
            const heal=hit.kind==='heal';
            const amount=heal?arena.health(time):arena.shield(time);
            el('support').dataset.kind=hit.kind;
            el('vitals').textContent=heal?'Zdraví   '+amount+' / 1 000':('Štít   '+amount+(amount?'  ·  '+Math.ceil((hit.seconds??0)+hit.at-time)+' s':''));
            el('fill').style.width=100*amount/(heal?1000:(hit.points??1))+'%';
        }
        el('phase').textContent=move.title+'  ·  '+phase;
        el('time').textContent=(time.toFixed(2)+'  /  '+move.duration.toFixed(2)+' s').replaceAll('.',',');
    }
    /** @param {number} t */
    function jump(t){
        play(false);
        if(portrait&&mukade()){
            portraitClock+=Math.min(portraitPeriod-.001,Math.max(0,t))-portraitClock%portraitPeriod;
        }else{
            leavePortrait();time=Math.max(0,Math.min(move.duration,t));poseClock=time;
        }
        render();
    }
    /** @param {number} i */
    function select(i,at=0){
        leavePortrait();audio.stop();index=(i+moves.length)%moves.length;move=moves[index];
        if(!manual)palette=move.palette;
        time=at;seek.max=String(move.duration);
        buttons.forEach((b,j)=>{b.hidden=moves[j].weapon!==move.weapon;pressed(b,j===index);});
        for(const b of weapons)pressed(b,b.dataset.weapon===move.weapon);
        el('hits').replaceChildren();
        for(const [j,mark] of move.clip.strikes.entries()){
            const point=document.createElement('button');
            point.title='Zastavit na zásahu '+(j+1);
            point.setAttribute('aria-label',point.title);
            point.style.left=mark.at/move.duration*100+'%';
            point.onclick=()=>jump(mark.at);
            el('hits').append(point);
        }
        rebind();
    }
    const tachiIcons=new Map([
        ['fangs','M3 17Q18 14 29 2Q21 16 3 17ZM4 26Q22 23 34 8Q28 24 4 26ZM7 36Q26 32 37 17Q31 34 7 36Z'],
        ['needle','M4 23 37 6 13 25 4 23ZM12 14l9 15M4 31l9-7M20 32l13-8'],
        ['swallow','M3 27Q15 16 19 5L18 21Q30 19 37 9Q32 24 20 27L23 36 15 28 8 34 11 26Z'],
        ['silk','M5 10c17 0 17 20 30 20S21 7 8 26Q2 36 28 35M10 5 31 32'],
        ['petal','M20 4Q10 14 20 23Q30 14 20 4ZM5 13Q5 26 18 26Q18 15 5 13ZM35 13Q35 26 22 26Q22 15 35 13ZM8 30L20 37 32 30M20 27v10']
    ]);
    const names={tachi:['Shora','Zleva','Zdola'],sword:['Shora','Zleva','Zdola'],axe:['Šikmo','Z boku','Shora'],staff:['Z boku','Podmet','Shora']};
    const cuts=['M5 5Q15 20 34 32L18 17 5 5M24 7l7 7M22 10l6 6','M35 17Q18 14 4 25L24 21 35 17M8 16l-3 9 10 2','M5 34Q30 19 34 4L20 20 5 34M23 7l11-3-1 10'];
    const buttons=moves.map((item,i)=>{
        const b=document.createElement('button');
        const icon=item.basic?cuts[item.basic-1]:tachiIcons.get(item.id)??icons[i];
        b.innerHTML='<svg viewBox="0 0 40 40" aria-hidden="true"><path d="'+icon+'"/></svg>';
        b.append(document.createTextNode(item.basic?names[item.weapon][item.basic-1]:item.title));
        if(item.basic)b.setAttribute('aria-label',item.title);
        b.title=item.description;
        b.onclick=()=>{keepMotion=true;byWeapon=true;loop(true);select(i);play(true);};
        el(item.basic?'basic':'moves').append(b);return b;
    });
    for(const weapon of weapons)weapon.onclick=()=>{
        keepMotion=true;
        if(wantFight||fight){begin(/** @type {Move['weapon']} */(weapon.dataset.weapon));return;}
        byWeapon=true;loop(false);
        select(moves.findIndex(m=>m.weapon===weapon.dataset.weapon&&m.basic===1));play(true);
    };
    for(const e of effects)e.onclick=()=>{manual=true;palette=String(e.dataset.fx);rebind();};
    for(const b of speeds)b.onclick=()=>{rate=Number(b.dataset.rate);for(const other of speeds)pressed(other,other===b);};
    function showOptions(open=false){
        finishes.hidden=!open;outfit.setAttribute('aria-expanded',String(open));
        el('sizeField').hidden=!!fight||!customBody();
        el('arenaSize').hidden=!fight||!customBody();
    }
    outfit.onclick=()=>showOptions(!!finishes.hidden);
    document.addEventListener('pointerdown',e=>{
        if(e.target instanceof Element&&!e.target.closest('.wardrobe'))showOptions(false);
    });
    actor.onchange=()=>{
        leavePortrait();showOptions(false);maskLabel();
        if(colony()){yaw=defaultYaw;pitch=defaultPitch;zoom=1;return begin();}
        previousActor=actor.value;
        if(!wantFight&&fight){resumeClips();return;}
        if(keepMotion){
            if(wantFight)begin();
            else {rebind();}
        }else if(mukade()){
            byWeapon=true;
            if(wantFight)begin('tachi');
            else select(moves.findIndex(m=>m.id==='fangs'));
        }else if(actor.value==='porcelain'){
            byWeapon=true;
            if(wantFight)begin('staff');
            else if(move.weapon!=='staff')select(moves.findIndex(m=>m.id==='tide'));
            else {rebind();}
        }else if(wantFight)begin();
        else {rebind();}
    };
    staffSkin.onchange=()=>{
        keepMotion=true;
        if(wantFight)begin('staff');
        else if(fight)resumeClips();
        else if(move.weapon==='staff'){rebind();}
        else {byWeapon=true;select(moves.findIndex(m=>m.id==='tide'));}
        showOptions(false);
    };
    size.onchange=()=>{if(!fight){rebind();}showOptions(false);};
    seek.oninput=()=>jump(seek.valueAsNumber);
    el('play').onclick=()=>play(!playing);
    el('repeat').onclick=()=>{
        if(!fight){loop(!repeat);return;}
        if(!state?.colony){replayNeck=!replayNeck;printedHit=false;loop();}
    };
    el('sound').onclick=async()=>{
        if(!unmuted){try{await audio.enable();}catch{el('sound').title='Zvuk se nepodařilo spustit';return;}}
        else audio.stop();
        unmuted=!unmuted;pressed(el('sound'),unmuted);
        el('sound').title=unmuted?'Vypnout zvuk':'Zapnout zvuk';
        el('sound').setAttribute('aria-label',el('sound').title);
    };
    el('clean').onclick=()=>{
        const clean=body.classList.toggle('clean');pressed(el('clean'),clean);
        el('clean').title=clean?'Zobrazit ovládání (H)':'Skrýt ovládání (H)';
        el('clean').setAttribute('aria-label',el('clean').title);camera();
    };
    el('mask').onclick=()=>{
        if(portrait){leavePortrait();render();return;}
        jump(0);portrait=true;pressed(el('mask'),true);
        yaw=.04;pitch=-.045;zoom=1;
        if(mukade()){
            maskLabel();el('hits').hidden=true;
            portraitClock=0;seek.max=String(portraitPeriod);
            render();play(!verify);
        }else camera();
    };
    el('orbit').onclick=()=>{leavePortrait();yaw=defaultYaw;pitch=defaultPitch;zoom=1;if(fight)camera();else render();};
    let px=0,py=0,drag=0;
    canvas.onpointerdown=e=>{canvas.setPointerCapture(e.pointerId);px=e.clientX;py=e.clientY;drag=0;};
    canvas.onpointerup=e=>{
        if(!fight||drag>4||!(inspector.mask&34))return;
        play(false);probeX=e.clientX;probeY=e.clientY;camera();
    };
    canvas.onpointermove=e=>{
        if(!canvas.hasPointerCapture(e.pointerId))return;
        drag+=Math.hypot(e.clientX-px,e.clientY-py);probeX=probeY=-1;
        yaw-=(e.clientX-px)*.009;pitch=Math.min(1.18,Math.max(-.145,pitch+(e.clientY-py)*.007));
        px=e.clientX;py=e.clientY;camera();
    };
    canvas.addEventListener('wheel',e=>{e.preventDefault();zoom=Math.max(.56,Math.min(1.38,zoom*Math.exp(e.deltaY*.0009)));camera();},{passive:false});
    window.addEventListener('keydown',e=>{
        if(immersive||el('vr-info').hasAttribute('open'))return;
        if(e.key==='Escape'&&!finishes.hidden){showOptions(false);return;}
        if(e.altKey||e.ctrlKey||e.metaKey||e.target instanceof HTMLSelectElement)return;
        if(e.code==='Space'&&e.target instanceof HTMLButtonElement)return;
        if(e.code==='Space'){e.preventDefault();play(!playing);}
        if(e.code==='KeyH'||(e.key==='Escape'&&body.classList.contains('clean')))el('clean').click();
        if(e.code==='KeyR')el('orbit').click();
        if(fight){
            if(e.code==='KeyC'&&!e.repeat)cameraToggle.click();
            if(e.code==='KeyM'&&!e.repeat)el('repeat').click();
            if(e.code==='KeyD')el('boxes').click();
            if(e.key==='ArrowRight'){e.preventDefault();el('stepTick').click();}
            return;
        }
        if(e.key==='ArrowRight'||e.key==='ArrowLeft'){e.preventDefault();jump((portrait&&mukade()?portraitClock%portraitPeriod:time)+(e.key==='ArrowRight'?1:-1)/60);}
        if(/^[0-9]$/.test(e.key)){
            const visible=Array.from(document.querySelectorAll(/** @type {'button'} */('main :is(#basic,#moves) button:not([hidden])')));
            visible[(Number(e.key)||10)-1]?.click();
        }
    });
    /** @param {number} now */
    function step(now){
        if(disposed)return;
        // Only pace live playback. Seeking and single-step use simulation time.
        const elapsed=Math.max(0,Math.min(.075,(now-last)/1000)),dt=elapsed*rate;last=now;
        if(!immersive&&playing&&(!waiting||fight)){
            if(fight){
                const shot=updateFight(armView?dt:elapsed,!armView);
                // Replay the same seeded encounter only after a real cut and
                // its follow-through. A miss or a block leaves the duel live.
                if(!waiting&&replayNeck&&shot){
                    if(shot.lettering)printedHit=true;
                    if(printedHit&&!shot.nape&&!shot.wipe&&!shot.retort&&(!shot.over||shot.over>2.12))begin();
                }
            }
            else if(portrait&&mukade()){
                portraitClock+=dt;render();
            }
            else if(time+dt>=move.duration){
                poseClock+=dt;
                let next=index;
                if(!repeat){
                    do {next=(next+1)%moves.length;}
                    while(byWeapon&&moves[next].weapon!==move.weapon);
                }
                select(next,time+dt-move.duration);
            }
            else{
                if(unmuted)for(const [marker,cue] of move.cues)if(time<marker&&time+dt>=marker)audio.play(cue,palette);
                poseClock+=dt;time+=dt;render();
            }
        }
        requestAnimationFrame(step);
    }
    window.addEventListener('pagehide',e=>{
        audio.stop();
        if(e.persisted)return;
        disposed=true;arena.dispose();engine.dispose();
    });
    window.addEventListener('pageshow',e=>{if(e.persisted)last=performance.now();});
    poseClock=Math.max(0,Math.min(move.duration,Number(params.get('t'))||0));
    if(direct)begin(firstWeapon);
    else select(index,poseClock);
    if(fight&&params.get('detail')==='body'){
        if(!params.has('yaw'))yaw=defaultYaw+0.98;
        pitch=.04;zoom=.88;
        updateFight(.1);play(false);
    }
    if(fight&&params.get('detail')==='skill'&&(inspector.mask&8)){
        // Find an actual damage window, including the shape's current radius.
        for(let i=0;i<320;i++){
            const shot=updateFight(.05);
            if(!shot||shot.over)break;
            if(inspector.activeArea){play(false);break;}
        }
    }
    if(fight&&chains&&params.get('detail')==='legs'){
        speeds.find(b=>Number(b.dataset.rate)===.5)?.click();
    }
    if(fight&&chains&&params.get('detail')==='release'){
        // Follow the live simulation from the first bank into free flight.
        for(let i=0;i<180;i++){
            const shot=updateFight(.05);
            if(!shot||shot.over||shot.heroAction==='hook'&&shot.arc>5)break;
        }
        speeds.find(b=>Number(b.dataset.rate)===.25)?.click();
    }
    if(fight&&chains&&armView){
        // Keep playback live. Start at the shot so the wrist, latch and
        // acceleration can be compared at a quarter of simulation speed.
        for(let i=0;i<100;i++){
            const shot=updateFight(.05);
            if(!shot||shot.heroAction==='fire'||shot.over)break;
        }
        speeds.find(b=>Number(b.dataset.rate)===.25)?.click();
    }
    if(fight&&bossFx&&detail==='hurt'){
        // Inspect the recoil of a real incoming strike, including ground bouts.
        for(let i=0;i<600;i++){
            const shot=updateFight(.05);
            if(!shot||shot.over)break;
            if(shot.hurt>.9){updateFight(.09);play(false);break;}
        }
    }
    if(fight&&hunterFx&&chains&&(detail==='nape'||detail==='impact'||detail==='quip'||detail==='split'||detail==='slash')){
        // Follow the actual exchange through the approach, hit and return to color.
        const split=detail==='split';
        for(let i=0;i<600;i++){
            const shot=updateFight(state&&(state.nape>0||split&&state.wipe>0)?1/90:.05);
            if(!shot||shot.over&&(!split||shot.weakHits!==1))break;
            if(detail==='nape'&&(shot.heroAction==='second'||shot.nape>0))break;
            if(detail==='quip'&&shot.quip&&shot.wipe===1){play(false);break;}
            if(detail==='impact'&&shot.weakHit){play(false);break;}
            if(detail==='slash'&&shot.weakHit&&shot.lettering){
                // One physics tick into the 16 ms contact hold. This is
                // the same perspective stroke as in the live spectator view.
                updateFight(1/90);play(false);break;
            }
            if(split&&shot.weakHits===1&&shot.wipe>=1.28&&shot.wipe<2){play(false);break;}
        }
    }
    if(fight&&chains&&detail==='blades'){
        // Seek to a real charged swing for a close inspection. The shot
        // remains a normal duel, with the same playback and orbit controls.
        for(let i=0;i<320;i++){
            const shot=updateFight(.05);
            if(!shot||shot.over)break;
            if(shot.heroAction==='dive'&&shot.charge&&shot.span<3.45){
                zoom=.62;camera();play(false);break;
            }
        }
    }
    if(!fight&&detail==='grip'&&move.weapon==='tachi'){
        // Keep the native orbit, timeline and full weapon series available.
        if(!params.has('yaw'))yaw=.46;
        zoom=.64;
        pitch=.09;
        speeds.find(b=>Number(b.dataset.rate)===.5)?.click();
        camera();
    }
    if(!fight&&customBody()&&params.get('detail')==='mask'){
        el('mask').click();
        if(mukade()&&params.has('t'))jump(Number(params.get('t'))||0);
    }
    if(fight&&promo)body.classList.add('promo');
    if(fight&&!detail&&params.has('from'))seekFight(Number(params.get('from')));
    if(params.has('clean')||promo)el('clean').click();
    play();loop();
    await frame();await frame();body.classList.add('ready');
    el('loading').setAttribute('aria-hidden','true');
    requestAnimationFrame(step);
    let resume=false;
    await installVR(engine,{
        headset,
        prepare:arena.prepareVR,
        hasScene:()=>!disposed&&!waiting,
        link(){
            const url=new URL(location.href);
            url.searchParams.set('actor',actor.value);
            url.searchParams.set('map',fight?level:'court');
            url.searchParams.set('duel',colony()?'brood':fight?fightWeapon:move.weapon);
            url.searchParams.set('staffSkin',staffSkin.value);
            for(const flag of ['promo','clean','detail','verify','from','t'])url.searchParams.delete(flag);
            return url;
        },
        take(){
            immersive=true;resume=playing;
            audio.stop();showOptions(false);
            arena.enterVR(moves,fight?fightWeapon:move.weapon,actor.value,staffSkin.value,fight?level:'court');
        },
        restore(){
            if(disposed)return;
            arena.exitVR();immersive=false;
            if(fight)begin(fightWeapon);else rebind();
            play(resume);resize();
        }
    });
    if(checkReplay){
        const {verifyMangaReplay}=await import('./verify.js');
        await verifyMangaReplay(canvas,engine,()=>state);
    }else if(verify){
        const {verifyAttacks}=await import('./verify.js');
        await verifyAttacks(canvas,engine,moves,select,jump,actor,effects,angle=>{yaw=angle??defaultYaw;camera();},
            (dt,live)=>{updateFight(dt,live);if(!state)throw Error('Missing combat state');return state;},
            (value,from=0)=>{seed=value;begin('sword');seekFight(from);});
    }
    return engine;
}
export const launched=start().catch(e=>{el('status').textContent=el('result').textContent='FAIL: '+String(e);console.error(e);});
