import {createObserverAudio} from './observer-audio.js';
import {initEngine} from '../../js/engine.js';
import {createScene} from './scene.js';
import {createObserverPlayback, playerCamera, sameVector} from './observer-playback.js';

const status = document.querySelector('output');
const audio = createObserverAudio(document.querySelector('#observer-sound'));
const park = [0,-1000,0];

function presenter(object) {
    let position, rotation, scale, animation;
    function setPosition(value) {
        if (sameVector(position, value)) return;
        object.setPosition(value);
        position = value;
    }
    function setRotation(value) {
        if (sameVector(rotation, value)) return;
        object.setRotation(value);
        rotation = value;
    }
    function setPose(p, facing = p?.rotation) {
        setPosition(p?.position ?? park);
        if (!p) return;
        setRotation(facing);
        if (!sameVector(scale, p.scale)) {
            object.setScale(p.scale);
            scale = p.scale;
        }
    }
    function seek(time) {
        if (animation === time) return;
        object.seekAnimation(time);
        animation = time;
    }
    return {setPosition, setRotation, setPose, seek};
}

function facing(bird, eye) {
    const [dx,dy,dz] = eye.map((v, i) => v - bird.position[i]);
    const flip = Boolean(bird.mirrored) !== (dz < 0);
    const pitch = -Math.atan2(dy, Math.hypot(dx,dz));
    const yaw = Math.atan2(dx,dz);
    return [flip ? -pitch : pitch, yaw + (flip ? Math.PI : 0), bird.rotation[2]];
}

const emit = (event, detail) => window.dispatchEvent(new CustomEvent(event, {detail}));

