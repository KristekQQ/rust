import {spawn} from 'node:child_process';
import {existsSync} from 'node:fs';
import path from 'node:path';
import WebSocket from 'ws';
import {controllerTargetCount} from './calibration-controller-run.mjs';

const STILL_URL='http://127.0.0.1:19002/still.jpg',CAMERA_ID='browser-rear-1x';
const MAX_GOPS=4,MAX_GOP_BYTES=8*1024*1024,MAX_HISTORY_BYTES=24*1024*1024,MAX_FRAME_BYTES=4*1024*1024,MAX_MATCH_BYTES=32*1024*1024;
const FRAME_TTL_MS=10000,MATCH_TTL_MS=10*60*1000,POLL_MS=100,MONITOR_MS=100,ARM_WAIT_MS=5*60*1000,RUN_IDLE_MS=5*60*1000,MAX_PAIR_PRE_MS=200,MAX_PAIR_POST_MS=100,MAX_CLOCK_UNCERTAINTY_MS=25;

const PYAV_DECODE=String.raw`
import io, math, struct, sys
from fractions import Fraction
import av

width=int(sys.argv[1]); height=int(sys.argv[2]); target=float(sys.argv[3])
decoder=av.CodecContext.create('h264','r'); decoder.thread_count=1
best=None; best_delta=float('inf')
def emit(packet):
    global best,best_delta
    for frame in decoder.decode(packet):
        if frame.pts is None: continue
        stamp=frame.pts/1000.0; delta=stamp-target
        if delta < -200.0 or delta > 50.0 or abs(delta)>=abs(best_delta): continue
        image=frame.to_image()
        if image.width < width or image.height < height: continue
        color=image.crop((0,0,width,height)).convert('RGB')
        raw=io.BytesIO(); color.save(raw,'JPEG',quality=78)
        best=(stamp,raw.getvalue()); best_delta=delta
def read_exact(n):
    data=bytearray()
    while len(data)<n:
        chunk=sys.stdin.buffer.read(n-len(data))
        if not chunk: return None
        data.extend(chunk)
    return bytes(data)
while True:
    header=read_exact(12)
    if header is None: break
    stamp,size=struct.unpack('>dI',header)
    payload=read_exact(size)
    if payload is None: break
    packet=av.Packet(payload); packet.time_base=Fraction(1,1000000); packet.pts=round(stamp*1000)
    emit(packet)
emit(None)
if best:
    stamp,data=best
    sys.stdout.buffer.write(struct.pack('>dI',stamp,len(data))); sys.stdout.buffer.write(data); sys.stdout.buffer.flush()
`;

export function parseMcv2Packet(packet){
    if(!Buffer.isBuffer(packet)||packet.length<17||packet.toString('ascii',0,4)!=='MCV2')return null;
    const width=packet.readUInt16BE(4),height=packet.readUInt16BE(6),stamp=packet.readDoubleBE(8),payload=packet.subarray(16);
    if(width<32||width>1920||height<32||height>1920||!Number.isFinite(stamp)||stamp<=0||!payload.length)return null;
    let key=false;
    // Same Annex-B IDR scan and NAL type test as camera-debug/moto-seg/socket_feed.py.
    for(let i=0;i+3<payload.length;i++)if(payload[i]===0&&payload[i+1]===0&&payload[i+2]===1){const kind=payload[i+3]&31;if(kind===1||kind===5){key=kind===5;break;}}
    return {width,height,stamp,payload,key};
}

function decodePyAv({packets,width,height,target,python,registerChild=()=>{},unregisterChild=()=>{}}){
    return new Promise((resolve,reject)=>{
        const child=spawn(python,['-c',PYAV_DECODE,String(width),String(height),String(target)],{stdio:['pipe','pipe','pipe']});
        registerChild(child);
        const output=[],errors=[];let outputBytes=0;
        child.stdout.on('data',chunk=>{outputBytes+=chunk.length;if(outputBytes<=MAX_FRAME_BYTES+12)output.push(chunk);else child.kill();});
        child.stderr.on('data',chunk=>{if(errors.reduce((n,x)=>n+x.length,0)<4096)errors.push(chunk);});
        child.once('error',reject);
        child.once('close',code=>{
            unregisterChild(child);
            if(code!==0){reject(Error(Buffer.concat(errors).toString('utf8')||`PyAV decoder exited ${code}`));return;}
            const data=Buffer.concat(output);
            if(data.length<12){resolve(null);return;}
            const stamp=data.readDoubleBE(0),length=data.readUInt32BE(8);
            if(!Number.isFinite(stamp)||length<1||length!==data.length-12){resolve(null);return;}
            resolve({stamp,bytes:data.subarray(12)});
        });
        const chunks=[];
        for(const item of packets){const chunk=Buffer.allocUnsafe(12+item.payload.length);chunk.writeDoubleBE(item.stamp,0);chunk.writeUInt32BE(item.payload.length,8);item.payload.copy(chunk,12);chunks.push(chunk);}
        child.stdin.end(Buffer.concat(chunks));
    });
}

