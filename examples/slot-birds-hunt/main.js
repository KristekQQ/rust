import {initEngine} from '../../js/engine.js';
import {createScene} from './scene.js';
/** @typedef {import('../../js/engine.js').Vector3} Vec3 */
/** @typedef {'meadow'|'scale'|'mill'} View */
/** @template {keyof HTMLElementTagNameMap} T
 * @param {T} tag @param {string} [id] @returns {HTMLElementTagNameMap[T]} */
function required(tag,id=''){
    const element=document.querySelector(tag+id);
    if(!element || element.localName!==tag)throw Error('Missing '+tag+id);
    return /** @type {HTMLElementTagNameMap[T]} */ (element);
}
const canvas=required('canvas'), status=required('aside','#status');

/** @param {number[]} vector @returns {Vec3} */
function unit(vector){
    const length=Math.hypot(...vector);
    return [vector[0]/length,vector[1]/length,vector[2]/length];
}

/** @param {import('../../js/engine.js').Engine} engine @param {Vec3} eye */
function viewForward(engine,eye){
    /** @param {number} v @param {number} verticalOffset */
    function ray(v,verticalOffset){
        let point;
        try {
            point=engine.screenToPlane([.5,v],eye[1]+verticalOffset);
        } catch(error) {
            if(error==='Pointer ray does not intersect plane') return null;
            throw error;
        }
        return unit(point.map((value,i)=>value-eye[i]));
    }
    // The two edge rays bisect the view even when the center ray is horizontal.
    const top=ray(0,1), bottom=ray(1,-1);
    if(top && bottom) return unit(top.map((value,i)=>value+bottom[i]));
    const center=ray(.5,top?1:-1);
    if(!center)throw Error('Camera center does not intersect either plane');
    return center;
}

function enableTouchLook(){
    /** @type {PointerEvent|null} */
    let touch=null;
    canvas.addEventListener('pointerdown',event=>{
        if(event.pointerType!=='touch' || !event.isPrimary) return;
        canvas.setPointerCapture(event.pointerId);
        touch=event;
    });
    canvas.addEventListener('lostpointercapture',event=>{
        if(event.pointerId===touch?.pointerId) touch=null;
    });
    canvas.addEventListener('pointermove',event=>{
        if(event.pointerId!==touch?.pointerId) return;
        // Route touch drags through the same Rust camera controller as mouse drags.
        window.dispatchEvent(new MouseEvent('mousemove',{
            buttons:1,
            movementX:event.clientX-touch.clientX,
            movementY:event.clientY-touch.clientY,
        }));
        touch=event;
    });
}

// Two short, damped resonances give the weighing pan a physical click.
/** @type {AudioContext|undefined} */
let audio;
function enableScaleSound(){
    if(!window.AudioContext) return;
    audio ??= new AudioContext();
    if(audio.state === 'suspended') audio.resume().catch(()=>{});
}
/** @param {number} grams */
function tapScale(grams){
    if(!audio || audio.state !== 'running') return;
    const gain=Math.min(1.3,.55+grams/1500);
    const now=audio.currentTime;
    for(const [frequency,volume,decay] of [[460,.052,.09],[1170,.015,.045]]){
        const tone=audio.createOscillator(), envelope=audio.createGain();
        tone.frequency.setValueAtTime(frequency,now);
        tone.frequency.exponentialRampToValueAtTime(frequency*.86,now+decay);
        envelope.gain.setValueAtTime(.0001,now);
        envelope.gain.exponentialRampToValueAtTime(volume*gain,now+.003);
        envelope.gain.exponentialRampToValueAtTime(.0001,now+decay);
        tone.connect(envelope).connect(audio.destination);
        tone.onended=()=>{tone.disconnect();envelope.disconnect();};
        tone.start(now);tone.stop(now+decay);
    }
}

/** @param {number} cue */
function soundStartBeat(cue){
    if(audio?.state!=='running') return;
    const tone=audio.createOscillator(), gain=audio.createGain(), now=audio.currentTime;
    const length=cue===0?.31:.09;
    tone.frequency.value=cue===0?880:440;
    gain.gain.setValueAtTime(.035,now);
    gain.gain.exponentialRampToValueAtTime(.0001,now+length);
    tone.connect(gain).connect(audio.destination);
    tone.onended=()=>{tone.disconnect();gain.disconnect();};
    tone.start(now);tone.stop(now+length);
}

