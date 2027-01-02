/** @typedef {import('../../js/engine.js').Scene} Scene */
/** @typedef {import('../../js/engine.js').Vector3} V3 */
/** @typedef {import('../../js/engine.js').TrackedHud} TrackedHud */
/** @typedef {NonNullable<import('../../js/engine.js').DuelDefinition['scenery']>} Geometry */

// Pool once per page. Rust poses these meshes once per tracked frame for both eyes.
/** @param {Scene} scene @returns {TrackedHud} */
export function createHud(scene){
    const corners=[[-.5,-.5,-.5],[.5,-.5,-.5],[.5,.5,-.5],[-.5,.5,-.5],
        [-.5,-.5,.5],[.5,-.5,.5],[.5,.5,.5],[-.5,.5,.5]];
    const positions=corners.flat();
    const indices=[0,2,1,0,3,2,4,5,6,4,6,7,0,1,5,0,5,4,3,7,6,3,6,2,0,4,7,0,7,3,1,2,6,1,6,5];
    /** @param {import('../../js/engine.js').SceneObject} object */
    const configure=(object,power=1)=>object.setPosition([0,-10000,0])
        .setEmission(power).setRenderOptions({castsShadow:false,receivesShadow:false});
    /** @param {V3} color */
    const mesh=(color,power=1)=>configure(scene.createMesh({positions,indices,color}),power);
    const track=()=>mesh([.014,.018,.024],0);

    // Match the native sights. Tints stay below the baked glow threshold.
    const colors=[[0,.24,.012],[.24,.10,0],[.24,.001,.002]];
    const beam=scene.createMeshVariants({indices,positions:corners.flatMap(([x,y,z])=>{
        const width=z<0?.06:1;
        return [x*width,y*width,z+.5];
    }),variants:colors.map(color=>Array.from({length:indices.length/3},()=>color).flat())});
    const sectors=16;
    const dotPositions=[0,0,0,0,0,-.09];
    const dotIndices=[];
    for(let i=0;i<sectors;i++){
        const angle=2*Math.PI*i/sectors;
        const x=Math.cos(angle),y=Math.sin(angle);
        dotPositions.push(.75*x,.75*y,0,x,y,0);
        const a=2+2*i,b=2+2*((i+1)%sectors);
        dotIndices.push(0,a,b,a,a+1,b+1,a,b+1,b,1,b+1,a+1);
    }
    const dots=scene.createMeshVariants({positions:dotPositions,indices:dotIndices,
        variants:colors.map(color=>Array.from({length:sectors},()=>[...color,0,0,0,0,0,0,0,0,0]).flat())});
    /** @returns {TrackedHud['pointers'][number]} */
    const pointer=()=>[
        configure(beam.createInstance(0)),configure(dots.createInstance(0)),
        configure(beam.createInstance(1)),configure(dots.createInstance(1)),
        configure(beam.createInstance(2)),configure(dots.createInstance(2)),
    ];
    const pointers=[pointer(),pointer()];
    beam.remove();
    dots.remove();
    return {bars:[[track(),mesh([1,.49,.09])],[track(),mesh([.08,.83,.94])]],
        pointers,skills:[mesh([.4,.7,1],2),mesh([1,.27,.03],2)]};
}

/** @param {V3} v @param {number} s @returns {V3} */
export const scaled=([x,y,z],s)=>[x*s,y*s,z*s];

/** Convert the authored scenery to the same metre scale as the standalone arena.
 * @param {Geometry} map @param {number} s @returns {Geometry} */
export function physicalMap(map,s){
    return {
        shapes:map.shapes.map(({bounds:b,planes})=>({
            bounds:{minX:b.minX*s,maxX:b.maxX*s,minY:b.minY*s,maxY:b.maxY*s,minZ:b.minZ*s,maxZ:b.maxZ*s},
            planes:planes.map(p=>({...p,d:p.d*s}))
        })),
        anchors:map.anchors.slice(0,16).map(p=>scaled(p,s)),
        blocks:map.blocks?.map(b=>({...b,at:scaled(b.at,s)}))
    };
}

/** Detect the immersive device before allocating the permanent canvas context. */
export async function hasHeadset(){
    const xr=Reflect.get(navigator,'xr');
    if(!isSecureContext||!xr)return false;
    try{return !!await xr.isSessionSupported('immersive-vr');}catch{return false;}
}

