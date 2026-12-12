import {spawn} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {createInterface} from 'node:readline';

// The headset publishes Unix milliseconds. Measure the station offset using
// the midpoint of the shortest round trip, independently of scene buffering.
export async function iphoneStation(engineRoot, profile, serial, readFloor) {
    const {createIphoneFrames}=await import(resolve(engineRoot,'tools/scene-observer/iphone-matte.mjs'));
    const frames=createIphoneFrames(new URL('http://127.0.0.1:19006'));
    const adb=process.env.ADB || resolve(process.env.HOME,'Library/Android/sdk/platform-tools/adb');
    let clock;
    const grips=await (await import('./grip-frames.mjs')).gripFrames(engineRoot,profile,readFloor,()=>clock);
    async function measure(){
        let best;
        // Reuse a single shell so ADB setup latency cannot bias every timestamp.
        const proc=spawn(adb,['-s',serial,'shell','-T','while read line; do date +%s%3N; done'],
            {timeout:3500,stdio:['pipe','pipe','ignore']});
        const lines=createInterface({input:proc.stdout});
        proc.once('error',()=>lines.close());
        proc.stdin.on('error',()=>lines.close());
        try{
            let start=Date.now(), count=0;
            proc.stdin.write('x\n');
            for await(const line of lines){
                const end=Date.now(),stamp=Number(line),bound=(end-start)/2;
                if(Number.isSafeInteger(stamp)&&stamp>1e12&&bound>=0&&(!best||bound<best.bound))
                    best={offset:start+bound-stamp,bound,at:end};
                if(++count>=8)break;
                start=Date.now();
                proc.stdin.write('x\n');
            }
        }finally{lines.close();proc.stdin.end();proc.kill();}
        if(best)clock=best;
    }
    const sync=()=>measure().catch(()=>{clock=null;});
    sync();setInterval(sync,30000).unref();
    return async (req,res,url)=>{
        if(req.socket.remoteAddress!=='127.0.0.1'||req.headers.host.split(':')[0]!=='127.0.0.1'
            ||req.headers['sec-fetch-site']==='cross-site')return res.writeHead(403).end();
        res.setHeader('Cache-Control','no-store');
        if(url.pathname.startsWith('/api/'))return grips(req,res,url);
        if(url.pathname==='/camera/mobile/still.jpg')return frames(req,res,'/raw.jpg',false,-1);
        if(url.pathname==='/camera/mobile/status'){
            const status=await fetch('http://127.0.0.1:19006/status',{signal:AbortSignal.timeout(1500)}).then(r=>r.json());
            return res.writeHead(200,{'Content-Type':'application/json'}).end(JSON.stringify(status));
        }
        if(url.pathname==='/camera/mobile/live')return frames(req,res,'/raw.jpg',true,-1);
        if(url.pathname==='/camera/mobile/frame'){
            const after=Number(url.searchParams.get('after')??-1);
            if(!Number.isSafeInteger(after))return res.writeHead(400).end();
            return frames(req,res,'/packed',false,after);
        }
        if(url.pathname!=='/camera/config')return res.writeHead(404).end();
        const {pose,floor}=JSON.parse(readFileSync(profile));
        if(pose.cameraId!=='iphone-rear-1x'||pose.session!==floor.session||floor.state!=='complete')
            return res.writeHead(409).end();
        const status=await fetch('http://127.0.0.1:19006/status',{signal:AbortSignal.timeout(1500)}).then(r=>r.json());
        res.setHeader('Content-Type','application/json');
        res.end(JSON.stringify({pose,calibrationUrl:'/tools/scene-observer/calibrate.html?feed=mobile&iphone=1&operator=1',clock:clock&&Date.now()-clock.at<60000?clock:null,
            cameraId:status.cameraId,width:status.width,height:status.height,age:status.ageMs,
            uncertainty:status.timing?.clockBoundMs}));
    };
}
