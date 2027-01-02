import {installXRSimulator} from './xr/simulator.js';
import {XRTestRun,publishXRReport,pixelDifference} from './xr/testkit.js';
import {gpuBindingClass} from './xr/gpu-binding.js';
import {assertForeground} from './pixels.js';

const sim=installXRSimulator({profile:{id:'hunter',hz:72,eyeWidth:320,eyeHeight:320},clockTimers:false});
const gpu=new URLSearchParams(location.search).get('backend')==='auto';
const bindings=[],validationErrors=[];
const originalBinding=Object.getOwnPropertyDescriptor(globalThis,'XRGPUBinding');
if(gpu)Object.defineProperty(globalThis,'XRGPUBinding',{configurable:true,writable:true,
    value:gpuBindingClass({width:320,height:320,bindings,validationErrors})});
const both=()=>gpu?Promise.all([0,1].map(i=>bindings.at(-1).pixels(i))):['left','right'].map(eye=>sim.pixels(eye));
const run=new XRTestRun('thalassa-attacks-xr',sim,publishXRReport);
const el=id=>document.getElementById(id);
let engine;
await run.execute(async test=>{
    const response=await fetch('../examples/thalassa-attacks/index.html');
    const page=new DOMParser().parseFromString(await response.text(),'text/html');
    page.querySelectorAll('script').forEach(node=>node.remove());
    page.querySelector('#swish').src='../examples/thalassa-attacks/svih.svg';
    document.body.replaceChildren(...page.body.children);
    engine=await (await import('../examples/thalassa-attacks/main.js')).launched;
    const enter=el('enter-vr');
    test.assert(engine&&!enter.disabled,'WebXR assets available',el('status').textContent);
    const xr=engine.xr;
    // Keep stereo evidence in the browser runner's report, outside the live
    // XR callbacks. Compare builds on the same backend, device and driver.
    const snapshots=[];
    const capture=(label,eyes)=>snapshots.push(...eyes.map(({width,height,data},index)=>
        ({label,eye:index===0?'left':'right',width,height,data:data.slice()})));
    const exit=async()=>{
        await xr.exit();
        if(gpu){
            const binding=bindings.at(-1);
            await binding.checkValidation(test);
            binding.destroy();
        }
    };
    const frame=(input={})=>{
        sim.frame(input);
        if(xr.lastError)throw xr.lastError;
    };
    const hands=(gripL,gripR)=>({head:{tracked:true,position:[0,1.6,0]},
        controllers:Object.fromEntries(['left','right'].map((hand,i)=>[hand,{
            position:[i?.25:-.25,1.3,-.23],orientation:[Math.sin(.13),0,0,Math.cos(.13)],
            buttons:[0,i?gripR:gripL,0,0,0,0],axes:[0,0,0,0]}]))});
    async function waitForPhysics(predicate){
        const deadline=performance.now()+12000;
        while(!predicate()&&performance.now()<deadline){
            const worker=xr.physicsWorkerStatus;
            if(worker.status==='fallback')throw new Error('Physics worker failed: '+worker.error);
            await new Promise(resolve=>setTimeout(resolve,10));
        }
        if(!predicate())throw new Error('Physics worker timeout: '+JSON.stringify(xr.physicsWorkerStatus));
    }
    async function start(label,hp){
        await enter.onclick();
        test.assert(xr.isPresenting,label+' enters immersive VR',el('vr-info').innerText);
        frame(hands(0,0));frame();frame();
        const state=engine.scene.rimState;
        test.assert(state?.xr&&state.duel.hp===hp&&state.health===100&&state.frame.simulation>0,label+' uses the human combat clock',state?.duel);
        test.assert(xr.player.leftHand.tracked&&xr.player.rightHand.tracked,label+' equips both hands');
        const [left,right]=await both();
        capture(label,[left,right]);
        assertForeground(left,'left');assertForeground(right,'right');
        test.assert(pixelDifference(left,right)>100,label+' stereo views');
    }
    if(document.body.classList.contains('playing'))el('play').click();
    const clock=el('clock').textContent;
    sim.denyNextRequest();
    await enter.onclick();
    test.assert(clock&&clock!=='0:00'&&clock===el('clock').textContent&&!document.body.classList.contains('playing')
        &&el('vr-info').open&&!xr.isPresenting&&!enter.disabled,'Denied permission preserves the paused AI fight',clock);
    el('vr-info').close();
    await start('Amber',1000);
    frame(hands(1,1));
    for(let i=0;i<11;i++)frame();
    const latched=engine.scene.rimState;
    test.assert(latched.duel.hooks.every(at=>at&&at[1]>4&&at[2]>6)&&latched.player.position.z<30,'Both hooks latch on the queen and pull the player',latched.duel);
    if(gpu){
        // A missing projection texture is not a tracking loss. Gameplay ran on
        // the missed callback, so the next valid pose still has a nonzero dt.
        const layer=bindings.at(-1),acquire=layer.getViewSubImage;
        layer.getViewSubImage=function(target,view){
            if(view.eye==='right')throw new DOMException('Unable to acquire the WebGPU projection layer texture.','OperationError');
            return acquire.call(this,target,view);
        };
        try{frame(hands(1,1));}finally{layer.getViewSubImage=acquire;}
        frame(hands(1,1));
        test.assert(engine.scene.rimState.duel.hooks.every(Boolean),'Acquisition recovery preserves both held hooks');
    }
    frame(hands(0,1));
    const [left,right]=engine.scene.rimState.duel.hooks;
    test.assert(!left&&!!right,'Left release keeps right tether');
    frame({head:{tracked:false}});
    test.assert(!xr.player.leftHand.tracked&&!xr.player.rightHand.tracked,'Tracking loss clears grips');
    await exit();
    test.assert(!xr.isPresenting&&!engine.scene.rimState&&!enter.disabled,'Returns to the original AI controls');
    await start('Reentry',1000);
    engine.scene.rimInput({teleport:[0,6.3,11.21]});
    const blade=(x,a,b)=>({controllers:{right:{position:[x,1.30,-.28],orientation:[0,0,0,1],buttons:[0,0,0,0,a,b]}}});
    frame(blade(0,1,1));
    const boosting=engine.scene.rimState.duel.skills;
    test.assert(boosting.empowered&&!boosting.charged,'B takes effect immediately, A waits for release',boosting);
    frame(blade(0,0,0));
    const charging=engine.scene.rimState.duel.skills;
    test.assert(charging.charged&&charging.empowered,'A + B coexist before the first hit',charging);
    for(let i=0;i<5;i++)frame();
    test.assert(engine.scene.rimState.duel.hp===1000,'Stationary sword causes no damage');
    for(let i=1;i<=8;i++)frame(blade(i*.06,0,0));
    const struck=engine.scene.rimState.duel.skills;
    test.assert(struck.empowered&&!struck.charged&&struck.impact,'A triggers one impact, B stays active',struck);
    const remaining=engine.scene.rimState.duel.hp;
    test.assert(remaining<=955,'Physical slash consumes A with the B boost',remaining);
    frame({controllers:{left:{buttons:[0,0,0,0,1,0]}}});
    frame({controllers:{left:{buttons:[0,0,0,0,0,0]}}});
    test.assert(engine.scene.rimState.player.position.z>25,'X returns to safety');
    await exit();
    for(const [actor,map,weapon,hp] of [['porcelain','city','staff',435],['mukade','court','tachi',650],['warden','cathedral','sword',650],['hunter','court','axe',665]]){
        el('actor').value=actor;await el('actor').onchange();
        el('map').value=map;await el('map').onchange();
        document.querySelector('[data-weapon="'+weapon+'"]').click();
        while(!el('change').hidden)await new Promise(r=>requestAnimationFrame(r));
        if(actor==='warden'){
            // Simulate a host policy that denies only this module worker.
            const WorkerClass=globalThis.Worker;
            try {
                globalThis.Worker=class extends WorkerClass {
                    constructor(url,options){
                        if(options?.name==='rim-xr-physics')throw new Error('test worker unavailable');
                        super(url,options);
                    }
                };
                await start(actor,hp);
            } finally { globalThis.Worker=WorkerClass; }
            const before=engine.scene.rimState.player.position;
            const walk=hands(0,0);
            walk.controllers.left.axes=[0,0,0,-1];
            frame(walk);frame(walk);
            const state=engine.scene.rimState;
            test.assert(xr.physicsWorkerStatus.status==='fallback'&&!state.physics.enabled&&
                Math.hypot(state.player.position.x-before.x,state.player.position.z-before.z)>.01,
                'Worker startup failure preserves inline locomotion',xr.physicsWorkerStatus);
        } else await start(actor,hp);
        if(actor==='porcelain'){
            // No movement. Compare only the lower half where the swords are,
            // outside the head-locked skill indicators.
            const delta=(before,after)=>before.map((pic,i)=>{
                let changed=0;
                for(let j=pic.data.length/2;j<pic.data.length;j+=4){
                    const a=pic.data,b=after[i].data;
                    if(Math.abs(a[j]-b[j])+Math.abs(a[j+1]-b[j+1])+Math.abs(a[j+2]-b[j+2])>100)changed++;
                }
                return changed;
            });
            const power=(a,b)=>{const pose=hands(0,0);pose.controllers.right.buttons=[0,0,0,0,a,b];frame(pose);};
            const normal=await both();
            power(0,1);
            const hot=await both();
            power(1,0);power(0,0);
            const charged=await both();
            capture('city-normal',normal);capture('city-boost',hot);capture('city-charge',charged);
            const boostDiff=delta(normal,hot),auraDiff=delta(hot,charged);
            test.assert(boostDiff.every(n=>n>80),'B changes blade pixels in both eyes',boostDiff);
            test.assert(auraDiff.every(n=>n>80),'A overlays the charged spiral in both eyes',auraDiff);
            frame({head:{tracked:false}});frame(hands(0,0));frame();
            const restored=engine.scene.rimState.duel.skills;
            test.assert(restored.charged&&restored.empowered,'Tracking recovery keeps both skills',restored);
            // Exercise the real asynchronous WASM worker, including a lost pose
            // while a response is queued. A delivered message alone is not a pass.
            await waitForPhysics(()=>xr.physicsWorkerStatus.status==='ready'&&
                xr.physicsWorkerStatus.jobsSent===xr.physicsWorkerStatus.jobsCompleted);
            // Drain the step from the synchronous tracking-loss burst above.
            // That burst deliberately advanced several frames in one JS task,
            // so its last step could not have been dispatched while busy.
            const warmup=xr.physicsWorkerStatus.jobsCompleted;
            frame(hands(0,0));
            await waitForPhysics(()=>xr.physicsWorkerStatus.jobsCompleted>warmup);
            const before=engine.scene.rimState.physics;
            const walk=hands(0,0);
            walk.controllers.left.axes=[0,0,0,-1];
            const position=engine.scene.rimState.player.position;
            for(let i=0;i<5;i++){
                const received=xr.physicsWorkerStatus.jobsCompleted;
                frame(walk);
                await waitForPhysics(()=>xr.physicsWorkerStatus.jobsCompleted>received);
            }
            const applied=engine.scene.rimState.physics;
            const moved=engine.scene.rimState.player.position;
            test.assert(applied.enabled&&applied.completed===before.completed+5&&
                applied.fallback===before.fallback&&Math.hypot(moved.x-position.x,moved.z-position.z)>.02,
                'Worker moves the hunter in the city',{before,applied,position,moved});
            frame({head:{tracked:false}});
            const lost=engine.scene.rimState.physics;
            test.assert(lost.invalidated>applied.invalidated,'Tracking loss rejects buffered motion',lost);
            frame(hands(0,0));
            test.assert(engine.scene.rimState.physics.completed===lost.completed,'No motion replay after tracking loss');

        }
        await exit();
        test.assert(xr.physicsWorkerStatus.status==='disabled',actor+' releases the physics worker');
        test.assert(el('actor').value===actor&&el('map').value===map,actor+' returns to selected map');
    }
    test.report.eyeFrames=await Promise.all(snapshots.map(async({data,...info})=>{
        const digest=await crypto.subtle.digest('SHA-256',data);
        return {...info,sha256:Array.from(new Uint8Array(digest),n=>n.toString(16).padStart(2,'0')).join('')};
    }));
});
if(gpu){
    if(originalBinding)Object.defineProperty(globalThis,'XRGPUBinding',originalBinding);
    else delete globalThis.XRGPUBinding;
}
sim.dispose();
