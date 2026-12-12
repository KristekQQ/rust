import {createMillScale, createMillClock} from './mill-scale.js';

import {createStartSignal} from './start-signal.js';

/** @param {string} name */
const asset = (name,version='mill-window-1') => new URL('../../native/bird-hunt/assets/'+name+'.gltf?v='+version,import.meta.url);
/** @param {import('../../js/engine.js').Scene} scene */
export async function createScene(scene) {
    const sun=await (await fetch(new URL('../../native/bird-hunt/assets/sun-position.json?v=mill-window-1',import.meta.url))).json();
    scene.createLight({position:sun,color:[1.40,.72,.27]});
    (await scene.loadModel(asset('meadow'))).setRenderOptions({isStatic:true,castsShadow:true});
    (await scene.loadModel(asset('sun-aperture'))).setRenderOptions({isStatic:true,castsShadow:true});
    const sails=await scene.loadModel(asset('sails'));
    sails.setPosition([-1.40,4.45,-20]).setRenderOptions({isStatic:false,castsShadow:true});
    const setClock=createMillClock(scene);
    const leaf=await scene.loadModel(asset('mill-shutter'));
    const shutters=[leaf,leaf.createInstance()];
    for(const shutter of shutters) shutter.setRenderOptions({isStatic:false,castsShadow:true});
    const catalog=await (await fetch(new URL('../../native/bird-hunt/assets/birds.json',import.meta.url))).json();
    const ids=['blue','duck','cock','green','pistachio','flight'];
    const originals=await Promise.all(ids.map(name=>scene.loadModel(asset(name))));
    const gilded=await Promise.all(['gold-cock','gold-green'].map(name=>scene.loadModel(asset(name))));
    const birds=originals.concat(originals.map(bird=>bird.createInstance()),
        originals.slice(0,2).map(bird=>bird.createInstance()),gilded,originals.slice(4,6).map(bird=>bird.createInstance()));
    const flag=await scene.loadModel(asset('mill-scale-flag','white-cloth-1'));
    flag.setPosition([0,-1000,0]).setRenderOptions({castsShadow:false});
    const scoreUi=createMillScale(scene,birds,flag,ids.map(id=>catalog.birds[id].name),catalog.gold_variant.point_multiplier);
    const bonus=await scene.loadModel(asset('ammo-infinity'));
    bonus.playAnimation(0);
    bonus.setRenderOptions({castsShadow:false,receivesShadow:false}).setPosition([0,-1000,0]);
    for(const bird of birds){
        bird.setRenderOptions({castsShadow:false});
        bird.playAnimation(0).pauseAnimation(true);
        bird.setPosition([0,-5,0]);
    }
    const sky=await scene.loadModel(asset('sunset-sky'));
    sky.setRenderOptions({castsShadow:false});
    const glare=await scene.loadModel(asset('sun-glare'));
    glare.setRenderOptions({castsShadow:false,receivesShadow:false}).setPosition([0,-5,0]);
    const haze=await scene.loadModel(new URL('./preview-haze.gltf?v=mill-window-1',import.meta.url));
    haze.setRenderOptions({castsShadow:false,receivesShadow:false});
    return {flag,birds,sails,shutters,glare,haze,sky,bonus,scoreUi,setClock,setStartSignal:createStartSignal(scene)};
}
