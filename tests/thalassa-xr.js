import {initEngine,installRuntimeInfo} from '../examples/shared/runtime-info.js';
import {createScene} from '../examples/thalassa/scene.js';
import {installQuest,route} from '../examples/thalassa/xr.js';
import {installXRSimulator} from './xr/simulator.js';
import {XRTestRun,publishXRReport,pixelDifference} from './xr/testkit.js';
import {assertForeground} from './pixels.js';

const sim=installXRSimulator({profile:{id:'thalassa-72',hz:72,eyeWidth:320,eyeHeight:320},clockTimers:false});
const run=new XRTestRun('thalassa-xr',sim,publishXRReport);
let engine;
await run.execute(async test=>{
    engine=await initEngine(document.querySelector('canvas'),{backend:'webgl'});
    document.documentElement.dataset.rendererBackend=engine.renderer_backend();
    const scene=await createScene(engine),info=installRuntimeInfo(engine);
    installQuest(engine,scene.restart,()=>{},()=>{});
    const enter=document.querySelector('#enter-vr');
    await enter.onclick();
    const xr=engine.xr;
    test.assert(xr.isPresenting&&sim.session.renderState.depthFar===350,'VR starts with the whole ravine visible');
    const frame=(input={})=>{
        sim.frame(input);
        test.assert(!xr.lastError,'XR frame succeeds',String(xr.lastError));
    };
    frame({head:{position:[0,1.6,0]},controllers:{left:{position:[-.35,1.1,-.3]},right:{position:[.35,1.1,-.3]}}});
    frame();
    const panel=xr.player.head.object;
    test.assert(!!panel&&xr.player.leftHand.tracked&&xr.player.rightHand.tracked,'Spatial panel and both grips tracked');
    for(const eye of ['left','right'])assertForeground(sim.pixels(eye),eye);
    test.assert(pixelDifference(sim.pixels('left'),sim.pixels('right'))>100,'Stereo parallax');
    const initial=engine.scene.rimState.frame.simulation,fire=scene.fire.info.playback.time;
    const near=[];
    for(const {point} of route){
        engine.scene.rimInput({teleport:point});frame();frame();
        const head=xr.player.head.position;
        const expected=[head[0]+.9,.35,head[2]-1];
        test.assert(panel.meshInfo.position.every((v,i)=>Math.abs(v-expected[i])<.01),'Panel follows the player at the right foot',panel.meshInfo.position);
        near.push(engine.scene.rimState.duel.patrol.near);
    }
    test.assert(near[0]===1&&near[1]===2&&near[2]===1&&engine.scene.rimState.frame.simulation>initial&&scene.fire.info.playback.time!==fire,'Patrol LOD, simulation and fire advance',near);
    const down={orientation:[-Math.sin(.4),0,0,Math.cos(.4)]};
    info.setVisible(false);frame({head:down,dt:0});
    const eyes=['left','right'].map(eye=>sim.pixels(eye));
    info.setVisible(true);frame({dt:0});
    for(const [i,eye] of ['left','right'].entries()){
        test.assert(pixelDifference(eyes[i],sim.pixels(eye))>150,'FPS panel visible in '+eye+' eye');
    }
    frame({head:{tracked:false}});
    test.assert(panel.meshInfo.position[1]<-9000,'Tracking loss hides panel');
    await xr.exit();await enter.onclick();frame({head:{tracked:true,position:[0,1.6,0]}});
    test.assert(xr.player.head.object?.id===panel.id&&panel.meshInfo.position[1]>0,'Reentry restores one panel');
    await xr.exit();
});
engine?.dispose();sim.dispose();