/** @param {import('../../js/engine.js').Engine} engine
 * @param {{headset:boolean,prepare:()=>Promise<void>,hasScene:()=>boolean,
 * take:()=>void,restore:()=>void,link:()=>URL}} actions */
export async function installVR(engine,actions){
    const button=/** @type {HTMLButtonElement} */(document.getElementById('enter-vr'));
    const dialog=/** @type {HTMLDialogElement} */(document.getElementById('vr-info'));
    const title=/** @type {HTMLElement} */(dialog.querySelector('h2'));
    const text=/** @type {HTMLElement} */(dialog.querySelector('p'));
    const copy=/** @type {HTMLButtonElement} */(dialog.querySelector('#vr-copy'));
    const path=/** @type {HTMLInputElement} */(dialog.querySelector('input'));
    const fallback=/** @type {HTMLAnchorElement} */(dialog.querySelector('a'));
    const retry=/** @type {HTMLButtonElement} */(dialog.querySelector('#vr-retry'));
    const xr=engine.xr;
    let active=false,taken=false,enabled=false,loadingError=false;
    /** @param {string} heading @param {string} message */
    function explain(heading,message,webgl=false){
        const url=actions.link();
        title.textContent=heading;text.textContent=message;
        copy.textContent='Kopírovat odkaz';path.value=url.href;
        url.searchParams.set('backend','webgl');
        fallback.href=url.href;
        fallback.hidden=!webgl;
        retry.hidden=!loadingError;
        if(!dialog.open)dialog.showModal();
    }
    copy.onclick=async()=>{
        try{await navigator.clipboard.writeText(path.value);copy.textContent='Odkaz zkopírován';}
        catch{path.focus();path.select();copy.textContent='Označeno ke kopírování';}
    };
    dialog.onclick=e=>{if(e.target===dialog)dialog.close();};
    function restore(){
        if(!active)return;
        active=false;button.disabled=false;
        document.body.classList.remove('in-vr');
        if(taken){taken=false;actions.restore();}
    }
    xr.addEventListener('end',()=>{
        restore();
        if(xr.lastError)explain('VR se přerušilo',String(xr.lastError),engine.renderer_backend()!=='Gl');
    });
    const label=/** @type {HTMLElement} */(button.querySelector('span'));
    async function prepare(){
        button.disabled=true;label.textContent='Načítám VR…';
        try{
            if(actions.headset&&await xr.isSupported()){
                await actions.prepare();
                enabled=true;
            }
        }catch{loadingError=true;}
        finally{button.disabled=false;label.textContent='Hrát ve VR';}
    }
    retry.onclick=()=>{dialog.close();loadingError=false;void prepare();};
    button.onclick=async()=>{
        if(button.disabled||active||xr.isPresenting)return;
        if(loadingError){explain('Výbava se nenačetla','Zkontroluj připojení a zkus znovu načíst meče a háky.');return;}
        if(!enabled){
            if(actions.headset&&engine.renderer_backend()!=='Gl'){
                explain('Přepni na WebGL','Prohlížeč pro tuto VR relaci potřebuje WebGL. Výběr bosse a mapy zůstane stejný.',true);
            }else{
                explain('Hraj v brýlích','Otevři tento odkaz v Meta Quest Browseru a klepni na „Hrát ve VR“. Převezmeš jednoho lovce se dvěma meči. Bočními tlačítky držíš háky.');
            }
            return;
        }
        if(!actions.hasScene()){explain('Aréna se načítá','Počkej na dokončení změny mapy nebo výbavy a zkus to znovu.');return;}
        button.disabled=true;active=true;document.body.classList.add('in-vr');
        try{
            // No asynchronous work before requestSession: preserve the click.
            await xr.enter({resolutionScale:.75,targetFrameRate:72,fixedFoveation:1,depthFar:900});
            // Only retire the AI duel once permission and XR layers are ready.
            // This continuation runs before the first immersive animation frame.
            if(!active||!xr.isPresenting)return;
            if(!actions.hasScene())throw Error('Počkej na dokončení změny arény.');
            taken=true;
            actions.take();
        }catch(error){
            if(xr.isPresenting)await xr.exit().catch(()=>{});
            restore();
            const denied=error instanceof Error&&['NotAllowedError','SecurityError','AbortError'].includes(error.name);
            explain('Vstup do VR se nezdařil',denied?'Povol prohlížeči přístup k VR a zkus to znovu.':String(error),!denied&&engine.renderer_backend()!=='Gl');
        }
    };
    await prepare();
}
