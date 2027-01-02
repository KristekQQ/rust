/** @param {import('../../js/engine.js').Engine} engine */
export async function createScene(engine,training=false,belfry=false) {
    const scene=engine.scene;
    scene.clear();
    engine.set_grid_visible(false);
    engine.set_light_helpers_visible(false);
    engine.set_render_effects(true,false);
    engine.postprocessing.enable('fxaa');
    engine.setBackgroundColor(belfry?[.67,.66,.55]:[.18,.018,.036]);
    engine.setSceneAppearance(belfry?{
        sky:[1.19,1.42,1.59],ground:[.79,.65,.49],sunDirection:[-55,48,32],
        exposure:1.04,fogColor:[.68,.64,.5],fogNear:28,fogFar:1960,
        shadowExtent:76,shadowTarget:[0,4,-6],shadowNear:1,shadowFar:210,
        shadowNormalBias:.049,specularAA:true
    }:{
        sky:[1.2,.95,1.36],ground:[2.64,.42,.18],sunDirection:[-55,48,32],
        exposure:1.04,fogColor:[.12,.009,.014],fogNear:51,fogFar:518,
        shadowExtent:76,shadowTarget:[0,4,-6],shadowNear:1,shadowFar:210,
        shadowNormalBias:.049,specularAA:true
    });
    scene.createLight({position:[-55,48,32],color:belfry?[3.16,2.52,1.58]:[4.45,1.91,.96]});
    const level=belfry?'belfry':'ravine';
    const [response,profiles]=await Promise.all([
        fetch(new URL(level+'.json',import.meta.url)),
        belfry?fetch(new URL('loadouts.json',import.meta.url)):undefined
    ]);
    if(!response.ok) throw Error('Chybí kolizní mapa.');
    if(profiles&&!profiles.ok) throw Error('Chybí nastavení postav.');
    const loadouts=await profiles?.json();
    const {shapes,triangles,landing,trainingSpawn,approachSpawn,approachWarden,swingTargets,arcades,court,streetGrid,cityBlocks=[]}=await response.json();
    const longRun=belfry&&new URLSearchParams(location.search).get('route')==='south';
    /** @param {string} name */
    const model=(name)=>scene.loadModel(new URL(name+'.glb',import.meta.url));
    const arcade=arcades?.length?model('arcade'):null;
    const [sky,map,warden,left,right,shield,pistol,rope,pulse,seal,embers,storm,prisoner,fire,seated,far,sentry,scout,hunter,axe]=await Promise.all(
        [belfry?'highlands':'sky',level,'warden','blade-left','blade-right','shield','pistol','tether','pulse','seal',...(belfry?[]:['embers','storm','skyhand','fire']),
            ...(training?[]:['warden-seated','warden-far','sentry','sentry-far','hunter','hunter-far'])].map(model));
    prisoner?.setPosition([-6,0,0]).setRenderOptions({castsShadow:false,receivesShadow:false}).playAnimation('The prisoner',{loop:true});
    storm?.setRenderOptions({castsShadow:false,receivesShadow:false}).playAnimation('Ashstorm',{loop:true});
    fire?.setRenderOptions({castsShadow:false,receivesShadow:false}).playAnimation('Furnace',{loop:true});
    embers?.setRenderOptions({castsShadow:false,receivesShadow:false}).playAnimation(0,{loop:true});
    sky.setRenderOptions({isStatic:true,castsShadow:false,receivesShadow:false});
    map.setRenderOptions({isStatic:true,castsShadow:true,receivesShadow:true});
    /** @type {[import('../../js/engine.d.ts').SceneObject,import('../../js/engine.d.ts').Vector3][]} */
    const buildings=[];
    /** @param {{name:string, places:[number,number,number][]}} blockInfo */
    async function placeBlock({name,places}){
        const block=await model(name);
        for(let i=0;i<places.length;i++){
            const item=i===0?block:block.createInstance();
            const [x,scale,z]=places[i];
            buildings.push([item,places[i]]);
            item.setPosition([x,0,z]).setScale([1,scale,1])
                .setRenderOptions({isStatic:true,castsShadow:true,receivesShadow:true});
        }
    }
    await Promise.all(cityBlocks.map(placeBlock));
    if(arcade){
        const bay=await arcade;
        for(let i=0;i<arcades.length;i++){
            const item=i===0?bay:bay.createInstance();
            item.setPosition(arcades[i]).setRenderOptions({isStatic:true,castsShadow:true,receivesShadow:true});
        }
    }
    /** @type {NonNullable<NonNullable<import('../../js/engine.d.ts').RimOptions['duel']>['patrol']>['guards']} */
    const guards=training?[]:[
        {position:[-1.2,0,34.8],model:sentry,far:scout,hunter:false},
        {position:[4,0,17],model:hunter,far:axe,hunter:true},
        {position:[-19,0,16],model:sentry.createInstance(),far:scout.createInstance(),hunter:false},
        {position:[22,0,16],model:hunter.createInstance(),far:axe.createInstance(),hunter:true},
        {position:[-6,0,-4],model:sentry.createInstance(),far:scout.createInstance(),hunter:false},
        {position:[4,0,-15],model:hunter.createInstance(),far:axe.createInstance(),hunter:true}
    ];
    warden.setRenderOptions({castsShadow:true,receivesShadow:true});
    for(const obj of training?[]:[seated,far,...guards.flatMap(g=>[g.model,g.far])]){
        obj.setRenderOptions({castsShadow:true,receivesShadow:true});
    }
    // One shared mesh per glow class. Rust positions each life bar and shrinks its fill.
    const positions=[-.5,-.5,-.5,.5,-.5,-.5,.5,.5,-.5,-.5,.5,-.5,-.5,-.5,.5,.5,-.5,.5,.5,.5,.5,-.5,.5,.5];
    const indices=[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,3,7,6,3,6,2,0,4,7,0,7,3,1,2,6,1,6,5];
    const life=training?[]:[[.025,.009,.014],[.94,.04,.018]].map(color=>
        scene.createMeshVariants({positions,indices,variants:[Array(12).fill(color).flat()]}));
    /** @param {number} variant */
    const bar=variant=>life[variant].createInstance().setPosition([0,-10000,0])
        .setEmission(1).setRenderOptions({castsShadow:false,receivesShadow:false});
    /** @type {NonNullable<import('../../js/engine.d.ts').RimOptions['healthBars']>} */
    const healthBars=guards.map(()=>[bar(0),bar(1)]);
    for(const mesh of life)mesh.remove();
    const other=rope.createInstance();
    const marker=scene.createSphere([0,-10000,0]).setScale([.32,.035,.32]).setEmission(1.3);
    for(const obj of [left,right,shield,pistol,rope,other,pulse,marker]){
        obj.setRenderOptions({castsShadow:false,receivesShadow:false});
    }
    // Only the transition sends a command. Rust owns the patrol phase,
    // impact wave, rendering and the rest of the combat simulation.
    seal.setRenderOptions({castsShadow:false,receivesShadow:false});
    const giant=longRun&&approachWarden;
    const bossOrigin=giant?approachWarden.slice(0,3):landing;
    /** @type {boolean|undefined} */
    let lit;
    /** @param {boolean} active */
    function lightSeal(active){
        if(lit===active)return;
        seal.setPosition(active?bossOrigin:[0,-10000,0]);
        lit=active;
    }
    function restart(){
        lightSeal(training);
        scene.configureRim({practice:true,shapes,obstacles:[],enemies:[],swords:[left,right],
            marker,healthBars,hud:[],bolts:[],beams:[],charges:[],
            duel:{warden,shield,pistol,ropes:[rope,other],pulse,origin:bossOrigin,scale:giant?approachWarden[3]:4,cityBlocks:buildings,loadouts,
                trainingSpawn:longRun?approachSpawn:training?(trainingSpawn??[0,0,11]):undefined,swingTargets,court,streetGrid,
                checkpoints:training?[]:[[0,0,16],[-26,0,16],[26,0,16],[0,0,-23]],
                patrol:training?undefined:{throne:[0,8,-54],seated,far,guards}}});
        scene.rimInput({start:true,look:[0,belfry?-90:training?-248:-36]});
    }
    restart();
    return {restart,lightSeal,triangles,shapes,map,storm,prisoner,fire};
}