async function start() {
    const canvas = document.querySelector('canvas');
    const engine = await initEngine(canvas, {backend:'webgl'});
    engine.setCameraHandedness('right');
    engine.set_grid_visible(false);
    engine.set_light_helpers_visible(false);
    engine.set_render_effects(true,false);
    engine.setBackgroundColor([.46,.24,.21]);
    const scene = await createScene(engine.scene);
    engine.postprocessing.configureGodRays({density:.046,exposure:21});
    engine.postprocessing.enable('godRays',{strength:.8});
    scene.glare.setPosition(park);
    scene.bonus.pauseAnimation(true);
    const gun = await engine.scene.loadModel(new URL('../../native/bird-hunt/assets/blaster.gltf',import.meta.url));
    const guns = [gun, gun.createInstance()].map(presenter);
    const bolts = Array.from({length:24}, () => presenter(engine.scene.createMesh({
        positions:[0,0,0,1,0,.2,0,1,.2,-1,0,.2,0,-1,.2,0,0,1],
        indices:[0,2,1,0,3,2,0,4,3,0,1,4,5,1,2,5,2,3,5,3,4,5,4,1],color:[.07,.88,1]
    }).setEmission(.8)));
    for (const actor of [...guns, ...bolts]) actor.setPose(null);
    const sky = presenter(scene.sky);
    const sails = presenter(scene.sails);
    const bonus = presenter(scene.bonus);
    const birds = scene.birds.map(presenter);
    const shutters = scene.shutters.map(presenter);
    const caught = new Map();
    let phone, newest;
    const params=new URLSearchParams(location.search);
    const standby=params.get('operator')==='1' && params.get('record')==='1';
    if(location.hostname==='127.0.0.1' && typeof engine.setPersonLayer==='function'){
        try {
            const {iphoneView}=await import('./observer-iphone.js');
            phone=await iphoneView(engine,canvas,{standby});
        } catch(error){console.warn(error);}
    }
    let record,roundMeta;
    if(phone && standby){
        const {installRoundRecorder}=await import('/tools/scene-observer/round-recorder.mjs');
        ({roundMeta}=await import('./observer-round.js'));
        record=installRoundRecorder(canvas,document.querySelector('#iphone-info'),{allowStandby:true});
    }
    const cameraNames=['wide','mill','scale','player','external','side','top'];
    const views = [[[0,1.58,0],[-1.4,2,-20]],[[-.98,2.8,-14.2],[-1.4,3.83,-20.45]],[[-2.65,2.05,-3.63],[-2.71,1.05,-7.2]]];
    views.push(null,null,[[3.2,1.9,1.3],[-1.4,1.6,-7]],[[0,8,2],[-1,0,-6]]);
    const playback = createObserverPlayback();
    let view = 0;
    let eye, target, last, lastEye;

    function setView(nextEye, nextTarget) {
        if (sameVector(eye, nextEye) && sameVector(target, nextTarget)) return;
        engine.setCameraView(nextEye, nextTarget);
        if (!sameVector(eye, nextEye)) eye = nextEye;
        target = nextTarget;
    }
    function select(i) {
        view = i;
        phone?.select(i===4);
        resize();
        if(i===4 && !phone.eye)setView(...views[0]);
        else if(i===4){eye=phone.eye;target=undefined;}
        else if (views[i]) setView(...views[i]);
        else if (last) setView(...playerCamera(last.head));
        status.textContent=['Celá aréna','Mlýn','Váha','Od hráče','iPhone · TV 16:9','Z boku','Shora'][i];
    }
    function changeCamera(name){
        const index=cameraNames.indexOf(name);
        select(index<0 || (index===4 && !phone) ? 0 : index);
    }
    window.addEventListener('message',({origin,source,data})=>{
        if(origin!==location.origin || source!==parent)return;
        if(data.type==='camera')changeCamera(data.camera);
        if(data.type==='glow'){
            if(data.enabled)engine.postprocessing.enable('godRays',{strength:.8});
            else engine.postprocessing.disable('godRays');
            scene.haze.setPosition([0,data.enabled?0:-1000,0]);
        }
    });
    changeCamera(new URLSearchParams(location.search).get('camera'));
    let reportAt=0;
    function resize() {
        // captureStream reads the WebGL drawing buffer. Keep the station's
        // 16:9 output independent of the dashboard iframe and screen DPR.
        const hd=record && view===4;
        const width=hd?1280:canvas.clientWidth, height=hd?720:canvas.clientHeight;
        if(width>0 && height>0 && (width!==canvas.width || height!==canvas.height))
            engine.resize(width,height);
    }
    resize();
    window.addEventListener('resize', resize);

    let offlineTimer;
    const stream = new EventSource('/events');
    const caption=()=>['Celá aréna','Mlýn','Váha','Od hráče','iPhone · TV 16:9','Z boku','Shora'][view];
    stream.onmessage = event => {
        clearTimeout(offlineTimer);
        const parsed = JSON.parse(event.data);
        audio.ingest(parsed.audio, parsed.sampledAt);
        phone?.arrive(parsed);
        newest=parsed;
        playback.push(parsed, performance.now());
        if(status.textContent!==caption())status.textContent=caption();
        emit('observer-sample', {seq:Number(event.lastEventId), source:parsed.sampledAt, bytes:event.data.length});
    };
    function disconnect(message) {
        // A sleeping Quest may never publish the results. Finalize the
        // partial round after a reconnect grace period instead of filming a still.
        if(record && newest){
            const finalFrame=newest;
            offlineTimer=setTimeout(()=>record(roundMeta({...finalFrame,
                introCue:-1,seconds:0,resultShown:true}),false),6000);
        }
        newest=null;phone?.reset();
        playback.reset();
        audio.reset();
        status.textContent = message;
        if(parent!==window)parent.postMessage({type:'observer-metrics',presentation:'waiting'},location.origin);
        emit('observer-disconnect');
    }
    stream.addEventListener('offline', () => disconnect('Čekám na brýle'));
    stream.onerror = () => disconnect('Obnovuji připojení…');

    function syncCaught(state) {
        const present = new Set();
        for (const bird of state.caught) {
            present.add(bird.id);
            if (!caught.has(bird.id)) {
                const object = scene.birds[bird.index].createInstance().playAnimation(0).pauseAnimation(true);
                const flag = scene.flag.createInstance();
                caught.set(bird.id, {bird:presenter(object), flag:presenter(flag), objects:[object,flag]});
            }
            const item = caught.get(bird.id);
            item.bird.seek((bird.frame + .25) / 16);
            item.bird.setPose(bird.pose);
            item.flag.setPose(bird.flag);
        }
        for (const [id, {objects}] of caught) {
            if (present.has(id)) continue;
            objects.forEach(object => object.remove());
            caught.delete(id);
        }
    }
    function draw(now) {
        if(view===4 && phone.eye){eye=phone.eye;target=undefined;}
        const playbackFrame = playback.draw(now,phone?.cursor(newest));
        const ready=phone?.draw(playbackFrame?.state,playback.trackingAt);
        record?.(playbackFrame && roundMeta(playbackFrame.state),Boolean(ready && newest && !document.hidden));
        const state = playbackFrame?.state ?? last;
        if (state) {
            if (view === 3 && state !== last) setView(...playerCamera(state.head));
            if (eye !== lastEye) sky.setPosition([eye[0], eye[1] - 1.58, eye[2]]);
            if (state !== last || eye !== lastEye) {
                birds.forEach((object, i) => {
                    const bird = state.birds[i];
                    object.setPose(bird, bird ? facing(bird, eye) : undefined);
                    if (bird) object.seek((bird.frame + .25) / 16);
                });
            }
            const hands=phone?.tracking?.blasters??state.blasters;
            guns.forEach((object,i)=>object.setPose(hands[i]));
            if (state !== last) {
                scene.setClock(state.seconds, state.introCue);
                scene.setStartSignal(state.introCue, state.handoffProgress);
                sails.setRotation([0,0,state.rotorAngle]);
                for (const [objects, values] of [[shutters,state.shutters],[bolts,state.bolts]]) {
                    objects.forEach((object, i) => object.setPose(values[i]));
                }
                bonus.setPose(state.bonus);
                if (state.bonus && state.bonusTime != null) bonus.seek(state.bonusTime);
                scene.scoreUi.applyObserver(state.scale);
                syncCaught(state.scale);
                last = state;
            }
            lastEye = eye;
        }
        if (playbackFrame) {
            if(now-reportAt>350 && parent!==window){
                reportAt=now;
                const values=Object.fromEntries([...document.querySelectorAll('[data-stat]')].map(e=>[e.dataset.stat,e.textContent]));
                const age=phone?.age(state)??playbackFrame.age+playbackFrame.buffer;
                const birds=state.birds.filter(Boolean).length,caught=state.scale.caught.length,hands=state.blasters.filter(Boolean).length;
                parent.postMessage({type:'observer-metrics',ageMs:age,uncertaintyMs:phone?.uncertainty(),healthy:true,
                    presentation:age>1500?'paused':age>350?'delayed':'live',kibPerSec:Number(values.bandwidth)||0,
                    state:{flying:{length:birds},fragments:caught,swords:hands,head:true}},location.origin);
                parent.postMessage({type:'birds-status',birds,caught,hands,values,
                    info: (view===4?document.querySelector('#iphone-info>output').textContent:caption())+' · '+values.fps+' FPS · '+values.skipped+' přeskočeno'},location.origin);
            }
            audio.draw(state.sampledAt);
            const {age, buffer, held, prediction} = playbackFrame;
            emit('observer-draw', {age, buffer, held, prediction});
        } else emit('observer-draw', null);
        requestAnimationFrame(draw);
    }
    requestAnimationFrame(draw);
}

start().catch(error => {status.textContent = String(error); console.error(error);});
