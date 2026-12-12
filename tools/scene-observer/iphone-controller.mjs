import WebSocket from 'ws';
import {createControllerFramePairer} from './controller-frames.mjs';
import {controllerTargetCount} from './calibration-controller-run.mjs';

// The loopback native scene carries the headset and corrected station timestamps
// on the same publication. Read that mapping only while a VR target run is active.
export function createIphoneController(source, {camera='http://127.0.0.1:19006', request=fetch}={}) {
    let lastRead=0, capture=null, clock=null, ws=null, lastRun=null, lastCount=0, progress=0, closed=false, busy=false;
    const nativeBridge={normalizeTimestamp(deviceAt){
        if(!clock || Date.now()-clock.at>8500 || !Number.isFinite(deviceAt))return null;
        return {sampledAt:deviceAt+clock.offset,clockUncertaintyMs:clock.bound};
    }};
    const frames=createControllerFramePairer({
        calibration:{read:()=>Date.now()-lastRead<1500?capture:null},nativeBridge,stillUrl:new URL('/raw.jpg',camera),
        fetchImpl:async(url,options)=>{
            const [r,info]=await Promise.all([request(url,options),request(new URL('/status',camera),options).then(r=>r.json())]);
            const bound=info.timing?.clockBoundMs;
            if(r.status===200 && (r.headers.get('x-camera-id')!=='iphone-rear-1x' ||
                !Number.isFinite(bound) || bound>35 || Number(r.headers.get('x-frame-sequence'))!==info.sequence ||
                Number(r.headers.get('x-capture-time-ms'))!==info.capturedAt)){
                await r.body?.cancel(); return new Response(null,{status:204});
            }
            return r;
        }
    });
    function updateClock(){
        if(ws)return;
        const url=new URL('/observer?role=viewer&source=native',source);url.protocol='ws:';
        const peer=ws=new WebSocket(url,{handshakeTimeout:1500,perMessageDeflate:false});
        peer.on('open',()=>peer.send('{"type":"ready"}'));
        peer.on('message',(data,binary)=>{
            if(peer!==ws)return;
            if(!binary){
                try{
                    if(JSON.parse(data.toString()).type==='session'){
                        clock=null;
                        peer.send('{"type":"ready"}');
                    }
                }catch{}
                return;
            }
            try{
                const len=data.readUInt32LE(0);
                if(len>65536||len>data.length-4)return;
                const m=JSON.parse(data.toString('utf8',4,len+4));
                if(Number.isFinite(m.sourceSampledAt)&&Number.isFinite(m.sampledAt)&&
                    Number.isFinite(m.clockUncertaintyMs)&&m.clockUncertaintyMs<=25&&
                    Math.abs(Date.now()-m.sampledAt)<1500){
                    clock={at:Date.now(),offset:m.sampledAt-m.sourceSampledAt,bound:m.clockUncertaintyMs};
                }
            }catch{}
        });
        peer.on('error',()=>peer.terminate());
        peer.on('close',()=>{if(peer===ws)ws=null;});
    }
    function disconnect(){const old=ws;ws=null;old?.terminate();}
    let nextAck=0;
    async function poll(){
        if(closed||busy)return;
        busy=true;
        try{
            const r=await request(new URL('/api/calibration',source),{signal:AbortSignal.timeout(1000)});
            if(!r.ok)return;
            const data=await r.json();if(closed)return;lastRead=Date.now();
            const current=data.capture, total=controllerTargetCount(current);
            if(total===null||current.state!=='complete'||current.alignmentRequired){
                disconnect();capture=null;clock=null;return;
            }
            const run=current.session+'/'+current.controllerRun,count=current.controllerSamples.length;
            if(run!==lastRun||count!==lastCount){
                if(run!==lastRun){clock=null;disconnect();nextAck=0;}
                progress=Date.now();lastRun=run;lastCount=count;
            }
            // Never enable room video on startup for an old, completed run.
            if(count===total && capture?.controllerRun!==current.controllerRun){capture=null;return;}
            capture=current;
            if(Date.now()-progress>(count===total?2200:300000)){disconnect();return;}
            if(!ws){updateClock();nextAck=Date.now()+1000;}
            else if(ws.readyState===WebSocket.OPEN && Date.now()>=nextAck){
                ws.send('{"type":"ack"}');nextAck=Date.now()+(clock?2500:300);
            }
        }finally{
            if(Date.now()-lastRead>=1500){disconnect();clock=null;}
            busy=false;
        }
    }
    const timer=setInterval(()=>poll().catch(()=>{}),150);timer.unref();
    return {
        async pair(query){
            if(!capture && lastRun===query.session+'/'+query.run)return {status:422};
            return frames.pair(query);
        },
        close(){closed=true;clearInterval(timer);frames.close();disconnect();}
    };
}
