import {checkDread} from './dread.js';
import {capturePixels,assertChanged,assertForeground} from '../../tests/pixels.js';
/** @param {import('../../js/engine.js').Engine} engine @param {HTMLCanvasElement} canvas @param {()=>void} restart @param {import('../../js/engine.js').ModelObject} storm @param {import('../../js/engine.js').ModelObject} prisoner @param {import('../../js/engine.js').ModelObject} fire */
export async function verify(engine,canvas,restart,storm,prisoner,fire){
    const state=()=>{const s=engine.scene.rimState;if(!s?.duel)throw Error('Missing duel');return s;};
    /** @param {boolean} ok @param {string} message */
    const check=(ok,message)=>{if(!ok)throw Error(message);};
    /** @param {string} code */
    const key=(code,down=true)=>window.dispatchEvent(new KeyboardEvent(down?'keydown':'keyup',{code}));
    const frames=async(n=3)=>{for(let i=0;i<n;i++)await new Promise(requestAnimationFrame);};
    const movie=new URLSearchParams(location.search).has('motion');
    const film=document.createElement('canvas');
    film.width=648;film.height=432;
    const ctx=film.getContext('2d',{willReadFrequently:true});
    if(!ctx)throw Error('Missing canvas for guard pose check');
    const initial=await capturePixels(canvas);
    assertForeground(initial,'Ravine',60000);
    const patrol=()=>{const p=state().duel?.patrol;if(!p)throw Error('Missing patrol');return p;};
    const input=engine.scene.rimInput.bind(engine.scene);
    /** @param {number} yaw @param {number} pitch */
    function face(yaw,pitch){
        const p=state().player;input({look:[(p.yaw-yaw)/.003,(p.pitch-pitch)/.003]});
    }
    // Stable close-ups of the authored 3D meshes, without the DOM portrait.
    /** @type {{label:string,png:string}[]} */
    const evidence=[];
    Reflect.set(window,'rimVisualEvidence',evidence);
    /** @param {string} label @param {ImageData} pixels */
    function record(label,pixels){
        assertForeground(pixels,label,60000);
        const copy=document.createElement('canvas');
        copy.width=pixels.width;copy.height=pixels.height;
        copy.getContext('2d')?.putImageData(pixels,0,0);
        evidence.push({label,png:copy.toDataURL('image/png')});
    }
    if(new URLSearchParams(location.search).get('training')==='2'){
        const stills=new URLSearchParams(location.search).has('stills');
        const s=state();
        // Use a single animation frame rather than the cumulative load counters.
        await frames(2);
        const first=engine.debugStats().gltf;
        await frames(1);
        const stats=engine.debugStats().gltf;
        const draws=stats.instancedDrawCalls-first.instancedDrawCalls;
        const instances=stats.instancesDrawn-first.instancesDrawn;
        check(draws>0 && instances>8,'Shared city blocks on the GPU: '+draws+' instanced draws, '+instances+' instances');
        check(s.player.position.z===28&&s.player.position.y===5&&!s.duel?.anchor&&
            !!s.duel?.assist.every(Boolean)&&!s.duel.patrol,'Belfry start between the two towers');
        check(s.duel?.hp===1000&&s.duel.maxHp===1000,'City boss starts at 1000 HP');
        /** @type {import('../../js/engine.js').RimLoadouts} */
        const catalog=await (await fetch(new URL('loadouts.json',import.meta.url))).json();
        const active=catalog.characters[catalog.activeCharacter];
        const tuning=catalog.hooks[active.hooks];
        check(s.duel?.character===catalog.activeCharacter&&s.duel.weapon===active.weapon&&
            s.duel.shotMps===tuning.shotMps&&s.duel.returnMps===tuning.returnMps,'Selected character, weapon and chain speeds');
        check(document.getElementById('points')?.textContent==='1000 / 1000 HP','Full city boss HP display');
        key('KeyQ');key('KeyE');
        const hooks=state().duel?.hooks;
        check(!!hooks&&!!hooks[0]&&!!hooks[1]&&hooks[0][0]<-8&&hooks[1][0]>8&&
            hooks.every(h=>h&&Math.abs(h[2]-14.5)<.1),'Two real tower anchors');
        if(stills){
            for(let i=0;i<120&&state().player.position.z>26;i++)await frames(1);
            record('launch',await capturePixels(canvas));
        }
        for(let i=0;i<320&&state().player.position.z>14;i++)await frames(1);
        const pass=state();
        check(pass.player.position.y>10&&pass.player.position.z<=14&&
            !!pass.duel?.swinging&&pass.duel.speed>18,'Clear the gap at speed');
        key('KeyQ',false);key('KeyE',false);key('Space');
        check(state().duel?.returning.every(Boolean)===true,'Detached tips begin at both anchors');
        key('KeyQ');
        check(!state().duel?.hooks[0]&&!!state().duel?.returning[0],'Cannot cast before the hook comes back');
        key('KeyQ',false);
        await frames(4);
        if(stills)record('approach',await capturePixels(canvas));
        const aim=state();
        check(aim.timeScale<.35&&aim.player.stamina.value<4&&
            aim.player.position.z<pass.player.position.z,'Aim in the air with momentum');
        for(let i=0;i<80&&state().duel?.returning.some(Boolean);i++)await frames(1);
        check(!state().duel?.returning.some(Boolean),'Both detached hooks reeled in');
        key('Space',false);key('KeyQ');
        check(Math.abs((state().duel?.hooks[0]?.[2]??0)+1.52)<.02&&!state().duel?.swinging,'Transfer to boss');
        key('KeyE');
        // Wait for the brake to settle. Crossing z=1 still leaves a
        // 2.52 m gap to the armor, just outside the 2.45 m sword range.
        for(let i=0;i<360;i++){
            const flight=state();
            if(flight.player.position.z<.9&&(flight.duel?.speed??99)<=1)break;
            await frames(1);
        }
        const gap=state().player.position.z+1.52;
        check(gap>1.3&&gap<2.45,'Double catch gap '+gap.toFixed(2)+' m');
        key('KeyX');await frames();
        check(state().duel?.hp===990,'Melee after a rooftop transfer at '+gap.toFixed(2)+' m');
        for(let i=0;i<20&&document.getElementById('points')?.textContent!=='990 / 1000 HP';i++)await frames(1);
        check(document.getElementById('points')?.textContent==='990 / 1000 HP','Damaged city boss HP display');
        key('KeyQ',false);key('KeyE',false);restart();await frames();
        key('KeyE');
        for(let i=0;i<320&&state().player.position.z>12;i++)await frames(1);
        check(state().player.position.x>4&&state().player.position.z<12.5,'Single swing past the right tower');
        if(stills)record('flank',await capturePixels(canvas));
        key('KeyE',false);
        // Recover below the city slab, then aim at the eastern street facade.
        input({teleport:[9,-7.2,42]});await frames();
        check(state().duel?.falls===1&&state().player.position.z===28&&!!state().duel?.assist.every(Boolean),'Recover on the starting roof');
        restart();await frames();
        input({teleport:[32.5,0,21]});
        const dx=44.8-32.5, dz=21-17;
        face(Math.atan2(-dx,dz),Math.atan2(7.5-1.7,Math.hypot(dx,dz)));
        key('KeyE');
        const outer=state().duel?.hooks[1];
        check(!!outer&&Math.abs(outer[0]-44.8)<.2&&Math.abs(outer[1]-7.5)<.2,'Eastern house grip');
        if(stills)record('colonnade',await capturePixels(canvas));
        key('KeyE',false);
        restart();await frames();
        input({teleport:[0,9,88]});face(0,.27);
        key('KeyQ');key('KeyE');
        check(state().duel?.hooks.every(h=>h&&Math.abs(h[2]-76)<.1)===true,'Southern launch grips');
        for(let i=0;i<320&&state().player.position.z>77;i++)await frames(1);
        check(state().player.position.z<77.1&&state().player.position.y>11,'Fly beyond the original arena');
        key('KeyQ',false);key('KeyE',false);
        if(stills)record('south',await capturePixels(canvas));
        restart();await frames();
        // A fast approach rewards a hit before the chest stops the player.
        // Keep focus held during the strike so it works at low frame rates too.
        key('KeyQ');key('KeyE');
        for(let i=0;i<320&&state().player.position.z>14;i++)await frames(1);
        key('KeyQ',false);key('KeyE',false);key('Space');
        for(let i=0;i<620&&state().player.position.z>.78;i++)await frames(1);
        check(state().duel?.dive===true,'Still moving into the strike');
        key('KeyX');await frames(2);key('Space',false);
        check(state().duel?.hp===976,'Fast slash before impact');
        for(let i=0;i<32&&state().player.position.z>.1;i++)await frames(1);
        check(state().player.position.z>=-.03,'Camera clears the collar');
        restart();await frames();
        check(state().duel?.hp===1000&&state().duel?.maxHp===1000,'City boss restart restores 1000 HP');
        return engine.renderer_backend()+' • '+draws+' instanced draws, '+instances+' instances • city street, swing, transfer, time dilation, sword at '+gap.toFixed(2)+' m and recovery, aerial slash and armor clearance';
    }
    if(new URLSearchParams(location.search).get('training')==='1'){
        const opening=state();
        check(opening.duel?.awake===true&&!opening.duel.patrol&&!opening.duel.windup
            &&opening.duel.hp===100&&opening.duel.maxHp===100&&opening.player.position.z===11,'Single training boss at spawn');
        check(Math.abs((opening.duel?.anchor?.[2]??0)+1.52)<.02,'Initial aim reaches the boss');
        face(.18,.84);key('KeyQ');
        face(-.18,.84);key('KeyE');
        const hooks=state().duel?.hooks;
        check(!!hooks&&hooks.every(hit=>hit&&Math.abs(hit[2]+1.52)<.02&&hit[1]>12)
            &&!!hooks[0]&&!!hooks[1]&&hooks[1][0]-hooks[0][0]>4,'Two distinct high boss anchors');
        for(let i=0;i<80&&state().player.position.y<.4;i++)await frames(1);
        check(state().player.position.y>=.4&&state().player.position.z<11,'Climb using both chains');
        key('KeyQ',false);
        check(!state().duel?.hooks[0]&&!!state().duel?.hooks[1],'Right stays attached');
        key('KeyE',false);
        check(!!state().duel?.hooks.every(h=>!h),'Drop both chains');
        // The new start now extends to z=45. Test the fall in the open
        // gap next to its eastern edge, then fly to the outer colonnade.
        input({teleport:[9,-7.2,42]});await frames();
        check(state().duel?.falls===1&&state().player.position.z===11,'Training fall recovery');
        restart();await frames();
        // Use the same key handlers as a player. Wait for positions rather
        // than fixed frame counts, since the renderer may run at 60–120 Hz.
        key('KeyD');key('KeyQ');
        for(let i=0;i<320&&state().player.position.z>-.8;i++)await frames(1);
        const release=state().player.position;
        check(release.x>5.5&&release.y>4&&release.z<0,'Swing past the right shoulder');
        key('KeyQ',false);key('KeyD',false);
        for(let i=0;i<180&&state().player.position.z>-6;i++)await frames(1);
        check(state().player.position.z<=-6,'Momentum after letting go');
        restart();await frames();
        key('KeyQ');key('KeyE');
        for(let i=0;i<360&&state().player.position.y<10;i++)await frames(1);
        await frames(4);
        const ready=state().player.position;
        check(ready.z>-.15&&ready.z<.35&&ready.y>9.9,'Brake short of the armor');
        key('KeyX');await frames();
        check(state().duel?.hp===90,'Melee from a two-hook catch');
        key('KeyS');
        for(let i=0;i<180&&state().player.position.z<1.6;i++)await frames(1);
        check(state().player.position.z>=1.6,'Pay out while still attached');
        key('KeyS',false);key('KeyE',false);key('KeyQ',false);
        restart();await frames();
        key('Digit2');key('KeyX');await frames();
        check(state().duel?.hp===96,'Training target takes damage');
        restart();await frames();
        check(state().duel?.hp===100&&!state().duel?.patrol&&state().player.position.z===11,'Training restart');
        return engine.renderer_backend()+' • one boss, swing, release, double catch, sword, retreat, recovery, reset';
    }
    await checkDread();
    /** @param {string} label @param {import('../../js/engine.d.ts').Vector3} teleport @param {number} pitch */
    async function closeup(label,teleport,pitch){
        input({teleport});face(0,pitch);
        const pixels=await capturePixels(canvas);
        record(label,pixels);
        restart();await frames();
        return pixels;
    }
    input({teleport:[3.35,0,31]});face(-1.35,-.52);
    record('abyss',await capturePixels(canvas));
    restart();await frames();
    await closeup('court',[0,0,13],.19);
    await closeup('bridge-paving',[0,0,42],-.39);
    await closeup('seal-cold',[0,13,6],-.94);
    input({teleport:[0,0,28]});face(0,.35);
    record('damned',await capturePixels(canvas));
    // Inspect cloud movement independent of the bright foreground.
    input({teleport:[0,0,13]});face(0,1.02);
    storm.pauseAnimation().seekAnimation(0);
    const sky=await capturePixels(canvas);
    record('sky',sky);
    storm.seekAnimation(4);
    const wind=await capturePixels(canvas);
    record('wind',wind);
    const cloudPixels=assertChanged(sky,wind,'Wind over the throne',sky.width*sky.height*.045);
    input({teleport:[0,0,13]});face(.47,.80);
    prisoner.pauseAnimation().seekAnimation(0);
    const open=await capturePixels(canvas);
    record('reach',open);
    prisoner.seekAnimation(9);
    const grip=await capturePixels(canvas);
    record('grip',grip);
    const reach=assertChanged(open,grip,'Prisoner curling its fingers',open.width*open.height*.025);
    prisoner.pauseAnimation(false);
    storm.pauseAnimation(false);
    restart();await frames();
    // Inspect the entire silhouettes on the same bridge at comparable height,
    // free of the first-person weapons or the HUD. Only used by the verifier.
    engine.scene.configureRim(null);
    // Keep the fire against the dark stone and test its bright silhouette.
    // The global ash drift can change background pixels on its own.
    engine.setCameraView([2.69,2.32,41.23],[3.47,2.31,38.5]);
    // Sample the running clip across its loop boundary, without pixel
    // readback. Callback timings are diagnostics, not a headset FPS test.
    const duration=fire.info.animations[0].duration;
    fire.seekAnimation(duration-.42);
    /** @type {number[]} */
    const ticks=[];
    let changes=0,lastCell=-1;
    for(let i=0;i<61;i++){
        ticks.push(await new Promise(resolve=>requestAnimationFrame(resolve)));
        const playback=fire.info.playback;
        if(!playback?.playing||!playback.looping)throw Error('Furnace loop disabled');
        const cell=Math.floor(playback.time*36)%96;
        if(lastCell>=0&&cell!==lastCell)changes++;
        lastCell=cell;
    }
    const observed=(1000*changes/(ticks[60]-ticks[0])).toFixed(1);
    const elapsed=ticks.slice(1).map((t,i)=>t-ticks[i]).sort((a,b)=>a-b);
    const cadence=elapsed[30].toFixed(1)+'/'+elapsed[56].toFixed(1);
    // Inspect the body above the fuel, where drifting ash and the halo
    // can't account for large differences between consecutive samples.
    const deltas=[];
    let previous;
    for(const k of [94,95,96,97,98,99,100]){
        fire.pauseAnimation().seekAnimation((k+.5)/36);
        const pic=await capturePixels(canvas);
        if(previous){
            let changed=0;
            for(let y=Math.floor(pic.height*.4);y<pic.height*.8;y++)
                for(let x=Math.floor(pic.width*.4);x<pic.width*.60;x++){
                    const i=4*(y*pic.width+x);
                    if(Math.abs(previous.data[i+1]-pic.data[i+1])>48)changed++;
                }
            deltas.push(changed);
        }
        previous=pic;
    }
    check(deltas.every(n=>n>canvas.width*canvas.height*.001),
        'Repeated fire frame at 36 Hz: '+deltas.join('/'));
    const skinStart=engine.debugStats().gltf;
    // Fixed phases make close-up and side views comparable across backends.
    fire.pauseAnimation().seekAnimation(.20);
    const flame=await capturePixels(canvas);
    record('brazier',flame);
    fire.seekAnimation(.47);
    const gust=await capturePixels(canvas);
    record('gust',gust);
    let flicker=0;
    /** @param {ImageData} p @param {number} i */
    const hot=(p,i)=>p.data[i]>224&&p.data[i+1]>80&&p.data[i+2]<160;
    // An isolated spark is narrower than the sampling interval here.
    const spacing=4*Math.ceil(flame.width*.013);
    /** @param {ImageData} p @param {number} i */
    const body=(p,i)=>hot(p,i)&&hot(p,i-spacing)&&hot(p,i+spacing);
    for(let y=Math.floor(flame.height*.16);y<flame.height*.62;y++)
        for(let x=Math.floor(flame.width*.34);x<flame.width*.66;x++){
            const i=4*(y*flame.width+x);
            if(body(flame,i)!==body(gust,i))flicker++;
        }
    check(flicker>flame.width*flame.height*.001,'Stationary brazier flame: '+flicker);
    const skinEnd=engine.debugStats().gltf;
    const cpuVertices=skinEnd.cpuDeformedVertices-skinStart.cpuDeformedVertices;
    const paletteBytes=skinEnd.skinPaletteUploadBytes-skinStart.skinPaletteUploadBytes;
    fire.seekAnimation(1.13);
    record('flame-curl',await capturePixels(canvas));
    engine.setCameraView([5.47,3.54,37.23],[3.47,2.14,38.5]);
    record('flame-side',await capturePixels(canvas));
    fire.seekAnimation(.20);
    record('flame-side-low',await capturePixels(canvas));
    fire.seekAnimation(.47);
    record('flame-side-gust',await capturePixels(canvas));
    engine.setCameraView([3.2,2.2,33],[7.32,2.1,27.7]);
    const cauldron=await capturePixels(canvas);
    record('cauldron',cauldron);
    fire.seekAnimation(1.13);
    const flare=await capturePixels(canvas);
    record('cauldron-flare',flare);
    assertChanged(cauldron,flare,'Cauldron fire',cauldron.width*cauldron.height*.008);
    // At eye level the opposite cauldron silhouettes against the island wall.
    engine.setCameraView([-3.2,1.66,31.7],[-7.32,1.72,27.7]);
    record('cauldron-wall',await capturePixels(canvas));
    engine.setCameraView([10,6,-34],[14.5,2,-51]);
    const vent=await capturePixels(canvas);
    record('ravine-vent',vent);
    fire.seekAnimation(.47);
    assertChanged(vent,await capturePixels(canvas),'Ravine fire',vent.width*vent.height*.008);
    fire.pauseAnimation(false);
    const lineup=await Promise.all(['sentry','hunter','warden'].map(name=>
        engine.scene.loadModel(new URL(name+'.glb',import.meta.url))));
    for(const [label,angle] of /** @type {[string,number][]} */([['lineup',0],['side',-.93]])){
        for(const [index,model] of lineup.entries()){
            const size=index===2?.282:1;
            model.setScale([size,size,size]).setPosition([(index-1)*1.60,0,40]).setRotation([0,angle,0]);
        }
        engine.setCameraView([0,1.16,45.11],[0,1.06,40]);
        const pixels=await capturePixels(canvas);
        record(label,pixels);
    }
    const [sentry,hunter,warden]=lineup;
    warden.remove();
    const walk=sentry.info.animations[0],run=hunter.info.animations[1];
    check(walk?.name==='Walk' && walk.duration>0,'Missing Sentry Walk clip');
    check(run?.name==='Run' && run.duration>0,'Missing Hunter Run clip');
    sentry.setPosition([-.68,0,40]).setRotation([0,1.67,0]).playAnimation(0).pauseAnimation();
    hunter.setPosition([1.23,0,40]).setRotation([0,1.67,0]).playAnimation(1).pauseAnimation();
    engine.setCameraView([0,1.77,44.22],[0,1.2,40]);
    // Rust seeks clamp to the clip end, so wrap each loop before seeking.
    const frameStepMs=40,lastFrame=(movie?4000:1200)/frameStepMs;
    const walkCheck=Math.min(lastFrame,Math.max(1,Math.round(1000*walk.duration/(3*frameStepMs))));
    const runCheck=Math.min(lastFrame,Math.max(1,Math.round(1000*run.duration/(3*frameStepMs))));
    const half=film.width/2;
    /** @param {number} x */
    const profilePixels=x=>ctx.getImageData(x,0,half,film.height);
    /** @type {ImageData | undefined} */
    let firstWalk,firstRun;
    for(let i=0;i<=lastFrame;i++){
        const timeMs=i*frameStepMs;
        sentry.seekAnimation((timeMs/1000)%walk.duration);
        hunter.seekAnimation((timeMs/1000)%run.duration);
        await frames(1);
        ctx.drawImage(canvas,0,0,film.width,film.height);
        if(i===0){firstWalk=profilePixels(half);firstRun=profilePixels(0);}
        if(i===walkCheck && firstWalk)assertChanged(firstWalk,profilePixels(half),'Sentry walk in profile',500);
        if(i===runCheck && firstRun)assertChanged(firstRun,profilePixels(0),'Hunter run in profile',500);
        if(movie)evidence.push({label:'sidewalk-'+String(timeMs).padStart(4,'0'),png:film.toDataURL()});
    }
    hunter.remove();
    if(movie){
        // Inspect the grip, shoulder contact and helmet clearance from both sides.
        sentry.setPosition([0,0,40]);
        engine.setCameraView([0,1.82,42.96],[0,1.58,40]);
        for(let i=0;i<125;i++){
            const t=i/124;
            sentry.setRotation([0,2.38-3.85*t*t*(3-2*t),0]);
            sentry.seekAnimation((i*frameStepMs/1000)%walk.duration);
            await frames(1);
            ctx.drawImage(canvas,0,0,film.width,film.height);
            evidence.push({label:'shoulder-'+String(i).padStart(3,'0'),png:film.toDataURL()});
        }
    }
    sentry.remove();
    restart();await frames();
    // Approach on the bridge, then check the swing against a fixed camera.
    // Motion captures use simulation time, including the render delta clamp.
    input({teleport:[-1.2,0,40.95]});face(0,-.23);
    /** @param {string} label @param {number} duration @param {{index:number,windup:number}} [encounter] */
    async function motion(label,duration,encounter){
        if(!ctx)throw Error('Missing canvas for guard pose check');
        let elapsed=0, next=0, arrived=Infinity;
        /** @type {ImageData | undefined} */
        let ready;
        let impact=false;
        for(let i=0;i<650 && elapsed<duration;i++){
            await frames(1);
            const snapshot=/** @type {import('../../js/engine.d.ts').RimState & {simDt:number}} */(state());
            elapsed+=snapshot.simDt;
            if(encounter && arrived===Infinity){
                const guard=snapshot.duel?.patrol?.guards[encounter.index];
                if(!guard)throw Error(label+' missing guard position');
                const {x,z}=snapshot.player.position;
                if(Math.hypot(guard[0]-x,guard[2]-z)<=1.751)arrived=elapsed;
            }
            const contact=!!encounter && snapshot.health<100 && !impact;
            const primed=encounter && !ready && elapsed>=arrived+encounter.windup-.18;
            const frame=movie && elapsed>=next;
            if(!primed && !contact && !frame)continue;
            ctx.drawImage(canvas,0,0,film.width,film.height);
            if(frame){
                evidence.push({label:label+'-'+String(Math.round(1000*elapsed)).padStart(4,'0'),png:film.toDataURL()});
                next+=.05;
            }
            if(primed){ready=ctx.getImageData(0,0,film.width,film.height);record(label+'-windup',ready);}
            if(contact && ready){
                const pixels=ctx.getImageData(0,0,film.width,film.height);
                record(label+'-strike',pixels);
                assertChanged(ready,pixels,'Guard release from stationary stance',4000);
                impact=true;
                if(!movie)break;
            }
        }
        if(encounter)check(impact,label+' reaches player and attacks');
    }
    await motion('ronin-run',4.4,{index:0,windup:.76});
    if(movie){
        restart();await frames();
        input({teleport:[4,0,24.7]});face(0,-.23);
        await motion('hunter-run',3.1,{index:1,windup:.52});
    }
    restart();await frames();
    await closeup('ronin',[-1.16,0,36.16],-.06);
    await closeup('raven',[3.96,0,18.36],-.03);
    await closeup('king',[0,21,-40],.17);
    // Inspect an oblique view independently of the live guard's facing AI.
    face(0,-.04);
    const empty=await capturePixels(canvas);
    const profile=await engine.scene.loadModel(new URL('sentry.glb',import.meta.url));
    profile.setPosition([.19,0,40.5]).setRotation([0,-1.08,0]);
    const oblique=await closeup('profile',[0,0,42],-.04);
    assertChanged(empty,oblique,'3D guard in profile',40000);
    profile.remove();
    input({wake:true});
    check(!state().duel?.awake && patrol().phase==='throne' && patrol().remaining===6 && patrol().near===1,'Throne and near/far guards');
    check(patrol().focus?.hp===80 && patrol().health.filter(g=>g.hp===120).length===3,'Independent guard HP');
    const art=new Image();art.src='portraits.png';await art.decode();
    check(art.naturalWidth===3*art.naturalHeight,'Three portraits');
    input({teleport:[0,0,-5]});await frames();
    check(patrol().near>=2,'Distance LOD and clear courtyard before leap');
    restart();await frames();
    key('Digit1');key('Digit2');
    check(!!state().duel?.shield && !!state().duel?.pistol,'Equipment');
    const offhand=await capturePixels(canvas);
    record('equipment',offhand);
    assertChanged(initial,offhand,'Shield and pistol',5000);
    key('KeyZ');check(!!state().duel?.guard,'Shield raised');
    record('guard',await capturePixels(canvas));
    key('KeyZ',false);check(!state().duel?.guard,'Shield released');
    face(Math.atan2(1.2,7.2),-.075);
    key('KeyX');await frames();
    check(state().duel?.hp===100 && state().duel?.feedback==='Zásah','Pistol against sentry');
    check(patrol().focus?.hp===55 && patrol().health[1].hp===120,'Pistol reduced only focused HP');
    for(let i=0;i<20 && document.getElementById('points')?.textContent!=='55 / 80 HP';i++)await frames(1);
    check(document.getElementById('points')?.textContent==='55 / 80 HP','Focused HP display');
    restart();await frames();
    face(Math.atan2(6.4,9),.29);
    key('KeyQ');
    // Pan toward the upper right tower. The first hook must stay attached.
    face(-Math.atan2(6.4,9),.29);
    key('KeyE');await frames(8);
    const hooks=state().duel?.hooks;
    check(!!hooks?.[0]&&!!hooks[1]&&Math.abs(hooks[1][0]-hooks[0][0])>4,'Independent world anchors');
    check(!!state().duel?.hooks.every(Boolean)&&state().player.position.z<42,'Dual grappling');
    key('KeyE',false);check(!!state().duel?.hooks[0]&&!state().duel?.hooks[1],'Separate release');
    key('KeyQ',false);restart();await frames();
    key('Space');await frames();
    check(state().player.aiming&&state().timeScale<.13,'Slow aim');
    key('Space',false);await frames();
    check(state().player.jump.active&&state().player.stamina.value===3&&state().timeScale<.46,'Stamina jump');
    restart();
    // Fly off the edge from the bridge and verify the actual return path.
    engine.scene.rimInput({teleport:[5,-7.2,42]});await frames(3);
    check(state().duel?.falls===1 && state().player.position.z===42 && state().player.position.y>=-.01,'Fall recovery');
    restart();await frames();
    for(let i=6;i>0;i--){
        const [x,y,z]=patrol().guards[0];
        input({teleport:[x,y,z+1.6]});face(0,0);
        for(let j=0;j<90 && patrol().remaining===i;j++){
            key('KeyX');key('KeyZ');await frames(1);
        }
        check(patrol().remaining===i-1 && !state().duel?.awake,'Guard '+i);
    }
    check(patrol().phase==='leap' && patrol().health.every(g=>g.hp===0),'Throne exit after six zero HP guards');
    input({teleport:[0,0,18]});face(0,.27);
    if(movie){
        face(0,.47);
        await motion('leap',1.68);
        face(0,.27);
    }
    const flight=await capturePixels(canvas);
    for(let i=0;i<400 && !state().duel?.awake;i++)await frames(1);
    check(patrol().phase==='battle' && patrol().bossNear && state().kills===6,'Boss landing');
    assertChanged(flight,await capturePixels(canvas),'Boss flight',6000);
    face(0,.04);key('KeyQ');
    check(Math.abs((state().duel?.hooks[0]?.[2]??10)+1.52)<.02,'Hook on landed boss');
    key('KeyQ',false);
    key('Digit2');key('KeyX');await frames();
    check(state().duel?.hp===96,'Pistol against landed boss');
    input({teleport:[0,13,6]});face(0,-.94);
    record('seal-hot',await capturePixels(canvas));
    await closeup('king-standing',[0,21,9],.12);
    await frames(6);
    check(state().duel?.hp===100&&!state().duel?.awake&&patrol().health.every(g=>g.hp===g.maxHp),'Restart and heal');
    return engine.renderer_backend()+' • rAF median/p95 '+cadence+' ms, live fire '+observed+' Hz, 36 Hz seam changes '+deltas.join('/')+' • prisoner '+reach+' px, cloud drift '+cloudPixels+' px, flame silhouette '+flicker+' px, scene CPU deformed '+cpuVertices+' vertices, scene skin palettes '+paletteBytes+' B, skeletal walk, run, attack, throne, LOD, six guards, leap, boss collision, weapons, hooks, jump and reset • '+engine.debugStats().mainDrawCalls+' main draws';
}
