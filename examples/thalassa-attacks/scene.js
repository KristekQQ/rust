import {createHud,physicalMap,scaled} from './vr.js';
/** @typedef {import('../../js/engine.js').AttackDefinition} Definition */
/** @typedef {{id:string,basic?:number,title:string,description:string,duration:number,weapon:'axe'|'staff'|'sword'|'tachi',palette:string,cues:[number,string][],clip:Definition['clip']}} Move */
/** @param {import('../../js/engine.js').Engine} engine @param {()=>number} [canvasAspect] */
export async function createScene(engine,canvasAspect=()=>window.innerWidth/Math.max(1,window.innerHeight)){
    const scene=engine.scene;
    scene.clear();engine.set_grid_visible(false);engine.set_light_helpers_visible(false);
    engine.set_render_effects(true,false);
    engine.postprocessing.enable('fxaa');
    engine.postprocessing.enable('bloom',{strength:.39});
    engine.setBackgroundColor([.045,.084,.11]);
    const keyLight=scene.createLight({position:[-20,26,15],color:[2.4,2.62,2.85]});
    let stageSize=0,closeUp=false,current='',hive=false;
    // Keep the arena at a human scale as long as it fits under both feet.
    /** @param {number} size */
    function frameStage(size,close=false,colony=false,tracked=false){
        if(stageSize===size&&closeUp===close&&hive===colony)return;
        hive=colony;
        stageSize=size;closeUp=close;
        const sky=Math.max(1,size),floor=Math.max(1,size*.39);
        const church=current==='cathedral',city=current==='city';
        const unit=tracked?size:1;
        for(const root of stages.get(current)?.roots??[]){
            const factor=current==='court'&&!tracked?(root.sky?sky:floor):unit;
            root.obj.setScale(scaled(root.size,factor)).setPosition(scaled(root.at,unit));
        }
        keyLight.set(colony?scaled([19,24,16],unit):[-20*sky,26*sky,15*sky],colony?[3.18,2.88,2.46]:city?[3.60,2.85,2.10]:[2.4,2.62,2.85]);
        engine.setSceneAppearance({
            sky:colony?[1.21,1.42,1.68]:city?[.96,1.24,1.58]:[.82,1.08,1.35],ground:colony?[.96,.79,.62]:city?[.65,.50,.41]:[.46,.40,.42],sunDirection:colony?[19,24,16]:[-20,26,15],exposure:church?1.32:1.16,
            fogColor:close?[.009,.016,.028]:church?[.196,.268,.355]:city?[.43,.56,.69]:[.044,.086,.109],fogNear:close?4.8*size:church?9*unit:city?12*unit:22*sky,
            fogFar:close?143*sky:church?130*unit:city?217*unit:265*sky,shadowTarget:[0,(close?5.7:2.1)*size,0],
            shadowExtent:22*sky,shadowNear:1,shadowFar:85*sky,shadowNormalBias:.037*sky,specularAA:true
        });
    }
    const [rules,loadout]=await Promise.all(['duel','../thalassa/loadouts'].map(async name=>{
        const res=await fetch(new URL(name+'.json',import.meta.url));
        if(!res.ok)throw Error('Chybí nastavení '+name);
        return res.json();
    }));
    /** @typedef {import('../../js/engine.js').ModelObject} Model */
    /** @typedef {import('../../js/engine.js').Vector3} V3 */
    /** @typedef {NonNullable<import('../../js/engine.js').DuelDefinition['scenery']>} Geometry */
    /** @typedef {{name:string,hulls?:[number,number][],places:[number,number,number,number,number,number][]}} Module */
    /** @typedef {{radius:number,models:Module[]}&Geometry} District */
    /** @typedef {{obj:Model,at:V3,size:V3,casts:boolean,sky:boolean}} Root */
    /** @typedef {{roots:Root[],radius:number,scenery?:Geometry}} Stage */
    /** @type {Map<string,Stage>} */
    const stages=new Map();
    /** @type {Map<string,Promise<void>>} */
    const staging=new Map();
    const paint=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    /** @param {Root} root @param {boolean} visible */
    function display({obj,at,casts,sky},visible){
        obj.setPosition(visible?at:[0,-10000,0])
            .setRenderOptions({isStatic:true,castsShadow:visible&&casts,receivesShadow:visible&&!sky});
    }
    /** @param {string} key @returns {Promise<District>} */
    async function manifest(key){
        if(key==='court')return {radius:rules.radius,anchors:[],shapes:[],
            models:['stage','stage-sky'].map(name=>({name,places:[[0,0,0,1,1,1]]}))};
        if(!['city','cathedral'].includes(key))throw Error('Unknown arena');
        const res=await fetch(new URL(key+'.json',import.meta.url));
        if(!res.ok)throw Error('Missing arena '+key);
        return res.json();
    }
    /** @typedef {(name:string,completed:number,total:number)=>void} Progress */
    /** @param {string} key @param {boolean} preview @param {Progress} [progress] */
    async function stream(key,preview,progress){
        const {radius,models,shapes,anchors}=await manifest(key);
        const first=['cathedral-pier','cathedral-water','cathedral-gallery','cathedral-vault',
            'cathedral-apse-rose','cathedral-apse','cathedral-transept-rose','cathedral-transept',
            'cathedral-ceiling','city-streets','city-skyline'];
        const order=(/** @type {Module} */ m)=>first.includes(m.name)?first.indexOf(m.name):first.length;
        models.sort((a,b)=>order(a)-order(b));
        /** @type {Root[]} */
        const roots=[];
        /** @type {NonNullable<Geometry['blocks']>} */
        const blocks=[];
        /** @type {Model[]} */
        const rigs=[];
        if(preview){
            current=key;
            frameStage(1);
            const church=key==='cathedral';
            engine.setFixedCamera(church?[1.6,2.1,18]:[4,4,12],church?[-.046,.22,-1]:[-.27,-.08,-1],
                [0,1,0],1.12,canvasAspect());
        }
        // Bound simultaneous imports. The Rust importer registers each GLB
        // once. Yield between modules so earlier geometry can actually render.
        let next=0,done=0,failed=false;
        async function worker(){
            try{
                while(!failed&&next<models.length){
                    const {name,places,hulls}=models[next++];
                    if(!/^(stage(-sky)?|city-(house-[0-4]|skyline|streets)|cathedral-[a-z-]+)$/.test(name)
                        ||!places.length||hulls&&hulls.length!==places.length)throw Error('Invalid arena module '+name);
                    const model=await scene.loadModel(new URL(name+'.glb',import.meta.url));
                    const pool=hulls?Array.from({length:4},()=>model.createInstance().setPosition([0,-10000,0])
                        .setRenderOptions({isStatic:false,castsShadow:false,receivesShadow:false})):[];
                    rigs.push(...pool);
                    const sky=name==='stage-sky';
                    const casts=!sky&&!['cathedral-water','cathedral-ceiling','city-skyline','city-streets'].includes(name);
                    for(const [i,[x,y,z,sx,sy,sz]] of places.entries()){
                        const obj=i?model.createInstance():model;
                        obj.setScale([sx,sy,sz]);
                        if(hulls)blocks.push({model:obj,pool,first:hulls[i][0],count:hulls[i][1],at:[x,sy,z]});
                        /** @type {Root} */
                        const root={obj,at:[x,y,z],size:[sx,sy,sz],casts,sky};
                        roots.push(root);
                        display(root,preview);
                    }
                    if(!failed)progress?.(name,++done,models.length);
                    await paint();
                }
            }catch(error){failed=true;throw error;}
        }
        const result=await Promise.allSettled([worker(),worker()]);
        const error=result.find(r=>r.status==='rejected');
        if(error){
            for(const rig of rigs)rig.remove();
            for(const root of roots)root.obj.remove();
            throw error.reason;
        }
        stages.set(key,{radius,scenery:key==='court'?undefined:{anchors,shapes,blocks},roots});
    }
    /** @param {string} key @param {boolean} [preview] @param {Progress} [progress] */
    function prepare(key,preview=false,progress){
        if(stages.has(key))return;
        const old=staging.get(key);
        if(old)return old;
        const job=stream(key,preview,progress).finally(()=>staging.delete(key));
        staging.set(key,job);
        return job;
    }
    /** @param {string} key */
    function stage(key){
        const map=stages.get(key);
        if(!map)throw Error('Arena is not loaded');
        if(current!==key){
            for(const root of stages.get(current)?.roots??[])display(root,false);
            for(const root of map.roots)display(root,true);
            current=key;
            stageSize=0;
        }
        return map;
    }
    // A scaled courtyard has shorter lines than the full Quest city.
    // Override only this fetched catalog, leaving the headset preset intact.
    const physicalLoadout=structuredClone(loadout);
    Object.assign(loadout.hooks[loadout.characters[loadout.activeCharacter].hooks],rules.chainsPreview);
    // Keep requests separate from live objects: a late skin load can warm
    // the cache but cannot replace the fighter selected in the meantime.
    /** @type {Map<string,Model>} */
    const assets=new Map();
    /** @type {Map<string,Promise<void>>} */
    const imports=new Map();
    /** @param {string} name */
    function asset(name){
        const obj=assets.get(name);
        if(!obj)throw Error('Missing model '+name);
        return obj;
    }
    const brood=['amber-queen','amber-guard','amber-nurse','amber-silk','amber-pool'];
    const colors=['ember','frost','void','jade','gold'];
    const gear=['duelist','../thalassa/blade-left','../thalassa/blade-right','chain','../thalassa/pulse'];
    /** @param {string} name */
    function load(name){
        if(assets.has(name))return;
        const pending=imports.get(name);
        if(pending)return pending;
        const job=scene.loadModel(new URL(name+'.glb',import.meta.url)).then(obj=>{
            const shadow=(!brood.includes(name)||name==='amber-queen')&&!colors.includes(name)&&(!gear.includes(name)||name==='duelist');
            obj.setPosition([0,-340,0]).setRenderOptions({castsShadow:shadow,receivesShadow:shadow});
            assets.set(name,obj);
        }).finally(()=>imports.delete(name));
        imports.set(name,job);
        return job;
    }
    /** @param {Move['weapon']} weapon @param {string} actor @param {string} finish */
    function outfit(weapon,actor,finish){
        const doll=actor==='porcelain',hunter=actor==='hunter';
        const model=actor==='mukade'?'mukade':doll?'porcelain':hunter?
            {axe:'../thalassa/hunter',staff:'hunter-body',sword:'hunter-sword',tachi:'hunter-body'}[weapon]:
            weapon==='sword'?'warden-sword':'warden-body';
        const crescent=finish==='moon'||(finish==='auto'&&doll);
        const weaponModel=weapon==='tachi'?'mukade-tachi':weapon==='staff'?(crescent?'moon-staff':'star-staff'):
            weapon==='axe'&&!hunter?'court-axe':(doll||actor==='mukade')?'court-sword':undefined;
        return {model,weaponModel};
    }
    /** @param {Move['weapon']} weapon @param {string} actor @param {string} finish @param {boolean} duel @param {boolean} [measure] @param {string} [effect] */
    function equip(weapon,actor,finish,duel,measure=false,effect='off'){
        const {model,weaponModel}=outfit(weapon,actor,finish);
        const fx=duel?colors:colors.filter(name=>name===effect);
        const names=(actor==='amber'?[...brood,...gear,'ember','gold']:
            [model,...(weaponModel?[weaponModel]:[]),...(duel?gear:measure?['../thalassa/hunter']:[]),...fx])
            .filter(name=>!assets.has(name));
        if(!names.length)return;
        let next=0;
        async function worker(){
            while(next<names.length){
                await load(names[next++]);
                if(next<names.length)await paint();
            }
        }
        return Promise.all([worker(),worker()]).then(()=>{});
    }
    /** @type {Model[]} */
    const extra=[];
    function equipment(){
        const [hero,left,right,tether,pulse]=gear.map(asset);
        if(!extra.length){
            for(const src of [tether,asset('ember'),asset('gold')])
                extra.push(src.createInstance().setPosition([0,-340,0]).setRenderOptions({castsShadow:false,receivesShadow:false}));
        }
        const [other,feedback,seal]=extra;
        return {hero,left,right,tether,pulse,other,feedback,seal};
    }
    /** @type {NonNullable<import('../../js/engine.d.ts').DuelDefinition['partners']>} */
    const partners=[];
    /** @param {number} count */
    function additionalHunters(count){
        const {hero,left,right,tether}=equipment();
        while(partners.length<count){
            /** @type {typeof partners[number]} */
            const partner={hero:hero.createInstance(),blades:[left.createInstance(),right.createInstance()],
                ropes:[tether.createInstance(),tether.createInstance()],feedback:asset('ember').createInstance()};
            for(const obj of [partner.hero,...partner.blades,...partner.ropes,partner.feedback]){
                const shadow=obj===partner.hero;
                obj.setPosition([0,-340,0]).setRenderOptions({castsShadow:shadow,receivesShadow:shadow});
                extra.push(obj);
            }
            partners.push(partner);
        }
        return partners.slice(0,count);
    }
    /** @type {Map<string,Model[]>} */
    const broods=new Map();
    /** @param {string} name @param {number} count */
    function swarm(name,count){
        const src=asset(name),batch=broods.get(name)??[src];
        while(batch.length<count){
            const member=src.createInstance().setPosition([0,-340,0])
                .setRenderOptions({castsShadow:false,receivesShadow:false});
            batch.push(member);extra.push(member);
        }
        broods.set(name,batch);
        // Preserve the high-water pool but only bind this party's roster.
        return batch.slice(0,count);
    }
    /** @type {Model|undefined} */
    let witness;
    /** @param {Move['weapon']} weapon @param {string} actor @param {string} finish */
    function dressed(weapon,actor,finish){
        const names=outfit(weapon,actor,finish);
        return {model:asset(names.model),weaponModel:names.weaponModel?asset(names.weaponModel):undefined};
    }
    /** @type {ReturnType<typeof scene.bindAttackDuel>|undefined} */
    let fight;
    function clearDuel(){
        if(!fight)return;
        fight.dispose();fight=undefined;
        for(const view of [...extra,...assets.values()])view.setPosition([0,-340,0]).setRotation([0,0,0]);
    }
    /** @param {Move[]} moves @param {Move['weapon']} weapon @param {string} actor @param {boolean} chains @param {number} seed @param {string} finish @param {number} hunters @param {string} level */
    function battle(moves,weapon,actor,chains,seed,finish,hunters,level){
        clearDuel();
        const map=stage(level);
        frameStage(1,false,actor==='amber');
        witness?.setPosition([0,-340,0]);
        const {hero,left,right,tether,pulse,other,feedback,seal}=equipment();
        player?.dispose();player=undefined;
        for(const view of assets.values())view.setPosition([0,-340,0]);
        if(actor==='amber'){
            if(level!=='cathedral'||!map.scenery)throw Error('Missing cathedral');
            const {shapes,anchors}=map.scenery;
            const bossHp=rules.brood.hp;
            const {guards,nurses}=rules.brood.byHunters[hunters];
            fight=scene.bindAttackDuel({queen:asset('amber-queen'),pool:asset('amber-pool'),pulse,
                guards:swarm('amber-guard',guards),nurses:swarm('amber-nurse',nurses),
                links:swarm('amber-silk',nurses),hunterColors:rules.hunterColors,nurseHeal:rules.brood.nurseHeal,
                hunters:[{hero,blades:[left,right],ropes:[tether,other],feedback},...additionalHunters(hunters-1)],
                scenery:{shapes,anchors},loadout,seed,chains,radius:map.radius,bossHp,heroHp:rules.heroHp});
            return {step:fight.step,playFrame:fight.playFrame,debugShapes:fight.debugShapes,setHitEffects:fight.setHitEffects,heroHp:rules.heroHp};
        }
        const {model:boss,weaponModel}=dressed(weapon,actor,finish);
        fight=scene.bindAttackDuel({boss,weaponModel,hero,blades:[left,right],ropes:[tether,other],feedback,seal,pulse,loadout,chains,seed,
            ...attackKit(moves,weapon,actor),handThrow:true,
            hunterColors:rules.hunterColors,radius:map.radius,scenery:map.scenery,heroHp:rules.heroHp,bossHp:rules.health[weapon],partners:additionalHunters(hunters-1)});
        return {step:fight.step,playFrame:fight.playFrame,debugShapes:fight.debugShapes,setHitEffects:fight.setHitEffects,heroHp:rules.heroHp};
    }
    /** @type {ReturnType<typeof scene.bindAttack>|undefined} */
    let player;
    /** @type {Model | undefined} */
    let previewModel;
    /** @param {Move} move @param {string} actor @param {string} effect @param {string} finish @param {number} size */
    function bind(move,actor,effect,finish,size){
        clearDuel();
        stage('court');
        const hunter=actor==='hunter';
        const {model,weaponModel}=dressed(move.weapon,actor,finish);
        frameStage(size);
        if(size!==1&&!witness){
            const height=1.8/1.973004;
            witness=asset('../thalassa/hunter').createInstance().setScale([height,height,height])
                .setRotation([0,-1.9,0]).setRenderOptions({castsShadow:true,receivesShadow:true});
        }
        witness?.setPosition(size===1?[0,-340,0]:[2.26*size+.35,0,1.14*size]);
        const scale=(hunter||actor==='porcelain'||actor==='mukade'?3.36:1)*size;
        model.setScale([scale,scale,scale]);
        const fx=effect==='off'?null:asset(effect);
        /** @type {import('../../js/engine.js').AttackDefinition} */
        const def={weaponModel,weapon:move.weapon==='axe'?(hunter?'hookAxe':'doubleAxe'):move.weapon,clip:move.clip,initial:{hp:520,maxHp:1000}};
        if(player&&previewModel===model)player.rebind(fx,def);
        else{
            const next=scene.bindAttack(model,fx,def);
            player?.dispose();player=next;previewModel=model;
        }
        for(const view of assets.values())view.setPosition(view===model||view===fx?[0,0,0]:[0,-340,0]);
    }
    /** @param {number} seconds @param {number} clock @param {boolean} portrait @param {number} seed */
    function sample(seconds,clock,portrait,seed){
        if(portrait!==closeUp)frameStage(stageSize,portrait);
        player?.sample(seconds,clock,portrait,seed);
    }
    /** @param {number} t */
    function health(t){return player?.hitPoints(t)??0;}
    /** @param {number} t */
    function shield(t){return player?.barrier(t)??0;}
    // Keep XR assets out of the flat viewer's initial download. Controller
    // sessions reuse the map, the art library and one bounded set of HUD nodes.
    /** @type {ReturnType<typeof createHud>|undefined} */
    let xrHud;
    /** @type {Model|undefined} */
    let spare;
    /** @type {import('../../js/engine.js').SceneObject|undefined} */
    let marker;
    /** @type {Geometry|undefined} */
    let courtyard;
    const tools=['../thalassa/tether','../thalassa/pistol','../thalassa/shield'];
    async function prepareVR(){
        const data=await fetch(new URL('court-xr.json',import.meta.url));
        if(!data.ok)throw Error('Chybí kolize nádvoří.');
        courtyard=await data.json();
        await Promise.all([...tools,...gear,...colors].map(load));
        spare??=asset(tools[0]).createInstance().setPosition([0,-10000,0]);
        for(const model of [spare,...tools.map(asset)])model.setRenderOptions({castsShadow:false,receivesShadow:false});
        marker??=scene.createSphere([0,-10000,0]).setRenderOptions({castsShadow:false,receivesShadow:false});
        xrHud??=createHud(scene);
    }
    /** @param {Move[]} moves @param {Move['weapon']} weapon @param {string} actor */
    function attackKit(moves,weapon,actor){
        const kit=moves.filter(m=>m.weapon===weapon).map(m=>{
            const [damage,cooldown,range]=rules.kit[m.id];
            const palette=m.basic&&weapon!=='tachi'?(weapon==='sword'?'frost':weapon==='staff'?'gold':'ember'):m.palette;
            return {id:m.id,clip:m.clip,damage,cooldown,range,effect:asset(palette)};
        });
        /** @type {import('../../js/engine.js').DuelDefinition['weapon']} */
        const kind=weapon==='axe'?(actor==='hunter'?'hookAxe':'doubleAxe'):weapon;
        return {weapon:kind,moves:kit};
    }
    let inVR=false;
    /** @param {Move[]} moves @param {Move['weapon']} weapon @param {string} actor @param {string} finish @param {string} level */
    function enterVR(moves,weapon,actor,finish,level){
        if(!courtyard||!xrHud||!marker||!spare)throw Error('Výbava ještě není připravená.');
        const map=stage(level),hive=actor==='amber',s=4,edge=level==='court'?55:map.radius*s;
        clearDuel();player?.dispose();player=undefined;
        inVR=true;
        // Match OpenXR: FXAA plus local sword energy, no full-screen bloom per eye.
        engine.postprocessing.disable('bloom');
        witness?.setPosition([0,-340,0]);
        for(const obj of assets.values())obj.setPosition([0,-340,0]);
        const {left,right,seal,pulse}=equipment();
        left.setScale([1,1,1]);right.setScale([1,1,1]);
        frameStage(s,false,hive,true);
        const {shapes,anchors,blocks}=physicalMap(map.scenery??courtyard,s);
        const [rope,pistol,shield]=tools.map(asset);
        const {guards,nurses}=rules.brood.byHunters[1];
        const human=hive?undefined:dressed(weapon,actor,finish);
        scene.configureRim({practice:true,shapes,obstacles:[],enemies:[],swords:[left,right],marker,
            hud:[],bolts:[],beams:[],charges:[],
            duel:{warden:human?.model??asset('amber-queen'),shield,pistol,ropes:[rope,spare],pulse,
                origin:hive?[0,0,0]:[-1.6,0,-11.6],scale:s,trainingSpawn:hive?[0,0,30]:[-1.6,0,15],
                swingTargets:anchors,court:[-edge,-edge,edge,edge],loadouts:physicalLoadout,xrHud,
                tracked:human?{...attackKit(moves,weapon,actor),weaponModel:human.weaponModel,seal,
                    blocks,radius:map.radius,hp:rules.health[weapon]}:undefined,
                colony:hive?{pool:asset('amber-pool'),guards:swarm('amber-guard',guards),
                    nurses:swarm('amber-nurse',nurses),links:swarm('amber-silk',nurses),
                    hp:rules.brood.hp,nurseHeal:rules.brood.nurseHeal}:undefined}});
        scene.rimInput({start:true});
        engine.xr.player.equip('left',left).equip('right',right);
    }
    function exitVR(){
        if(!inVR)return;
        inVR=false;
        engine.postprocessing.enable('bloom',{strength:.39});
        engine.xr.player.unequip('left').unequip('right');
        scene.configureRim(null);
        for(const obj of [...extra,...assets.values()])obj.setPosition([0,-340,0]).setRotation([0,0,0]);
        if(xrHud)for(const obj of [...xrHud.bars.flat(),...xrHud.pointers.flat(),...xrHud.skills])obj.setPosition([0,-10000,0]);
        stageSize=0;frameStage(1,false,hive);
    }
    return {bind,battle,prepare,equip,prepareVR,enterVR,exitVR,sample,health,shield,hunterColors:rules.hunterColors,dispose(){clearDuel();player?.dispose();}};
}