async function setup(){
    const engine=await initEngine(canvas,{backend:'webgl'});
    engine.setCameraHandedness('right');
    engine.set_grid_visible(false);
    engine.set_light_helpers_visible(false);
    engine.set_render_effects(true,false);
    engine.setBackgroundColor([.46,.24,.21]);
    const [{birds,sails,shutters,glare,haze,sky,bonus,scoreUi,setClock,setStartSignal},{instance}]=await Promise.all([
        createScene(engine.scene),
        WebAssembly.instantiateStreaming(fetch(new URL('flight.wasm?v=clock-dock-1',import.meta.url)))
    ]);
    engine.postprocessing.configureGodRays({density:.046,exposure:21});
    engine.postprocessing.enable('godRays',{strength:.8});
    const toggle=required('button','#rays');
    toggle.disabled=false;
    toggle.onclick=()=>{
        const enabled=toggle.getAttribute('aria-pressed')!=='true';
        if(enabled) engine.postprocessing.enable('godRays',{strength:.8});
        else engine.postprocessing.disable('godRays');
        haze.setPosition([0,enabled?0:-1000,0]);
        toggle.setAttribute('aria-pressed',String(enabled));
        toggle.textContent=enabled?'Sun rays on':'Sun rays off';
    };
    const frames=birds.map(()=>-1);
    /** @type {Vec3} */
    const eyeStart=[0,1.58,0];
    const yaw=-.085, pitch=.025;
    /** @type {Vec3} */
    const lookStart=[
        Math.sin(yaw)*Math.cos(pitch),
        eyeStart[1]+Math.sin(pitch),
        -Math.cos(yaw)*Math.cos(pitch),
    ];
    /** @type {Record<View,[Vec3,Vec3]>} */
    const views={
        meadow:[eyeStart,lookStart],
        scale:[[-2.65,2.05,-3.63],[-2.71,1.05,-7.2]],
        mill:[[-.98,2.80,-14.20],[-1.40,3.83,-20.45]],
    };
    /** @type {[HTMLButtonElement,View,string][]} */
    const viewButtons=[
        [required('button','#scaleView'),'scale','Scale close-up'],
        [required('button','#millView'),'mill','Mill clock'],
    ];
    /** @type {View} */
    let currentView;
    /** @param {View} name */
    function selectView(name){
        currentView=name;
        engine.setCameraView(...views[name]);
        for(const [button,view,label] of viewButtons){
            button.setAttribute('aria-pressed',String(name===view));
            button.textContent=name===view?'Back to meadow':label;
        }
    }
    for(const [button,view] of viewButtons){
        button.disabled=false;
        button.onclick=()=>selectView(currentView===view?'meadow':view);
    }
    const initialView=new URLSearchParams(location.search).get('view');
    selectView(initialView==='mill'?'mill':'meadow');
    function resize(){engine.resize(canvas.clientWidth,canvas.clientHeight);}
    resize();
    window.addEventListener('resize',resize);
    enableTouchLook();
    const sim=/** @type {import('./flight/exports.js').FlightExports} */(instance.exports);
    const hitButton=required('button','#hit'), endButton=required('button','#end');
    const replay=required('button','#replayStart');
    /** @type {Float32Array|undefined} */
    let latestPoses;
    let finished=false;
    /** @type {number|undefined} */
    let previousCue;
    function enterRound(){
        selectView('meadow');
        sim.preview_begin_intro();
        scoreUi.restart();
        finished=false;
        previousCue=undefined;
        hitButton.disabled=endButton.disabled=true;
        endButton.textContent='End round';
        const cue=sim.preview_intro_cue();
        setStartSignal(cue);
        setClock(sim.preview_seconds(),cue);
    }
    replay.disabled=false;
    replay.onclick=()=>{enableScaleSound();enterRound();};
    /** @param {Vec3} ray @param {boolean} pick */
    function previewHit(ray,pick){
        if(finished || sim.preview_intro_cue()>0 || !latestPoses) return;
        const i=sim.preview_bird(...ray,pick);
        if(i<0) return;
        const base=sim.preview_base(i);
        const multiplier=pick?1:3.2;
        const points=sim.preview_award(i,!pick);
        if(!points) return;
        /** @type {Vec3} */
        const position=[latestPoses[i*8],latestPoses[i*8+1],latestPoses[i*8+2]];
        const [grams,carbs,protein,fat]=new Float32Array(sim.memory.buffer,sim.preview_nutrition(),4);
        scoreUi.catchBird(i,position,latestPoses[i*8+7],{grams,carbs,protein,fat},{base,speciesPoints:sim.preview_species_points(i),points,multiplier});
        enableScaleSound();
    }
    function finish(){
        sim.preview_finish();
        finished=true;
        const words=new Uint8Array(sim.memory.buffer,sim.preview_verdict(),sim.preview_verdict_len());
        scoreUi.finish({score:sim.preview_score(), grams:sim.preview_haul_grams(),
            bonus:sim.preview_haul_bonus(), verdict:new TextDecoder().decode(words)});
        endButton.textContent='New round';
        hitButton.disabled=true;
    }
    hitButton.disabled=endButton.disabled=false;
    hitButton.onclick=()=> {
        const {position}=engine.cameraViewState();
        previewHit(viewForward(engine,position),false);
    };
    endButton.onclick=()=>{
        if(!finished){finish();return;}
        enableScaleSound();
        enterRound();
    };
    /** @type {[number,number]|null} */
    let down=null;
    canvas.addEventListener('pointerdown',e=>{down=[e.clientX,e.clientY];});
    canvas.addEventListener('pointerup',e=>{
        if(!down || Math.hypot(e.clientX-down[0],e.clientY-down[1])>5) return;
        down=null;
        const rect=canvas.getBoundingClientRect();
        /** @type {[number,number]} */
        const uv=[(e.clientX-rect.left)/rect.width,(e.clientY-rect.top)/rect.height];
        const {position:eye}=engine.cameraViewState();
        for(const height of [eye[1]+1,eye[1]-1]){
            try {
                const p=engine.screenToPlane(uv,height);
                previewHit(unit(p.map((v,i)=>v-eye[i])),true);
                return;
            } catch(error){if(String(error)!=='Pointer ray does not intersect plane') throw error;}
        }
    });
    if(initialView!=='mill') enterRound();
    /** @type {number|undefined} */
    let previous;
    document.addEventListener('visibilitychange',()=>{previous=undefined;});
    /** @param {number} now */
    function render(now){
        const elapsed=previous===undefined || document.hidden?0:Math.max(0,(now-previous)/1000);
        const dt=Math.min(elapsed,.1);
        previous=now;
        const {position:eye}=engine.cameraViewState();
        const pointer=sim.frame(elapsed,...eye);
        const cue=sim.preview_intro_cue();
        setStartSignal(cue,cue===1?sim.preview_handoff_progress():0);
        if(cue!==previousCue){
            const description=cue===4?'Get ready':cue>0?'Starting in '+cue:cue===0?'Go':'Mill meadow';
            canvas.setAttribute('aria-label',description);
            hitButton.disabled=finished || cue>0;
            endButton.disabled=cue>0;
            if(audio && cue>=0 && cue<=3) soundStartBeat(cue);
            previousCue=cue;
        }
        sky.setPosition([eye[0],eye[1]-eyeStart[1],eye[2]]);
        const forward=viewForward(engine,eye);
        const glarePointer=sim.glare_pose(...eye,...forward,dt);
        const [x,y,z,radius]=new Float32Array(sim.memory.buffer,glarePointer,4);
        const scale=Math.max(.001,radius);
        glare.setPosition(radius<.01?[0,-5,0]:[x,y,z]).setScale([scale,scale,scale]);
        const bp=sim.bonus_pose();
        const [bx,by,bz,diameter,pitchBonus,yawBonus]=new Float32Array(sim.memory.buffer,bp,6);
        bonus.setPosition([bx,by,bz]).setRotation([pitchBonus,yawBonus,0]).setScale([diameter,diameter,diameter]);
        const poses=new Float32Array(sim.memory.buffer,pointer,birds.length*8);
        latestPoses=poses;
        const seconds=sim.preview_seconds();
        setClock(seconds,cue);
        if(!finished && seconds<=0) finish();
        const landedGrams=scoreUi.tick(dt,eye);
        if(landedGrams) tapScale(landedGrams);
        sails.setRotation([0,0,sim.rotor_angle()]);
        shutters.forEach((leaf,i)=>{
            const ptr=sim.shutter_pose(i);
            const [x,y,z,yaw]=new Float32Array(sim.memory.buffer,ptr,4);
            leaf.setPosition([x,y,z]).setRotation([0,yaw,0]);
        });
        birds.forEach((bird,i)=>{
            const j=i*8;
            const frame=poses[j+6];
            if(poses[j+1]>-5 && frames[i]!==frame){bird.seekAnimation((frame+.25)/16);frames[i]=frame;}
            bird.setPosition([poses[j],poses[j+1],poses[j+2]]).setRotation([poses[j+3],poses[j+4],poses[j+5]]).setScale([poses[j+7],poses[j+7],poses[j+7]]);
        });
        requestAnimationFrame(render);
    }
    // The engine registers its own frame first and updates its view before this callback.
    requestAnimationFrame(render);
    status.textContent=matchMedia('(any-pointer: fine)').matches
        ?'Drag to look around · WASD to move'
        :'Drag to look around';
}
setup().catch(e=>{status.textContent=String(e);console.error(e);});
