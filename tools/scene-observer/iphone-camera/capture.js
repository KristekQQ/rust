const ui=id=>document.getElementById(id);
const video=document.querySelector('video'),canvas=document.querySelector('canvas'),status=ui('status');
const ctx=canvas.getContext('2d');
const raw=document.createElement('canvas'),rawCtx=raw.getContext('2d');
const mask=document.createElement('canvas'),maskCtx=mask.getContext('2d');
const alpha=document.createElement('canvas'),alphaCtx=alpha.getContext('2d');
const resumeKey='iphoneCaptureActive';
const maxFrameAgeMs=300;
const maxStartupFrameAgeMs=2950;
let active,segmentation,processing,modelWork,stopRequest;

function report(message){
    status.textContent=message;
    document.title=`iPhone · ${message}`;
}
function remember(value){
    try{if(value)sessionStorage.setItem(resumeKey,'1');else sessionStorage.removeItem(resumeKey);}catch{}
}
function shouldResume(){
    try{return sessionStorage.getItem(resumeKey)==='1';}catch{return false;}
}
function blob(surface,type,quality){
    return new Promise((resolve,reject)=>surface.toBlob(image=>image?resolve(image):reject(Error('Snímek se nepodařilo zakódovat.')),type,quality));
}
function configureSurfaces(){
    const scale=Math.min(1,768/Math.max(video.videoWidth,video.videoHeight));
    canvas.width=raw.width=Math.round(video.videoWidth*scale);
    canvas.height=raw.height=Math.round(video.videoHeight*scale);
    alpha.width=mask.width=Math.floor(canvas.width/2);
    alpha.height=mask.height=Math.floor(canvas.height/2);
    if(typeof roomMatte!=='undefined')roomMatte?.reset();
}
// Map the camera callback's monotonic clock to the station. Prefer the
// shortest round trip so a delayed response cannot move the scene clock.
async function sampleClock(session){
    for(let i=0;i<4 && active===session;i++){
        try{
            const sent=performance.now();
            const response=await fetch('/api/clock',{cache:'no-store',signal:AbortSignal.any([session.abort.signal,AbortSignal.timeout(1500)])});
            if(!response.ok)break;
            const server=Number(await response.text()),now=performance.now();
            const rtt=now-sent;
            if(!Number.isFinite(server)||rtt>160)continue;
            const sample={offset:server-(sent+now)/2,at:now,rtt};
            if(!session.clock||now-session.clock.at>30000||rtt<session.clock.rtt)session.clock=sample;
        }catch{break;}
    }
    if(active===session)session.clockTimer=setTimeout(()=>sampleClock(session),12000);
}
function noteAck(session,frame){
    const now=performance.now();
    session.acks++;
    if(session.ackAt===undefined){session.ackAt=now;session.windowStartCount=session.acks;}
    const elapsed=now-session.ackAt;
    if(session.acks===1||elapsed>=1000){
        const rate=elapsed>0?` · ${((session.acks-session.windowStartCount)*1000/elapsed).toFixed(1)} FPS`:'';
        report(`Počítač potvrzuje snímky · ${session.acks}${rate} · ${frame.width} × ${frame.height}`);
        session.ackAt=now;
        session.windowStartCount=session.acks;
    }
}
function frameAgeLimit(session){return session.acks>0?maxFrameAgeMs:maxStartupFrameAgeMs;}
async function upload(session,frame){
    session.uploading++;
    if(!session.acks)report('První snímek odesílám · čekám na potvrzení počítače…');
    const controller=new AbortController();
    const cancel=()=>controller.abort();
    session.abort.signal.addEventListener('abort',cancel,{once:true});
    const deadline=setTimeout(cancel,4000);
    try{
        const header=new DataView(new ArrayBuffer(32));
        header.setUint32(0,frame.jpeg.size);
        header.setUint32(4,Math.max(0,Math.round(performance.now()-frame.capturedAt)));
        const clock=session.clock;
        const synced=clock&&performance.now()-clock.at<45000;
        header.setFloat64(8,synced?frame.capturedAt+clock.offset:0);
        header.setUint32(16,frame.id);
        header.setUint16(20,synced?Math.ceil(clock.rtt/2):65535);
        header.setUint16(22,Math.min(65535,Math.round(frame.modelMs)));
        header.setFloat64(24,session.started);
        const headers={'Content-Type':'application/octet-stream'};
        if(frame.full)headers['X-Full-View']='1';
        const reply=await fetch('/api/matte',{
            method:'POST',headers,
            body:new Blob([header.buffer,frame.jpeg,frame.png]),signal:controller.signal,
        });
        if(active!==session)return;
        if(reply.status===401||reply.status===410){
            stop();
            report('Platnost spárování vypršela. Otevři stránku kamery znovu.');
            return;
        }
        if(!reply.ok)throw Error(`Přenos ${reply.status}`);
        if(frame.id>(session.lastDemandId??0)){
            session.lastDemandId=frame.id;
            session.fullUntil=reply.headers.get('X-Need-View')==='1'?performance.now()+800:0;
        }
        if(reply.status===204)noteAck(session,frame);
    }catch(error){
        if(active===session){
            session.retryAt=performance.now()+500;
            report(`Přenos kamery se přerušil · ${error.message}`);
        }
    }finally{
        clearTimeout(deadline);
        session.abort.signal.removeEventListener('abort',cancel);
        session.uploading--;
        pump(session);
    }
}
async function encode(session,frame){
    session.encoding=true;
    try{
        // toBlob snapshots both staging surfaces before another camera frame can replace them.
        const [jpeg,png]=await Promise.all([blob(raw,'image/jpeg',.72),blob(alpha,'image/png')]);
        if(active===session)session.encoded={...frame,jpeg,png};
    }catch(error){if(active===session)report(error.message);}
    finally{session.encoding=false;pump(session);}
}
function pump(session){
    const now=performance.now();
    if(active!==session||now<session.retryAt)return;
    const ageLimit=frameAgeLimit(session);
    if(session.encoded&&now-session.encoded.capturedAt>ageLimit)session.encoded=null;
    if(session.uploading<2&&session.encoded){
        const frame=session.encoded;
        session.encoded=null;
        void upload(session,frame);
    }
    if(!session.encoding&&!session.encoded&&session.staged){
        const frame=session.staged;
        session.staged=null;
        if(now-frame.capturedAt<=ageLimit)void encode(session,frame);
    }
}
function present(result){
    if(!processing||processing.session!==active)return;
    const {session,capturedAt}=processing;
    maskCtx.globalCompositeOperation='copy';
    maskCtx.drawImage(result.segmentationMask,0,0,mask.width,mask.height);
    maskCtx.globalCompositeOperation='lighter';
    maskCtx.globalAlpha=.5;
    maskCtx.drawImage(result.segmentationMask,0,0,mask.width,mask.height);
    maskCtx.globalAlpha=1;
    const matte=typeof roomMatte!=='undefined'?(roomMatte?.apply(result.image,mask,capturedAt)??mask):mask;
    ctx.globalCompositeOperation='copy';
    ctx.drawImage(matte,0,0,canvas.width,canvas.height);
    ctx.globalCompositeOperation='source-in';
    ctx.drawImage(result.image,0,0,canvas.width,canvas.height);
    if(performance.now()-capturedAt>frameAgeLimit(session))return;
    const full=performance.now()<session.fullUntil;
    rawCtx.globalCompositeOperation='copy';
    if(full){
        rawCtx.drawImage(result.image,0,0,raw.width,raw.height);
    }else{
        // Flatten onto black on the phone. Keep edge colours for the separate
        // soft alpha by saturating the temporary silhouette before JPEG encoding.
        rawCtx.drawImage(matte,0,0,raw.width,raw.height);
        rawCtx.globalCompositeOperation='lighter';
        for(let i=0;i<3;i++)rawCtx.drawImage(matte,0,0,raw.width,raw.height);
        rawCtx.globalCompositeOperation='source-in';
        rawCtx.drawImage(result.image,0,0,raw.width,raw.height);
    }
    alphaCtx.globalCompositeOperation='copy';
    alphaCtx.drawImage(matte,0,0);
    alphaCtx.globalCompositeOperation='source-in';
    alphaCtx.fillStyle='#fff';
    alphaCtx.fillRect(0,0,alpha.width,alpha.height);
    session.staged={capturedAt,width:raw.width,height:raw.height,id:++session.frameId,full,modelMs:performance.now()-capturedAt};
    pump(session);
}
function nextVideoFrame(signal,preferNative){
    return new Promise(resolve=>{
        if(signal.aborted){resolve(null);return;}
        let native,animation,deadline;
        function settle(frame){
            signal.removeEventListener('abort',cancel);
            clearTimeout(deadline);
            if(native!==undefined)video.cancelVideoFrameCallback(native);
            if(animation!==undefined)cancelAnimationFrame(animation);
            resolve(frame);
        }
        function cancel(){settle(null);}
        function fallback(){
            if(native!==undefined){video.cancelVideoFrameCallback(native);native=undefined;}
            animation=requestAnimationFrame(()=>{
                animation=undefined;
                settle({at:performance.now(),native:false});
            });
        }
        signal.addEventListener('abort',cancel,{once:true});
        if(preferNative){
            native=video.requestVideoFrameCallback(()=>{
                native=undefined;
                settle({at:performance.now(),native:true});
            });
            deadline=setTimeout(fallback,250);
        }else deadline=setTimeout(fallback,30);
    });
}
async function segment(session,capturedAt){
    // MediaPipe reuses the result surfaces across sends. A restarted stream waits
    // for the previous send to finish before publishing its own result callback.
    if(modelWork)await modelWork.catch(()=>{});
    if(active!==session)return;
    processing={session,capturedAt};
    const work=segmentation.send({image:video});
    modelWork=work;
    try{await work;}
    finally{if(modelWork===work){modelWork=null;processing=null;}}
}
function stop(keepResume=false){
    const session=active;
    active=null;
    clearTimeout(session?.clockTimer);
    session?.abort.abort();
    session?.stream?.getTracks().forEach(track=>track.stop());
    video.srcObject=null;
    if(!keepResume)remember(false);
    ui('start').disabled=false;ui('stop').disabled=true;ui('room').disabled=true;
}
async function start(){
    if(active)return;
    if(!navigator.mediaDevices?.getUserMedia){report('Prohlížeč musí důvěřovat certifikátu této HTTPS stránky.');return;}
    ui('start').disabled=true;
    const session={abort:new AbortController(),acks:0,retryAt:0,uploading:0,frameId:0,started:Date.now()};
    active=session;
    try{
        report('Čekám na povolení kamery…');
        const stream=await navigator.mediaDevices.getUserMedia({video:{
            facingMode:{ideal:'environment'},width:{ideal:768},height:{ideal:432},frameRate:{ideal:30,max:30},
        },audio:false});
        if(active!==session){stream.getTracks().forEach(track=>track.stop());return;}
        session.stream=stream;
        void sampleClock(session);
        video.srcObject=stream;
        report('Kamera povolena · čekám na obraz…');
        await video.play();
        if(active!==session)return;
        remember(true);
        ui('stop').disabled=false;ui('room').disabled=false;
        report('Kamera povolena · čekám na první snímek…');
        if(!segmentation){
            segmentation=new SelfieSegmentation({locateFile:name=>'/package/'+name});
            segmentation.setOptions({modelSelection:0});
            segmentation.onResults(present);
        }
        if(stopRequest)await stopRequest;
        const supportsNative=typeof video.requestVideoFrameCallback==='function'
            &&typeof video.cancelVideoFrameCallback==='function';
        let probeAt=0,lastVideoTime,lastFrameCount,sourceWidth,sourceHeight,receivedVideo=false;
        while(active===session){
            const preferNative=supportsNative&&performance.now()>=probeAt;
            const frame=await nextVideoFrame(session.abort.signal,preferNative);
            if(!frame||active!==session)break;
            if(preferNative&&!frame.native)probeAt=frame.at+2000;
            if(video.readyState<2||!video.videoWidth||video.paused||video.ended)continue;
            const videoTime=video.currentTime;
            const frameCount=video.getVideoPlaybackQuality?.().totalVideoFrames;
            // A native callback means a frame was presented. Its mediaTime may
            // remain zero for live capture, so compare playback progress only on rAF.
            if(!frame.native){
                if(session.stream.getVideoTracks()[0]?.muted)continue;
                if(frameCount>0?frameCount===lastFrameCount:!videoTime||videoTime===lastVideoTime)continue;
            }
            lastVideoTime=videoTime;
            lastFrameCount=frameCount;
            if(!receivedVideo){
                receivedVideo=true;
                report('První snímek přijat · načítám místní model segmentace…');
            }
            if(video.videoWidth!==sourceWidth||video.videoHeight!==sourceHeight){
                configureSurfaces();
                sourceWidth=video.videoWidth;sourceHeight=video.videoHeight;
            }
            await segment(session,frame.at);
        }
    }catch(error){if(active===session){
        stop();
        report(error.name==='NotAllowedError'?'Kamera není povolená. Klepni na „Spustit kameru“ a povol přístup.':`${error.name} · ${error.message}`);
    }}
}
ui('room').onclick=()=>{
    if(typeof roomMatte==='undefined'||!roomMatte||video.readyState<2)return;
    const image=document.createElement('canvas');image.width=video.videoWidth;image.height=video.videoHeight;
    image.getContext('2d').drawImage(video,0,0);
    roomMatte.setReference(image);
    try{localStorage.setItem('camera.emptyRoom.rear1x',image.toDataURL('image/jpeg',.92));}catch{}
    ui('room').textContent='Prázdná místnost uložena';
};
ui('start').onclick=start;
ui('stop').onclick=()=>{
    stop();
    report('Kamera je zastavená.');
    stopRequest=fetch('/api/stop',{method:'POST'}).catch(()=>{}).finally(()=>{stopRequest=null;});
};
async function resumeWithGrant(){
    try{
        const permission=await navigator.permissions?.query({name:'camera'});
        if(permission?.state==='granted'&&!document.hidden)void start();
    }catch{}
}
function startFromLink(){
    const intent=location.hash;
    if(intent!=='#start'&&intent!=='#resume')return false;
    history.replaceState(history.state,'',location.pathname+location.search);
    if(intent==='#start')void start();
    else void resumeWithGrant();
    return true;
}
function initialize(){
    if(startFromLink())return;
    if(shouldResume()&&performance.getEntriesByType('navigation')[0]?.type==='reload')void resumeWithGrant();
}
window.addEventListener('pagehide',()=>stop(true));
if(document.readyState==='complete')initialize();
else window.addEventListener('pageshow',initialize,{once:true});
window.addEventListener('hashchange',startFromLink);
