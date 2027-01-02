import {reportDiagnostic} from '../shared/diagnostics.js';

// Only this explicit test moves between viewpoints. No artificial head rotation.
/** @type {{name:string,point:import('../../js/engine.d.ts').Vector3}[]} */
export const route=[
    {name:'bridge',point:[0,0,42]},
    {name:'fire',point:[0,0,28]},
    {name:'court',point:[0,0,13]}
];

/** @param {import('../../js/engine.js').Engine} engine
 * @param {()=>void} reset @param {()=>void} resize @param {()=>void} sound */
export function installQuest(engine,reset,resize,sound){
    const button=document.querySelector('#enter-vr'),status=document.querySelector('#vr-status');
    if(!(button instanceof HTMLButtonElement)||!(status instanceof HTMLElement))throw Error('Missing VR controls');
    const xr=engine.xr,query=new URLSearchParams(location.search);
    const test=query.get('tour')==='1';
    const spar=test&&query.get('spar')==='1';
    const log=test||query.get('info')==='1';
    let index=0,blocks=0,previous=-1;
    /** @param {string} text */
    const show=text=>{status.hidden=!text;status.textContent=text;};
    /** @param {unknown} error */
    function fail(error){
        show(String(error));
        if(log)reportDiagnostic('thalassa-xr-error',error);
    }
    xr.isSupported().then(ok=>{

        button.hidden=!ok;
        if(!ok&&log)show('VR není dostupné v tomto prohlížeči. '+(engine.renderer_backend()==='Gl'?'':'Zkus WebGL.'));
        if(ok&&test){
            button.textContent='Spustit VR test FPS';
            show('Test tě automaticky přemístí na tři místa. Zůstaň stát nebo sedět.');
            if(spar){
                button.focus({preventScroll:true});
                // Keyboard and controller both require user activation in Quest Browser.
                window.addEventListener('keydown',event=>{
                    if(!xr.isPresenting&&event.code==='F8'&&!event.repeat){
                        event.preventDefault();
                        button.click();
                    }
                });
            }
        }
        if(log)reportDiagnostic('thalassa-ready',undefined,{supported:ok,test,spar,
            focused:document.activeElement===button,backend:engine.renderer_backend()});
    }).catch(fail);
    button.onclick=async()=>{
        if(xr.isPresenting||button.disabled)return;
        if(log)reportDiagnostic('thalassa-enter');
        button.disabled=true;
        show('');
        try{
            document.exitPointerLock?.();
            if(test||engine.scene.rimState?.dead)reset();
            engine.scene.rimInput({reset:true,pause:false,guard:false,hook:[0,false]});
            engine.scene.rimInput({hook:[1,false]});
            sound();
            await xr.enter({resolutionScale:1,fixedFoveation:1,depthFar:350});
        }catch(error){fail(error);}
        finally{button.disabled=false;}
    };
    xr.addEventListener('start',()=>{
        index=0;blocks=0;previous=-1;
        if(log)reportDiagnostic('thalassa-start');
        engine.scene.rimInput({pause:false});
    });
    xr.addEventListener('end',()=>{
        resize();
        engine.scene.rimInput({reset:true,pause:document.hidden});
        if(log)reportDiagnostic('thalassa-xr-end');
        if(xr.lastError)fail(xr.lastError);
    });
    if(!log)return;
    xr.addEventListener('firstframe',event=>{
        const {sessionId,layerKind,frameRate,resolutionScale,depthFar}=/** @type {CustomEvent} */(event).detail;
        reportDiagnostic('xr-first-frame',undefined,{sessionId,layerKind,frameRate,resolutionScale,depthFar});
    });
    // The host ignores 60 warmup frames and only reports consecutive tracked frames.
    // Log scalar counters, never head/hand poses. Discard the first block per view.
    xr.addEventListener('performance',event=>{
        const {sessionId,sample,frames,fps,frameMs,cpuSubmitMs,frameRate,eyeViewports,resolutionScale,fixedFoveation,layerKind}=/** @type {CustomEvent} */(event).detail;
        const game=engine.scene.rimState,player=xr.player.state;
        if(!game)return;
        const valid=game.active&&!game.dead&&!game.paused&&game.frame.simulation>previous&&player.head.tracked;
        previous=game.frame.simulation;
        const view=test?route[index]?.name??'free':'free';
        const warmup=test&&index<route.length&&blocks===0;
        reportDiagnostic('xr-performance',undefined,{sessionId,sample,frames,fps,frameMs,cpuSubmitMs,frameRate,
            eyeViewports,resolutionScale,fixedFoveation,layerKind,view,warmup,valid,
            simulation:previous,health:game.health,kills:game.kills,
            guardHp:game.duel?.patrol?.health.reduce((sum,g)=>sum+g.hp,0),
            near:game.duel?.patrol?.near,
            hands:Number(player.leftHand.tracked)+Number(player.rightHand.tracked),
            panel:!!player.head.object,drawCalls:engine.debugStats().drawCalls});
        if(!test||index>=route.length)return;
        if(!valid){index=route.length;fail(Error('Měření přerušeno. Spusť test znovu.'));return;}
        // Exercise the same strike commands as the desktop combat test during
        // the court sample. Tracked head and grips continue to drive the view.
        if(++blocks<2){
            if(spar&&view==='court'){
                engine.scene.rimInput({slash:0});
                engine.scene.rimInput({slash:1});
            }
            return;
        }
        blocks=0;
        index++;
        try{
            engine.scene.rimInput({teleport:(route[index]??route[0]).point});
            if(index===route.length)reportDiagnostic('xr-benchmark-result',undefined,{sessionId,sample,views:index});
        }catch(error){index=route.length;fail(error);}
    });
}
