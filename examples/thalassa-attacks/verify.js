import {captureNextFrame,capturePixels,assertChanged,assertForeground} from '../../tests/pixels.js';

/** Follow consecutive hits in one live round with the spectator controls visible.
 * @param {HTMLCanvasElement} canvas @param {import('../../js/engine.d.ts').Engine} engine
 * @param {()=>import('../../js/engine.d.ts').DuelState|undefined} read */
export async function verifyMangaReplay(canvas,engine,read){
    const result=document.getElementById('result'),repeat=document.getElementById('repeat');
    const pause=document.getElementById('play');
    if(!result||!repeat||!pause)throw Error('Missing replay controls');
    const frame=()=>new Promise(resolve=>requestAnimationFrame(resolve));
    if(repeat.getAttribute('aria-pressed')!=='false')throw Error('Replay enabled without a user action');
    const deadline=performance.now()+100000;
    let previous=0,firstHp=0,wind=false,returned=false,split=false;
    const lens=document.getElementById('duelCamera');
    if(!lens||lens.getAttribute('aria-pressed')!=='true')throw Error('Missing auto camera');
    const startRound=read()?.round;
    /** @type {number[][]} */
    const contacts=[];
    while(performance.now()<deadline){
        await frame();
        const s=read();
        if(!s)throw Error('Missing live encounter');
        if(s.time<previous||s.round!==startRound||s.weakHits<contacts.length)
            throw Error('Manga restarted the fight at '+previous+'s');
        previous=s.time;
        if(s.quip&&s.wipe===1)wind=true;
        if(s.lettering&&s.weakHits>contacts.length){
            if(!s.weakHit||!wind)throw Error('Ink without approach and contact');
            contacts.push([s.time,s.heroHits,s.boss]);
            wind=false;
            if(contacts.length===1)firstHp=s.boss;
            else{
                if(!returned||s.boss>=firstHp||s.heroHits<=contacts[0][1])throw Error('Lost combat progress');
                pause.click();break;
            }
        }
        if(firstHp&&s.wipe>1&&s.wipe<2)split=true;
        if(!returned&&firstHp&&!s.wipe&&!s.nape&&!s.lettering){
            if(!split||s.slow>.001)throw Error('No normal-speed recovery from the blade');
            window.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyC'}));
            if(lens.getAttribute('aria-pressed')!=='false'||read()?.round!==startRound)throw Error('Could not toggle camera in-place');
            returned=true;
        }
    }
    if(contacts.length!==2||document.body.classList.contains('playing'))throw Error('Missing second strike in live duel');
    for(const id of ['combat','actor','weapons','boxes','duelCamera','play','repeat','swish']){
        if(!document.getElementById(id)?.getBoundingClientRect().width)throw Error('Hidden '+id);
    }
    repeat.click();
    if(repeat.getAttribute('aria-pressed')!=='true')throw Error('Manual replay not available');
    repeat.click();
    if(repeat.getAttribute('aria-pressed')!=='false')throw Error('Replay cannot be turned off');
    const image=await capturePixels(canvas);
    assertForeground(image,'Live manga replay');
    const timings=[];
    const start=engine.frameProfile();
    let last=start.frame??0;
    // Measure a stationary confirmed hit, ignoring delayed samples that
    // still belong to the approach. This pass also contains FXAA and overlays.
    if(start.enabled&&start.gpu.supported){
        for(let i=0;i<600&&timings.length<13;i++){
            await frame();
            const gpu=engine.frameProfile().gpu;
            if(!gpu.sampleFrame||gpu.sampleFrame<=last||!gpu.passesMs)continue;
            last=gpu.sampleFrame;
            const ms=gpu.passesMs['final.postprocess.overlays'];
            if(Number.isFinite(ms))timings.push(ms);
        }
    }
    result.textContent='PASS: same round, [time,hits,bossHP] '+JSON.stringify(contacts)+', original HUD, '+canvas.width+'x'+canvas.height+
        (start.enabled?' final.postprocess.overlays ms '+(timings.length?JSON.stringify(timings):'unavailable'):'');
}
/** @param {HTMLCanvasElement} canvas @param {import('../../js/engine.js').Engine} engine
 * @param {import('./scene.js').Move[]} moves @param {(i:number,at?:number)=>void} select
 * @param {(t:number)=>void} jump @param {HTMLSelectElement} actor @param {HTMLButtonElement[]} effects
 * @param {(yaw?:number)=>void} orbit
 * @param {(dt:number,live?:boolean)=>import('../../js/engine.d.ts').DuelState} tick
 * @param {(seed:number,from?:number)=>void} replaySword */