export function createControllerFramePairer({calibration,nativeBridge,fetchImpl=fetch,stillUrl=STILL_URL,videoUrl=null,cameraDebugRoot=null,pyavPython=process.env.MOTO_CAMERA_PYTHON,decodeClip=decodePyAv,WebSocketImpl=WebSocket}={}){
    if(!pyavPython&&cameraDebugRoot){const candidate=path.join(cameraDebugRoot,'.venv','bin','python');if(existsSync(candidate))pyavPython=candidate;}
    const useVideo=!!videoUrl&&(!!pyavPython||decodeClip!==decodePyAv);
    let closed=false,socket=null,reconnectTimer=null,stillTimer=null,monitorTimer=null,videoLastAt=0,streamError=false,decoderFailed=false;
    let polling=null,currentGop=null,historyBytes=0,lastCapture=null,lastCaptureAt=0,captureFinishedAt=0,lastProgressAt=0,armUntil=0,matchedBytes=0;
    const gops=[],stills=[],matches=new Map(),pendingMatches=new Map(),decoding=new Set(),retryAfter=new Map(),decoderChildren=new Set();
    const matchKey=(session,run,index)=>`${session}/${run}/${index}`;
    function clearHistory(){gops.length=0;stills.length=0;historyBytes=0;currentGop=null;}
    function trim(now=Date.now()){
        while(stills.length&&(now-stills[0].receivedAt>FRAME_TTL_MS||stills.length>10))stills.shift();
        while(gops.length&&(gops.length>MAX_GOPS||historyBytes>MAX_HISTORY_BYTES||now-gops[0].receivedAt>FRAME_TTL_MS)){
            const old=gops.shift();historyBytes-=old.bytes;if(currentGop===old)currentGop=gops.at(-1)??null;
        }
        for(const [key,item] of matches)if(now-item.receivedAt>MATCH_TTL_MS){matches.delete(key);matchedBytes-=item.bytes.length+(item.clipBytes??0);}
        for(const [key,item] of pendingMatches)if(now-item.since>2000)pendingMatches.delete(key);
        for(const [key,until] of retryAfter)if(until<now)retryAfter.delete(key);
        while(matchedBytes>MAX_MATCH_BYTES&&matches.size){const key=matches.keys().next().value,item=matches.get(key);matches.delete(key);matchedBytes-=item.bytes.length+(item.clipBytes??0);}
    }
    function normalized(sample){
        const time=nativeBridge?.normalizeTimestamp(sample?.sampledAt);
        return time&&Number.isFinite(time.sampledAt)&&Number.isFinite(time.clockUncertaintyMs)&&time.clockUncertaintyMs<=MAX_CLOCK_UNCERTAINTY_MS?time:null;
    }
    function saveMatch(capture,index,item){
        const key=matchKey(capture.session,capture.controllerRun,index),prior=[...matches.values()].find(x=>x.runKey===`${capture.session}/${capture.controllerRun}`);
        if(matches.has(key)||prior&&prior.cameraId!==item.cameraId)return;
        matches.set(key,{...item,receivedAt:Date.now(),runKey:`${capture.session}/${capture.controllerRun}`});
        matchedBytes+=item.bytes.length+(item.clipBytes??0);trim();
    }
    function candidates(time){
        const all=[];
        for(const gop of gops)if(gop.decodable)for(let i=0;i<gop.packets.length;i++){const frame=gop.packets[i],delta=frame.stamp-time.sampledAt;if(delta>=-MAX_PAIR_PRE_MS&&delta<=MAX_PAIR_POST_MS)all.push({frame,gop,index:i,delta,video:true});}
        for(const frame of stills){const delta=frame.stamp-time.sampledAt;if(delta>=-MAX_PAIR_PRE_MS&&delta<=MAX_PAIR_POST_MS)all.push({frame,delta,video:false});}
        all.sort((a,b)=>Math.abs(a.delta)-Math.abs(b.delta));return all;
    }
    async function decodeCandidate(candidate,target){
        if(!candidate.video)return {bytes:candidate.frame.bytes,cameraId:candidate.frame.cameraId,delta:candidate.delta,clipBytes:0,clip:null};
        const packets=candidate.gop.packets.slice(),decoded=await decodeClip({packets,width:candidate.gop.width,height:candidate.gop.height,target,python:pyavPython,registerChild:child=>decoderChildren.add(child),unregisterChild:child=>decoderChildren.delete(child)});
        if(!decoded?.bytes)return null;
        const delta=decoded.stamp-target;
        if(delta < -MAX_PAIR_PRE_MS||delta > MAX_PAIR_POST_MS)return null;
        return {bytes:decoded.bytes,cameraId:CAMERA_ID,delta};
    }
    function processSamples(capture){
        if(typeof capture?.session!=='string'||controllerTargetCount(capture)===null)return;
        for(let index=0;index<capture.controllerSamples.length;index++){
            const key=matchKey(capture.session,capture.controllerRun,index);
            if(matches.has(key)||decoding.has(key)||(retryAfter.get(key)??0)>Date.now())continue;
            const time=normalized(capture.controllerSamples[index]);if(!time)continue;
            const best=candidates(time)[0];if(!best)continue;
            const pending=pendingMatches.get(key)??{since:Date.now(),cameraId:best.video?CAMERA_ID:best.frame.cameraId,best};
            if(pending.cameraId!== (best.video?CAMERA_ID:best.frame.cameraId))continue;
            if(!pending.best||Math.abs(best.delta)<Math.abs(pending.best.delta))pending.best=best;
            pendingMatches.set(key,pending);
            if(Date.now()-pending.since<120)continue;
            const selected=pending.best;pendingMatches.delete(key);decoding.add(key);
            decodeCandidate(selected,time.sampledAt).then(item=>{
                if(item)saveMatch(capture,index,item);
                else retryAfter.set(key,Date.now()+300);
            }).catch(()=>{decoderFailed=true;streamError=true;stopVideo();startStillPolling();}).finally(()=>decoding.delete(key));
        }
        trim();
    }
    function ingestVideo(data){
        const frame=parseMcv2Packet(Buffer.isBuffer(data)?data:Buffer.from(data));if(!frame)return;
        videoLastAt=Date.now();streamError=false;
        if(stillTimer){clearInterval(stillTimer);stillTimer=null;}
        if(frame.key){currentGop={width:frame.width,height:frame.height,packets:[],bytes:0,receivedAt:Date.now(),decodable:true};gops.push(currentGop);}
        if(!currentGop)return;
        if(currentGop.bytes+frame.payload.length>MAX_GOP_BYTES){historyBytes-=currentGop.bytes;const pos=gops.indexOf(currentGop);if(pos>=0)gops.splice(pos,1);currentGop=null;return;}
        currentGop.packets.push(frame);currentGop.bytes+=frame.payload.length;historyBytes+=frame.payload.length;
        trim();processSamples(activeCapture());
    }
    function openVideo(){
        if(closed||!useVideo||decoderFailed||socket||!videoUrl)return;
        streamError=false;const ws=new WebSocketImpl(videoUrl);socket=ws;ws.binaryType='nodebuffer';
        ws.on('message',(data,isBinary)=>{if(isBinary!==false)ingestVideo(data);});
        ws.on('error',()=>{streamError=true;if(wantsCapture())startStillPolling();});
        ws.on('close',()=>{if(socket===ws)socket=null;if(!closed&&wantsCapture()){streamError=true;startStillPolling();clearTimeout(reconnectTimer);reconnectTimer=setTimeout(openVideo,500);reconnectTimer.unref?.();}});
    }
    function stopVideo(){clearTimeout(reconnectTimer);reconnectTimer=null;if(socket){const ws=socket;socket=null;try{ws.close();}catch{}}}
    async function pollStill(){
        if(closed||polling)return;
        polling=(async()=>{try{
            const response=await fetchImpl(stillUrl,{cache:'no-store',signal:AbortSignal.timeout(1500)});
            const cameraId=response.headers.get('X-Camera-Id'),stamp=Number(response.headers.get('X-Capture-Time-Ms'));
            if(response.ok&&response.headers.get('content-type')?.toLowerCase().startsWith('image/jpeg')&&cameraId&&Number.isFinite(stamp)&&stamp>0){const bytes=Buffer.from(await response.arrayBuffer());if(bytes.length&&bytes.length<=MAX_FRAME_BYTES)stills.push({bytes,cameraId,stamp,receivedAt:Date.now()});}
            processSamples(activeCapture());trim();
        }catch{}})();await polling;polling=null;
    }
    function startStillPolling(){if(!stillTimer&&!closed){pollStill();stillTimer=setInterval(pollStill,POLL_MS);stillTimer.unref?.();}}
    function wantsCapture(){const capture=activeCapture();return shouldCapture(capture)||!capture&&Date.now()<armUntil;}
    function startCapture(){if(useVideo&&!decoderFailed&&!streamError){openVideo();if(Date.now()-videoLastAt>500)startStillPolling();}else startStillPolling();}
    function stopCapture(){stopVideo();if(stillTimer){clearInterval(stillTimer);stillTimer=null;}}
    function activeCapture(){let capture=null;try{capture=calibration?.read?.()??null;}catch{}
        const total=controllerTargetCount(capture);
        if(total!==null){
            const key=`${capture.session}/${capture.controllerRun}`,count=capture.controllerSamples.length;
            if(lastCapture?.key!==key){clearHistory();captureFinishedAt=0;lastProgressAt=Date.now();pendingMatches.clear();}
            if(lastCapture?.count!==count)lastProgressAt=Date.now();
            if(count===total&&!captureFinishedAt)captureFinishedAt=Date.now();
            lastCapture={key,count,capture};lastCaptureAt=Date.now();processSamples(capture);return capture;
        }
        if(lastCapture&&Date.now()-lastCaptureAt>MONITOR_MS*2){lastCapture=null;clearHistory();}
        return null;
    }
    function shouldCapture(capture){
        if(!capture||['cancelled','reset'].includes(capture.state))return false;
        const incomplete=capture.controllerSamples.length<controllerTargetCount(capture)&&Date.now()-lastProgressAt<RUN_IDLE_MS;
        const tail=captureFinishedAt&&Date.now()-captureFinishedAt<2000&&capture.controllerSamples.some((_,i)=>!matches.has(matchKey(capture.session,capture.controllerRun,i)));
        return incomplete||!!tail;
    }
    function monitor(){
        if(closed)return;trim();const capture=activeCapture();
        if(shouldCapture(capture)||!capture&&Date.now()<armUntil)startCapture();else stopCapture();
    }
    monitorTimer=setInterval(monitor,MONITOR_MS);monitorTimer.unref?.();
    function arm(){if(closed)throw Error('Controller frame capture is closed');armUntil=Date.now()+ARM_WAIT_MS;startCapture();return {armed:true,buffered:gops.reduce((n,g)=>n+g.packets.length,0)+stills.length};}
    async function pair({index,run,session}){
        const capture=activeCapture();
        if(!capture)return {status:425,error:'Quest controller measurement has not started yet',retry:true};
        if(typeof session!=='string'||capture.session!==session)return {status:409,error:'Floor calibration session changed',retry:false};
        if(typeof run!=='string'||capture.controllerRun!==run)return {status:409,error:'Controller measurement run changed',retry:false};
        const total=controllerTargetCount(capture);
        if(!Number.isSafeInteger(index)||index<0||index>=total)return {status:400,error:`Measurement index must be 0 through ${total-1} for this run`,retry:false};
        const key=matchKey(session,run,index),cached=matches.get(key);
        if(cached){cached.receivedAt=Date.now();return {status:200,bytes:cached.bytes,cameraId:cached.cameraId,deltaMs:cached.delta};}
        if(!capture.controllerSamples?.[index])return {status:425,error:'Waiting for the controller measurement',retry:true};
        if(!normalized(capture.controllerSamples[index]))return {status:503,error:'Quest and Mac clocks are not synchronized closely enough',retry:true};
        processSamples(capture);
        const matched=matches.get(key);
        if(matched){matched.receivedAt=Date.now();return {status:200,bytes:matched.bytes,cameraId:matched.cameraId,deltaMs:matched.delta};}
        if(captureFinishedAt&&Date.now()-captureFinishedAt>=2000||Date.now()-lastProgressAt>=RUN_IDLE_MS)return {status:422,error:'No camera frame matched this measurement within its timing window',retry:false};
        return {status:425,error:'No camera frame is available near this Quest sample yet',retry:true};
    }
    function close(){closed=true;stopCapture();clearInterval(monitorTimer);for(const child of decoderChildren)child.kill();decoderChildren.clear();clearHistory();matches.clear();pendingMatches.clear();retryAfter.clear();matchedBytes=0;}
    return {arm,pair,close,get buffered(){trim();return gops.reduce((n,g)=>n+g.packets.length,0)+stills.length;}};
}