export async function verifyAttacks(canvas,engine,moves,select,jump,actor,effects,orbit,tick,replaySword){
    const result=document.getElementById('result');
    if(!result)throw Error('Missing test output');
    /** @type {{label:string,png:string}[]} */
    const proof=[];
    Reflect.set(window,'rimVisualEvidence',proof);
    /** @param {ImageData} image */
    function neutralFraction(image){
        let neutral=0;
        const p=image.data;
        for(let i=0;i<p.length;i+=4){
            if(Math.max(p[i],p[i+1],p[i+2])-Math.min(p[i],p[i+1],p[i+2])<5)neutral++;
        }
        return neutral*4/p.length;
    }
    /** @param {ImageData} image @param {string} label */
    function twoInks(image,label){
        const p=image.data;
        let white=0,other=0,first=-1;
        for(let i=0;i<p.length;i+=4){
            if(p[i]!==p[i+1]||p[i]!==p[i+2]||(p[i]!==0&&p[i]!==255)||p[i+3]!==255){
                if(!other)first=i;
                other++;
            }else if(p[i]===255)white++;
        }
        if(other)throw Error(label+' '+other+' pixels outside black/white at '+
            (first/4%image.width)+','+Math.floor(first/4/image.width)+' rgba '+p.slice(first,first+4));
        if(white<p.length/40||white>p.length*.225)throw Error('Missing ink or paper '+label);
    }
    const sheet=document.createElement('canvas'),source=document.createElement('canvas');
    const ctx=sheet.getContext('2d'),src=source.getContext('2d');
    if(!ctx||!src)throw Error('Missing capture surface');
    sheet.width=1440;sheet.height=Math.ceil(moves.length/3)*240;source.width=canvas.width;source.height=canvas.height;
    // The ink is in the physical renderer canvas. Lettering is an example
    // HUD element so it stays sharp even at low render resolution. Include
    // the actual visible SVG at its measured CSS rect in the contact proof.
    // During one continuous shot the colour opening can only widen.
    // Previously the blade's rotating wrist would ink over exposed pixels.
    /** @type {Uint8ClampedArray | undefined} */
    let earlyCut;
    const panel=async(/** @type {string} */ label, /** @type {import('../../js/engine.d.ts').DuelState} */ s)=>{
        const image=await capturePixels(canvas);
        assertForeground(image,label);
        // The entire page remains binary through the contact hold. The
        // first positive opening must expose real scene pixels at the blade.
        const printed=s.wipe>=.94&&s.wipe<=1;
        if(printed)twoInks(image,label+' scene');
        if(label==='cut-start')earlyCut=image.data;
        if(label==='split-close'||label==='nape-through'){
            if(!earlyCut)throw Error('Missing start of cut');
            const p=image.data;
            let exposed=0,recovered=0;
            for(let i=0;i<p.length;i+=4){
                if(earlyCut[i]===earlyCut[i+1]&&earlyCut[i]===earlyCut[i+2])continue;
                exposed++;
                if(p[i]===p[i+1]&&p[i]===p[i+2]&&(p[i]===0||p[i]===255))recovered++;
            }
            if(exposed<.004*p.length/4 || recovered>.03*exposed)throw Error('Cut moved over the exposed scene '+[recovered,exposed]);
            earlyCut=label==='nape-through'?undefined:p;
        }
        if(label.startsWith('split-')){
            let colour=0,ink=0,paper=0;
            const p=image.data;
            for(let i=0;i<p.length;i+=4){
                if(p[i]!==p[i+1]||p[i]!==p[i+2])colour++;
                else if(p[i]===0)ink++;
                else if(p[i]===255)paper++;
            }
            const n=p.length/4;
            if(colour<.028*n||ink<.04*n||paper<.04*n)throw Error('Missing opening '+label+' '+[colour,ink,paper,n]);
        }
        if(label==='ink-wipe'||label==='ink-left'||label==='ink-right'){
            let l=0,r=0;
            for(let i=0;i<image.data.length;i+=4){
                const x=(i/4%image.width)/image.width;
                const p=image.data;
                if(p[i]===p[i+1]&&p[i]===p[i+2]&&(p[i]===0||p[i]===255))continue;
                if(x<.10)l++;
                if(x>.92)r++;
            }
            if(l||r<image.width*image.height*.018)throw Error('Expected left-to-right wipe '+label+' '+l+' '+r);
        }
        src.putImageData(image,0,0);
        const mark=document.querySelector('#manga img:not([hidden])');
        if(mark instanceof HTMLImageElement){
            await mark.decode();
            const box=mark.getBoundingClientRect(),screen=canvas.getBoundingClientRect();
            const dx=canvas.width/screen.width,dy=canvas.height/screen.height;
            if(!box.width||box.right>screen.right+1||box.left<screen.left-1||box.bottom>screen.bottom)throw Error('Clipped lettering '+label);
            if((mark.id==='swish')!==!!s.lettering||mark.id.startsWith('retort')!==!!s.retort||
                !s.lettering&&!s.quip&&!s.retort)throw Error('Wrong comic cue '+label);
            src.save();src.globalAlpha=Number(getComputedStyle(mark).opacity);
            src.imageSmoothingEnabled=getComputedStyle(mark).imageRendering!=='pixelated';
            src.drawImage(mark,Math.round((box.left-screen.left)*dx),Math.round((box.top-screen.top)*dy),
                Math.round(box.width*dx),Math.round(box.height*dy));
            src.restore();
            if(printed)twoInks(src.getImageData(0,0,canvas.width,canvas.height),label+' with lettering');
        }else if(s.lettering||s.quip||s.retort)throw Error('Missing comic cue '+label);
        proof.push({label,png:source.toDataURL('image/png')});
    };
    // The catalog is preloaded before verification. select() and jump() sample
    // the paused skeleton synchronously, with the engine's RAF already queued.
    // Wait for the normal settling path if an equipment request is still open.
    const change=document.getElementById('change');
    const capturePose=()=>change?.hidden?captureNextFrame(canvas):capturePixels(canvas);
    for(const id of ['warden','hunter','porcelain','mukade']){
        actor.value=id;actor.dispatchEvent(new Event('change'));
        for(const [index,move] of moves.entries()){
            select(index,0);
            const rest=await capturePose();
            assertForeground(rest,id+' '+move.id);
            const hit=move.clip.strikes[0];
            for(const [stage,t] of [hit.start,hit.at+(hit.kind==='ward'||hit.kind==='heal'?.44:.125)].entries()){
                jump(t);
                const strike=await capturePose();
                assertChanged(rest,strike,id+' '+move.id,2000);
                if(stage===1&&(hit.kind==='heal'||hit.kind==='ward')){
                    const expected=hit.kind==='heal'?'840':'400';
                    if(!document.getElementById('vitals')?.textContent?.includes(expected))throw Error('Wrong spell amount '+hit.kind);
                }
                src.putImageData(strike,0,0);
                const x=(index%3)*480,y=Math.floor(index/3)*240;
                const crop=canvas.height;
                ctx.drawImage(source,canvas.width*.585-crop/2,0,crop,crop,x+stage*240,y,240,240);
                ctx.fillStyle='#ffedcd';ctx.font='13px sans-serif';ctx.fillText(move.id,x+5,y+18);
            }
        }
        proof.push({label:id,png:sheet.toDataURL('image/png')});
    }
    /** @param {string} control @param {string} value */
    function choose(control,value){
        const item=document.getElementById(control);
        if(!(item instanceof HTMLSelectElement))throw Error('Missing '+control);
        item.value=value;item.dispatchEvent(new Event('change'));
        if(item.value!==value)throw Error('Missing '+control+' option '+value);
    }
    choose('actor','mukade');
    if(document.querySelector('button[data-weapon="tachi"]')?.getAttribute('aria-pressed')!=='true')
        throw Error('Mukade must equip her one-handed tachi');
    click('#mask');
    /** @param {string} label @param {number} t */
    async function face(label,t){
        jump(t);
        const image=await capturePixels(canvas);
        assertForeground(image,label);
        src?.putImageData(image,0,0);
        proof.push({label:'mukade-'+label,png:source.toDataURL('image/png')});
        return image;
    }
    const brow=await face('eye',2.65);
    const still=await face('quiet',3.80);
    const bite=await face('mouth',4.52);
    assertChanged(brow,still,'Centipede enters eye',1800);
    assertChanged(still,bite,'Centipede emerges through mouth',1800);
    const stepper=document.getElementById('seek');
    window.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowRight'}));
    if(!(stepper instanceof HTMLInputElement)||Math.abs(stepper.valueAsNumber-4.537)>.002)
        throw Error('Portrait keyboard stepping lost its independent clock');
    click('#mask');orbit();
    click('#battle');
    let hunt=tick(0);
    for(let i=0;i<800&&!hunt.over;i++){
        hunt=tick(.1);
        if(i===33)await panel('mukade-duel',hunt);
    }
    if(!hunt.over||!hunt.hookUses||!hunt.heroHits||!hunt.bossHits||!hunt.weakHits)
        throw Error('Inactive Mukade encounter '+JSON.stringify(hunt));
    click('#solo');choose('actor','porcelain');
    const tide=moves.findIndex(m=>m.id==='tide');
    if(tide<0||moves[tide].clip.strikes.length!==2)throw Error('Missing two-part lunar spell');
    select(tide,0);orbit(0);
    const moon=await capturePixels(canvas);
    src.putImageData(moon,0,0);
    proof.push({label:'moon',png:source.toDataURL('image/png')});
    click('#mask');
    const portrait=await capturePixels(canvas);
    assertChanged(moon,portrait,'Face inspection',1800);
    src.putImageData(portrait,0,0);
    proof.push({label:'mask',png:source.toDataURL('image/png')});
    click('#mask');
    choose('staffSkin','star');
    assertChanged(moon,await capturePixels(canvas),'Independent staff skin',220);
    choose('staffSkin','auto');choose('size','50');
    const giant=await capturePixels(canvas);
    assertChanged(moon,giant,'Full height stage',1200);
    assertForeground(giant,'50x porcelain');
    src.putImageData(giant,0,0);
    proof.push({label:'colossus',png:source.toDataURL('image/png')});
    choose('size','0');orbit();
    actor.value='warden';actor.dispatchEvent(new Event('change'));
    select(0,1.66);
    const off=effects.find(b=>b.dataset.fx==='off');
    if(!off)throw Error('Missing bare animation mode');
    off.click();
    const bare=await capturePixels(canvas);
    // Bare poses expose the grip even on impact frames. Include the
    // reverse angle so a forearm cannot hide a missed hand placement.
    const blades=moves.filter(move=>move.weapon==='sword');
    const tachi=moves.filter(move=>move.weapon==='tachi');
    if(tachi.length!==8||tachi.filter(m=>!m.basic).length!==5||tachi.find(m=>m.id==='fangs')?.clip.strikes.length!==3)throw Error('Missing tachi attack or contact');
    if(blades.length!==8||moves.length!==33||moves.filter(m=>m.weapon==='staff'&&!m.basic).length!==7)throw Error('Incomplete attack catalog');
    sheet.width=6*238;sheet.height=blades.length*238;
    for(const [i,move] of blades.entries()){
        const strike=move.clip.strikes.at(-1);
        if(!strike)throw Error('Missing strike');
        select(moves.indexOf(move),0);
        const frames=[0,strike.start,(strike.start+strike.at)/2,strike.at,strike.at,strike.end];
        for(const [col,t] of frames.entries()){
            orbit(col===4?1.13:-.82);jump(t);
            const rendered=await capturePose();
            src.putImageData(rendered,0,0);
            const crop=canvas.height;
            ctx.drawImage(source,canvas.width*.585-crop/2,0,crop,crop,col*238,i*238,238,238);
        }
        ctx.fillStyle='#ffedcd';ctx.font='13px sans-serif';ctx.fillText(move.id,5,i*238+18);
    }
    proof.push({label:'grip',png:sheet.toDataURL('image/png')});
    choose('actor','mukade');
    for(const [i,move] of tachi.entries()){
        const strike=move.clip.strikes[0];
        select(moves.indexOf(move),0);
        const frames=[0,strike.start,strike.at,strike.at,strike.end,move.clip.strikes.at(-1)?.at??strike.end];
        for(const [col,t] of frames.entries()){
            orbit(col===3?1.18:-.53);jump(t);
            const rendered=await capturePose();
            src.putImageData(rendered,0,0);
            const crop=canvas.height*1.12;
            ctx.drawImage(source,canvas.width*.585-crop/2,0,crop,canvas.height,col*238,i*238,238,238);
        }
        ctx.fillStyle='#ffedcd';ctx.font='13px sans-serif';ctx.fillText(move.id,5,i*238+18);
    }
    proof.push({label:'tachi',png:sheet.toDataURL('image/png')});
    choose('actor','warden');
    orbit();select(0,1.66);
    let previous=bare;
    for(const b of effects.filter(e=>e!==off).reverse()){
        b.click();
        const active=await capturePixels(canvas);
        assertChanged(bare,active,'Visible '+b.dataset.fx,300);
        assertChanged(previous,active,'Palette '+b.dataset.fx,170);
        previous=active;
    }
    /** @param {string} selector */
    function click(selector){
        const button=document.querySelector(selector);
        if(!(button instanceof HTMLButtonElement))throw Error('No button '+selector);
        button.click();
    }
    sheet.width=1440;sheet.height=9*238;
    const frozen=document.getElementById('time')?.textContent;
    const stages=new Set();
    const dialogue=new Set();
    let beforeThrow=-1,throwHits=-1;
    let finale='';
    click('#battle');
    for(const [row,weapon] of ['sword','axe','staff','sword','axe','staff','staff','sword','axe'].entries()){
        if(row===3||row===6){actor.value=row===3?'hunter':'porcelain';actor.dispatchEvent(new Event('change'));}
        // The warden catches the hunter at 8.6 s on the staff trajectory.
        // Restore the regular seed after that fixture and the finale.
        if(row===2||row===3||row===8)replaySword(row===2?71:17);
        click('button[data-weapon="'+weapon+'"]');
        const start=tick(0),rest=await capturePixels(canvas);
        assertForeground(rest,'duel '+weapon);
        if(row===7)click('#clean');
        let hooked=false,hit=false,damaged=false,charged=false;
        let close=false,windAt=Infinity,contactTime=Infinity,contactFrames=0;
        // The last few links at a low pivot can retract in under 100 ms.
        // Sample each physics tick until the opening transfer is complete.
        for(let i=0;i<85*90;){
            // Exercise the real spectator clock through a whole close-up.
            // The body shot can already be easing out 100 ms after a hit.
            // Sample its first contact at the simulation rate, as for the tether.
            const opening=row===0&&(i<5*90||!proof.some(p=>p.label==='body-cut'));
            const steps=opening||(row===2&&i>=7*90&&i<11*90)||(row===7&&i<9*90)?1:9;
            const s=tick(steps/90,row===7);
            if(s.action==='repel')throw Error('Rear burst on '+actor.value);
            if(row===2&&!proof.some(p=>p.label==='throw-ground')){
                if(s.action==='reach'&&s.phase>.13&&beforeThrow<0){
                    beforeThrow=s.hero;throwHits=s.bossHits;
                    await panel('throw-reach',s);
                }
                if(s.action==='grab'){
                    if(s.hero!==beforeThrow||s.grappling||s.heroAction!=='caught')throw Error('Hit or tether during grab');
                    if(s.phase>.81&&!proof.some(p=>p.label==='throw-hold'))await panel('throw-hold',s);
                }
                if(s.action==='throw'){
                    if(s.hero!==beforeThrow||s.bossHits!==throwHits||s.grappling||s.heroAction!=='coast')throw Error('Damage or grapple before ground contact');
                    const label=s.phase>1.51?'throw-flight':'throw-release';
                    if(!proof.some(p=>p.label===label))await panel(label,s);
                }
                if(s.action==='ground-hit'){
                    if(s.hero!==beforeThrow-34||s.bossHits!==throwHits+1||s.hunter[1]>.22||s.grappling)throw Error('Expected one hit on floor contact');
                    await panel('throw-ground',s);
                }
            }
            if(s.lettering&&(!s.weakHit||s.boss>=start.boss||s.quip))throw Error('Premature impact lettering');
            if(row===7&&s.wipe>0&&s.wipe<1){
                const label=s.wipe>=.70?'ink-right':s.wipe>=.49?'ink-wipe':s.wipe>=.315?'ink-left':'';
                if(label&&!proof.some(p=>p.label===label))await panel(label,s);
            }
            if(row===7&&s.quip&&s.wipe===1&&s.weakHits<3){
                const label=['ink-line','ink-second','ink-third'][s.weakHits];
                if(!proof.some(p=>p.label===label)){
                    const mark=document.querySelector('#manga img:not([hidden])');
                    if(!(mark instanceof HTMLImageElement)||!mark.alt||dialogue.has(mark.alt))throw Error('Missing or repeated line '+label);
                    dialogue.add(mark.alt);
                    await panel(label,s);
                }
            }
            if(row===7&&s.weakHit&&s.slow>.998&&document.getElementById('heroMove')?.textContent?.includes('0,1×')){
                stages.add('slow');
            }
            if(row===7&&stages.has('slow')&&s.slow===0&&s.nape===0)stages.add('recovered');
            if(row===7&&s.wipe===1&&s.quip&&s.slow>.991&&!stages.has('pen-trail')){
                await panel('tip-trail',s);
                stages.add('pen-trail');
            }
            if(row===7&&s.weakHits===1&&s.lettering&&s.wipe===1){
                // 90 spectator samples/s at 0.1x. The advancing point and
                // the close edge must both be visible before colour returns.
                contactFrames++;
                if(contactFrames===6)await panel('cut-rush',s);
                if(contactFrames===11)await panel('cut-lens',s);
                if(contactFrames===14)await panel('cut-edge',s);
            }
            if(row===7&&s.wipe>=1.16&&s.wipe<1.30&&!stages.has('cut-start')){
                await panel('cut-start',s);
                stages.add('cut-start');
            }
            if(row===7 && s.wipe>=1.30 && s.wipe<1.54 && !stages.has('blade-split')){
                if(!s.weakHit||s.boss>=start.boss)throw Error('Reveal without contact');
                await panel('split-close',s);
                stages.add('blade-split');
            }
            if(row===7&&s.nape>.97&&s.span<1.6){
                if(s.weakHit)contactTime=Math.min(contactTime,s.time);
                const winding=s.charge&&s.heroAction==='dive';
                if(winding)windAt=Math.min(windAt,s.time);
                const label=s.weakHit?(s.time-contactTime>.12?'nape-through':s.time-contactTime>.046?'nape-follow':'nape-impact'):
                    winding?(s.time-windAt>.122?'nape-wind':'nape-swing'):'';
                if(label&&!proof.some(p=>p.label===label)){
                    if(label==='nape-impact'&&(!s.lettering||s.wipe!==1))throw Error('Missing printed impact');
                    await panel(label,s);
                }
            }
            if(s.cut>.94&&!proof.some(p=>p.label==='body-cut')){
                if(!s.heroHits||s.boss>=start.boss||s.slow<.9||s.span>2.1)throw Error('Missing contact close-up '+s.time);
                const frame=await capturePixels(canvas);
                assertForeground(frame,'body-cut');
                src.putImageData(frame,0,0);
                proof.push({label:'body-cut',png:source.toDataURL('image/png')});
            }
            if(row===0&&s.tugs>0&&!stages.has('inspector')){
                const has=(/** @type {string} */ kind)=>document.querySelector('#volumes .'+kind+' path')?.getAttribute('d');
                click('#boxes');click('button[data-layer="1"]');
                if(!has('body')||!has('hunter')||!has('grip'))throw Error('Missing projected contacts');
                for(const bit of [4,8,16,32])click('button[data-layer="'+bit+'"]');
                if(!has('box')||!has('weapon')||!has('pass')||!has('hit')||!document.querySelector('#probe')?.textContent?.includes('trojúhelníků'))throw Error('Missing AABB, weapon or BVH');
                if(tick(0).time!==s.time)throw Error('Inspector advanced duel');
                click('#boxes');
                if(document.querySelector('#volumes g')||!document.getElementById('probe')?.hidden)throw Error('Inspector retained geometry');
                stages.add('inspector');
            }
            if(row===0){
                stages.add(s.heroAction);
                if(s.tugging&&s.grappling&&s.speed>0)stages.add('tug');
                if(s.cables.some(([p])=>p==='back'))stages.add('return');
                if(s.cables.some(([p])=>p==='out'))stages.add('outbound');
                if(s.cables.some(([p,n,bend])=>p==='attached'&&bend>.09&&bend<n))stages.add('bend');
            }
            // Free flight after an early release can first occur in a later
            // bout, even after both the passing cut and retraction were seen.
            if(s.early&&s.arc>0&&s.arc<65&&s.heroAction==='coast'&&!proof.some(p=>p.label==='release')){
                if(s.grappling||s.speed<1||s.cables.some(([p])=>p==='attached'||p==='out'))throw Error('Invalid free flight');
                src.putImageData(await capturePixels(canvas),0,0);
                proof.push({label:'release',png:source.toDataURL('image/png')});
            }
            // A clean two-hand climb can bypass the old gap between
            // hooks. Collect real coasts and passing cuts across all bouts.
            if(row===0||!proof.some(p=>p.label==='free')||!proof.some(p=>p.label==='flyby')){
                const [current,previous]=s.grips;
                const low=(/** @type {number|null} */ id)=>id!==null&&[2,3,4,5,13,14].includes(id);
                const leg=low(current)&&s.grip===current&&s.gripAge>.18;
                const free=!s.grappling&&s.heroAction==='coast'&&s.cables.some(([p])=>p==='back');
                const high=low(previous)&&s.grip!==null&&!low(current)&&s.gripAge>.09;
                const relay=low(current)&&s.grappling&&s.cables.some(([p,n])=>p==='out'&&n>1);
                if(relay&&(!s.cables.some(([p])=>p==='attached')||!document.getElementById('heroMove')?.textContent?.includes('Přehmat')))throw Error('Missing offhand transfer');
                const label=relay?'relay':leg?'leg':free?'free':high?'climb':'';
                if(s.heroAction==='dash'&&s.speed>3&&!proof.some(p=>p.label==='dash')){
                    if(!s.grappling||s.grip!==null||!s.dashes)throw Error('Missing floor latch');
                    src.putImageData(await capturePixels(canvas),0,0);
                    proof.push({label:'dash',png:source.toDataURL('image/png')});
                }
                if(s.airHit!==null&&!proof.some(p=>p.label==='flyby')){
                    if(!s.airHits||s.boss>=start.boss||s.charge)throw Error('Invalid pass hit or charged too early');
                    src.putImageData(await capturePixels(canvas),0,0);
                    proof.push({label:'flyby',png:source.toDataURL('image/png')});
                }
                if(label&&!proof.some(p=>p.label===label)){
                    if(high&&!document.getElementById('route')?.textContent?.includes('→'))throw Error('Missing leg to upper armor route');
                    src.putImageData(await capturePixels(canvas),0,0);
                    proof.push({label,png:source.toDataURL('image/png')});
                }
            }
            charged ||= s.charge;
            if(row===0&&s.heroAction==='hook'&&s.arc>22&&!proof.some(p=>p.label==='swing')){
                src.putImageData(await capturePixels(canvas),0,0);
                proof.push({label:'swing',png:source.toDataURL('image/png')});
            }
            if(!close&&s.charge&&s.heroAction==='dive'&&s.span<5){
                close=true;
                if(row===0){
                    src.putImageData(await capturePixels(canvas),0,0);
                    proof.push({label:'blades',png:source.toDataURL('image/png')});
                    engine.postprocessing.disable('bloom');
                    engine.postprocessing.disable('fxaa');
                    const direct=await capturePixels(canvas);
                    assertForeground(direct,'direct charged strike');
                    src.putImageData(direct,0,0);
                    proof.push({label:'direct',png:source.toDataURL('image/png')});
                    engine.postprocessing.enable('fxaa');
                    engine.postprocessing.enable('bloom',{strength:.39});
                }
            }
            if(s.round!==start.round)break;
            const pic=i===0?0:!hooked&&s.grappling?1:!hit&&s.weakHit?2:!damaged&&s.bossHits>0?3:-1;
            if(pic>=0){
                const frame=await capturePixels(canvas);
                assertChanged(rest,frame,weapon+' duel phase '+pic,350);
                src.putImageData(frame,0,0);
                ctx.drawImage(source,0,0,source.width,source.height,pic*360,row*238,360,238);
            }
            if(!hit&&s.weakHit&&row===0){
                proof.push({label:'seal',png:source.toDataURL('image/png')});
                if(!s.empower)throw Error('Lost sustained buff after weak hit');
            }
            i+=steps;
            hooked ||= s.grappling;hit ||= s.boss<start.boss&&s.weakHits>0;damaged ||= s.hero<start.hero;
            if(s.empower&&charged&&hooked&&hit&&damaged&&(row!==0||proof.some(p=>p.label==='leg'))&&(row!==2||proof.some(p=>p.label==='throw-ground'))&&(row!==7||stages.has('recovered')&&s.weakHits>=3))break;
        }
        if(!hit||!damaged||!hooked||!charged||(!close&&row===0))throw Error('Inactive duel '+actor.value+' '+weapon+' '+JSON.stringify({hit,damaged,hooked,charged,close}));
        if(row===7){
            if(contactFrames<14||contactFrames>16)throw Error('Unexpected stroke length '+contactFrames);
            if(!stages.has('blade-split'))throw Error('Missing blade reveal');
            if(dialogue.size!==3)throw Error('Lost manga dialogue across strikes '+[...dialogue].join(' / '));
            // Enter the short promo at its actual URL offset. Verify the last
            // attack on the live spectator clock, then inspect the landing.
            for(const phase of ['reach','hold','release','flight','ground']){
                if(!proof.some(p=>p.label==='throw-'+phase))throw Error('Missing hand counter '+phase);
            }
            // Keep the entire first cut on the live camera. Inspect manual
            // views on a separate seek so a paused orbit cannot affect it.
            replaySword(17,3.5);
            {
                let shot=tick(0);
                for(let step=0;step<650&&shot.wipe<1.30;step++)shot=tick(1/90,true);
                if(!shot.weakHit||shot.wipe>1.54)throw Error('Missing cut to inspect');
                click('#duelCamera');
                if(document.getElementById('duelCamera')?.getAttribute('aria-pressed')!=='false')throw Error('Normal camera unavailable');
                await panel('split-wide',shot);
                click('#duelCamera');
                orbit(-2.10);
                await panel('split-reverse',shot);
                orbit();
            }
            replaySword(701,24.5);
            let end=tick(0);
            if(end.over||end.weakHits!==3||Math.abs(end.time-24.5)>.02)throw Error('Missing finale lead-in');
            for(let i=0;i<85*90&&!end.over;i++){
                end=tick(1/60,true);
                if(end.quip&&end.wipe===1&&!proof.some(p=>p.label==='finish-quip')){
                    if(document.querySelector('#manga img:not([hidden])')?.getAttribute('alt')!=='DEJ MU JEŠTĚ 10× HP!')throw Error('Wrong line after seek');
                    await panel('finish-quip',end);
                }
            }
            if(!end.over||end.round!==start.round)throw Error('No duel ending');
            const hits=end.heroHits;
            const alive=end.hero>0;
            if(!alive||!end.weakHit||end.nape<=.9)throw Error('Missing final neck strike');
            {
                if(!end.grappling||end.over>.11)throw Error('Lost the tether at fatal contact');
                // Follow the blade that actually landed the last hit
                // as the wrist turns during the finishing cut.
                for(const label of ['finish-impact','split-finish','finish-release']){
                    if(label==='split-finish'){
                        while(end.wipe<1.30 && end.over<.14)end=tick(1/90);
                        if(end.wipe<1.30||end.wipe>1.54)throw Error('Missing opening on final blade');
                    }
                    if(label==='finish-release'){
                        while(end.over<.15)end=tick(1/90);
                        if(end.grappling)throw Error('Still attached after push-off');
                    }
                    await panel(label,end);
                }
                while(end.over<.29)end=tick(1/90);
                if(!end.retort||end.lettering||end.quip||end.boss)throw Error('Missing final line after fatal strike');
                if(document.querySelector('#manga img:not([hidden])')?.getAttribute('alt')!=='EHM… POZDĚ.')throw Error('Wrong reply to fatal strike');
                await panel('finish-line',end);
            }
            for(let i=0;i<18;i++)end=tick(.1);
            if(end.heroHits!==hits||end.slow||end.wipe||end.quip||end.lettering||end.retort||document.querySelector('#manga img:not([hidden])')||alive&&end.hunter[1]>.22)throw Error('Unfinished landing '+JSON.stringify(end));
            const frame=await capturePixels(canvas);
            assertForeground(frame,'ending');
            src.putImageData(frame,0,0);
            proof.push({label:'ending',png:source.toDataURL('image/png')});
            click('#clean');
            finale='porcelain '+end.time.toFixed(2)+'s, HP '+end.hero+'/'+end.boss+', '+end.weakHits+' nape hits in '+hits+' hits';
        }
    }
    for(const phase of ['inspector','outbound','tug','winch','hook','bend','coast','second','transfer','dive','return','slow','recovered']){
        if(!stages.has(phase))throw Error('Missing cable phase '+phase+' in '+[...stages].join(', '));
    }
    for(const label of ['swing','blades','direct','seal','leg','relay','free','climb','flyby','dash','release','ink-left','ink-wipe','ink-right','ink-line','nape-swing','nape-wind','nape-impact','nape-through','body-cut','ending']){
        if(!proof.some(p=>p.label===label))throw Error('Missing duel evidence '+label);
    }
    proof.push({label:'duel',png:sheet.toDataURL('image/png')});
    // The porcelain greatsword catches the airborne hunter on this trajectory.
    // Check pixels during the hit and after recovery, not just a state flag.
    replaySword(88);
    let impactAt=Infinity,restoredColor=false;
    for(let i=0;i<320;i++){
        const s=tick(1/60,true);
        if(!s.bossHits){
            if(s.hurt>0)throw Error('Incoming panel appeared before damage');
            continue;
        }
        if(s.time<impactAt){
            impactAt=s.time;
            if(s.hero!==110||s.hurt<.98||s.hunter[1]<2)throw Error('Missing airborne counter');
        }
        const age=s.time-impactAt;
        const label=age>.47?'hurt-recovery':age>.12?'hurt-guard':age>.043?'hurt-air':'hurt-impact';
        if(proof.some(p=>p.label===label))continue;
        const frame=await capturePixels(canvas);
        assertForeground(frame,label);
        const mono=neutralFraction(frame);
        if(label==='hurt-recovery'){
            if(s.hurt!==0||mono>.55)throw Error('Lingering ink after recovery');
            restoredColor=true;
        }else if(mono<.70)throw Error('Missing incoming ink '+mono);
        src.putImageData(frame,0,0);
        proof.push({label,png:source.toDataURL('image/png')});
        if(restoredColor)break;
    }
    if(!restoredColor)throw Error('No airborne counter recovery');
    // Toggle the running effect at contact. Clearing a panel must leave the
    // combat clock, current HP and cable simulation intact.
    replaySword(17,3.5);
    let insert=tick(0);
    for(let i=0;i<650&&insert.wipe<.8;i++)insert=tick(1/90,true);
    if(insert.wipe<.8)throw Error('Missing opening for effect switch');
    click('#hunterFx');
    const plain=tick(0);
    if(plain.time!==insert.time||plain.round!==insert.round||plain.boss!==insert.boss||
        plain.slow||plain.wipe||plain.nape||plain.lettering||plain.quip)throw Error('Hunter FX did not clear in place');
    replaySword(88);
    let incoming=tick(0);
    for(let i=0;i<320&&!incoming.bossHits;i++)incoming=tick(1/60,true);
    if(!incoming.hurt||!incoming.slow)throw Error('Disabling hunter FX suppressed boss hit');
    click('#bossFx');
    const clear=tick(0);
    if(clear.time!==incoming.time||clear.hero!==incoming.hero||clear.slow||clear.hurt)throw Error('Boss FX did not clear in place');
    click('#hunterFx');
    replaySword(17);
    click('#extreme');
    let duo=tick(0);
    if(duo.team?.length!==2||duo.boss!==1950||duo.bossMax!==1950||duo.team.some(h=>h.hp!==148)||
        document.getElementById('teamVitals')?.hidden)throw Error('Missing 2v1 HUD or incorrect boss HP');
    let seen=0,duoClose=false;
    for(let i=0;i<3600&&!duo.over;i++){
        duo=tick(.05,true);
        const team=duo.team;
        if(!team||team.length!==2||duo.bossTarget==null)throw Error('Lost second hunter');
        seen|=1<<duo.bossTarget;
        if(duo.hurt||duo.focusHunter!==0&&(duo.slow||duo.wipe||duo.nape||duo.cut))throw Error('Unexpected team hit insert');
        if(duo.nape>.89&&duo.slow>.65&&duo.focusHunter===0)duoClose=true;
        const label=duo.time>=1.12&&duo.time<1.22?'duo':duo.time>=2.04&&duo.time<2.17?'duo-climb':'';
        if(label&&!proof.some(p=>p.label===label))await panel(label,duo);
    }
    if(!duo.over||duo.boss>0||seen!==3||!duoClose||!duo.team||duo.team.some(h=>!h.hits||!h.hookUses)||
        duo.team[0].hits+duo.team[1].hits!==duo.heroHits)throw Error('Incomplete 2v1 '+JSON.stringify(duo));
    click('#hunterFx');
    click('#squad');
    let squad=tick(0);
    if(squad.team?.length!==4||squad.boss!==3900||squad.bossMax!==3900||
        document.querySelectorAll('#teamVitals>div:not([hidden])').length!==4||
        new Set(squad.team.map(h=>JSON.stringify(h.position))).size!==4)throw Error('Invalid 4v1 spawn or meters');
    // Inspect each scarf before the squad moves. Numbers and meters use the same palette.
    const pinColors=new Set();
    for(const [i,{position:[x,y,z]}] of squad.team.entries()){
        const pin=document.getElementById('pin'+i),bar=document.querySelector('#teamHp'+i+' i');
        if(!pin||!bar)throw Error('Missing squad HUD '+i);
        const color=getComputedStyle(pin).color;
        if(!getComputedStyle(bar).backgroundImage.includes(color))throw Error('Meter mismatch '+i);
        pinColors.add(color);
        const a=(i<2?Math.PI:Math.atan2(-.4-x,-2.9-z))-.27;
        const dx=Math.sin(a)*.67,dz=Math.cos(a)*.67;
        engine.setFixedCamera([x+dx,y+.236,z+dz],[-dx,-.044,-dz],[0,1,0],.67,canvas.width/canvas.height);
        const {width:w,height:h,data}=await capturePixels(canvas);
        const sum=[0,0,0];
        for(let v=Math.floor(h*.27);v<h*.35;v++)for(let u=Math.floor(w/2-h*.05);u<w/2+h*.05;u++){
            for(let c=0;c<3;c++)sum[c]+=data[(v*w+u)*4+c];
        }
        const [r,g,b]=sum;
        if(![Math.min(g,b)>1.4*r,r>g&&g>1.4*b,Math.min(r,b)>1.3*g,g>1.3*Math.max(r,b)][i])
            throw Error('Wrong scarf pigment for hunter '+(i+1)+' '+sum);
    }
    if(pinColors.size!==4)throw Error('Duplicate hunter markers');
    let targets=0;
    for(let i=0;i<1250&&!squad.over;i++){
        squad=tick(.1,true);
        if(squad.slow||squad.nape||squad.cut||squad.wipe||squad.hurt||squad.quip||squad.retort||
            squad.lettering||squad.bossTarget==null||squad.team?.length!==4)throw Error('Bad 4v1 state with both effects off');
        targets|=1<<squad.bossTarget;
        if(i===14)await panel('squad',squad);
    }
    if(!squad.over||!squad.team||squad.team.some(h=>!h.hits||!h.hookUses)||targets!==15||
        squad.team.reduce((n,h)=>n+h.hits,0)!==squad.heroHits)throw Error('Incomplete 4v1 '+targets+' '+JSON.stringify(squad));
    click('#single');
    const solo=tick(0);
    if(solo.team||solo.boss!==650||solo.bossMax!==650||!document.getElementById('teamVitals')?.hidden)throw Error('Partners or scaled HP retained in 1v1');
    // Switch the real maps in the same live duel. An attachment is counted
    // only after the projectile has reached a valid point on solid scenery.
    const map=document.getElementById('map'),oldUrl=location.href;
    if(!(map instanceof HTMLSelectElement)||!map.onchange)throw Error('Missing arena selector');
    choose('actor','mukade');
    replaySword(17);
    click('button[data-weapon="tachi"]');
    let lastArena=await capturePixels(canvas);
    for(const level of ['city','cathedral','court']){
        // A second selection during a cold load must win without publishing
        // the unfinished arena or resetting the previous encounter twice.
        if(level==='city')click('button[data-weapon="sword"]');
        map.value=level;
        const loading=map.onchange(new Event('change'));
        if(level==='city')click('button[data-weapon="tachi"]');
        await loading;
        if(document.querySelector('button[data-weapon="tachi"]')?.getAttribute('aria-pressed')!=='true')
            throw Error('Map completion replaced a more recent weapon selection');
        if(map.disabled||map.value!==level||new URL(location.href).searchParams.get('map')!==level)
            throw Error('Arena switch failed '+level);
        let round=tick(0);
        if(round.destroyedBlocks!==0||round.buildingHooks||round.team||round.time!==0)throw Error('Retained lobby state '+level);
        const first=await capturePixels(canvas);
        assertForeground(first,level);
        assertChanged(lastArena,first,level+' scenery',4000);
        lastArena=first;
        for(let i=0;i<60&&!round.buildingHooks;i++)round=tick(.1,true);
        if((round.buildingHooks>0)!==(level!=='court'))throw Error('Unexpected scenery hooks '+level);
        if(level==='cathedral'){
            if(!actor.onchange)throw Error('Missing actor selector');
            actor.value='amber';
            await actor.onchange(new Event('change'));
            let raid=tick(0);
            if(raid.colony?.nurses!==7||raid.colony.guards!==12||raid.bossMax!==1000||
                document.getElementById('brood')?.hidden)throw Error('Missing colony');
            const nest=await capturePixels(canvas);
            assertForeground(nest,'Jantarová matka');
            assertChanged(first,nest,'Colony in cathedral',4000);
            // Force a real render while a fallen worker shares its mesh with living ants.
            let firstDeath=Infinity,renderedDecay=false,cast=false,healed=false,cooling=false;
            if(raid.colony.casting||raid.colony.nextReady)throw Error('Healing at full health');
            for(let i=0;i<260&&raid.colony?.nurses;i++){
                raid=tick(.1,true);
                if(raid.colony){
                    if(!cast&&raid.colony.casting){
                        cast=true;
                        assertForeground(await capturePixels(canvas),'Active nurse channel');
                    }
                    healed ||= raid.colony.recentHeal>0 && document.getElementById('sapRate')?.textContent?.includes('+')===true;
                    cooling ||= raid.colony.nextReady>0;
                }
                if(raid.colony&&raid.colony.guards+raid.colony.nurses<19)
                    firstDeath=Math.min(firstDeath,raid.time);
                if(!renderedDecay&&raid.time>=firstDeath+1.25){
                    assertForeground(await capturePixels(canvas),'Worker dissolve');
                    renderedDecay=true;
                }
            }
            if(!renderedDecay)throw Error('Missed worker dissolve window');
            if(!cast||!healed||!cooling)throw Error('Missing nurse skill, healing HUD or cooldown');
            if(!raid.colony||!raid.colony.healed||raid.colony.nurses||raid.colony.rate||
                raid.colony.guards===12||!raid.bossHits||!raid.hookUses)
                throw Error('Colony combat failed '+JSON.stringify(raid));
            for(let i=0;i<130&&!raid.colony?.topHits;i++)raid=tick(.1,true);
            if(!raid.colony?.vaults||!raid.colony.topHits)throw Error('No sword strike from a landed hunter');
            // Shrink and regrow the same instance pool. Hidden reserves must
            // never come back as attackers or active healing links.
            for(const [button,size,mult,guards,nurses] of /** @type {const} */ ([
                ['#squad',4,6,18,9],['#extreme',2,3,15,8],['#squad',4,6,18,9],['#single',1,1,12,7]
            ])){
                click(button);
                const team=tick(0), brood=team.colony;
                if((team.team?.length??1)!==size||team.boss!==1000*mult||team.bossMax!==team.boss||
                    brood?.nurses!==nurses||brood.guards!==guards||brood.casting||brood.nextReady||brood.healed||
                    brood.guardMaxHp!==14*mult||brood.nurseMaxHp!==18*mult||
                    document.getElementById('guardCount')?.textContent!==String(guards)||
                    document.getElementById('nurseCount')?.textContent!==String(nurses)||
                    document.getElementById('guardMaxHp')?.textContent!==String(brood.guardMaxHp)||
                    document.getElementById('nurseMaxHp')?.textContent!==String(brood.nurseMaxHp))
                    throw Error('Wrong colony roster, health or stale healing after switching to '+size+' hunters');
            }
        }
        if(level==='court'&&(round.colony||actor.value!=='mukade'||!document.getElementById('brood')?.hidden))
            throw Error('Colony leaked into the next arena');
        if(level==='city'){
            for(let i=0;i<240&&!round.destroyedBlocks;i++)round=tick(.1);
            if(!round.destroyedBlocks)throw Error('No contact with destructible city masonry');
        }
    }
    history.replaceState(null,'',oldUrl);
    click('#bossFx');click('#hunterFx');
    click('#chains');
    for(let i=0;i<90;i++)if(tick(.1).hookUses)throw Error('Hooks enabled after disabling');
    click('#solo');
    if(frozen!==document.getElementById('time')?.textContent||document.body.classList.contains('playing'))throw Error('Did not restore paused clip');
    // Compare the same paused blade pose across skins, including the two
    // characters with a signature default weapon.
    click('button[data-weapon="sword"]');
    click('#moves button:not([hidden])');
    jump(.71);
    const pinned=document.getElementById('phase')?.textContent;
    for(const id of ['hunter','porcelain','mukade','warden']){
        choose('actor',id);
        if(document.getElementById('phase')?.textContent!==pinned||
            document.querySelector('button[data-weapon="sword"]')?.getAttribute('aria-pressed')!=='true'||
            Math.abs(stepper.valueAsNumber-.71)>.001||document.body.classList.contains('playing'))
            throw Error('Skin switch lost selected attack or time on '+id);
        assertForeground(await capturePixels(canvas),'Shared sword pose '+id);
    }
    actor.value='warden';actor.dispatchEvent(new Event('change'));select(0,1.66);
    const restored=await capturePixels(canvas);
    if(document.body.classList.contains('duelling')||!document.getElementById('combat')?.hidden)throw Error('Duel HUD retained in clip mode');
    assertForeground(restored,'Solo after duel');
    result.textContent='PASS: '+engine.renderer_backend()+' • 4 fighters, '+moves.length+' clips, 5 palettes, 10 AI duels, 3 arenas, Mukade portrait, 2v1, 4v1, hit toggles, floor dash, moving cuts, arm pull, wrapped chains, release, legs, AABB/BVH inspector, damage, solo restore, heal and barrier • '+finale;
}
