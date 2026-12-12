import {dashboard} from './dashboard.mjs';
import http from 'node:http';
import net from 'node:net';
import {createReadStream,readFileSync,statSync} from 'node:fs';
import {resolve,extname,sep} from 'node:path';
import {timingSafeEqual} from 'node:crypto';

// Serve a packaged arena, and fan out only its newest complete state to each viewer.
const [directory, configPath, port='18865', arena='slot-birds-hunt']=process.argv.slice(2);
const root=resolve(directory), config=JSON.parse(readFileSync(configPath));
const localObserver=resolve('tools/scene-observer/index.html');
const shared=process.env.OBSERVER_ENGINE_ROOT || (statSync(localObserver,{throwIfNoEntry:false}) ? resolve('.') : null);
const dashboardRoot=shared || resolve(import.meta.dirname,'../../../../..');
let latest,liveFloor,lastAt=0;
const station=shared && process.env.IPHONE_PROFILE && process.env.ANDROID_SERIAL
    ? await (await import('./iphone.mjs')).iphoneStation(shared,process.env.IPHONE_PROFILE,process.env.ANDROID_SERIAL,()=>Date.now()-lastAt<1500?liveFloor:null) : null;
const shell=statSync(resolve(dashboardRoot,'tools/scene-observer/index.html'),{throwIfNoEntry:false})
    ? dashboard(dashboardRoot,arena,Boolean(station)) : null;
const record=station && (await import(resolve(shared,'tools/scene-observer/round-store.mjs')))
    .createRoundStore(resolve(process.env.HOME,'Movies','Slot Birds'));
const clients=new Set();
let publisher, sequence=0;
function send(client){
    if(client.writableNeedDrain || client.destroyed) return;
    if(latest) client.write('id: '+sequence+'\ndata: '+latest+'\n\n');
    else client.write('event: offline\ndata: {}\n\n');
}
net.createServer(socket=>{
    socket.setEncoding('utf8');
    socket.setTimeout(8000,()=>socket.destroy());
    let pending='', authenticated=false;
    socket.on('error',()=>{});
    socket.on('data',data=>{
        pending+=data;
        let end;
        while((end=pending.indexOf('\n'))!==-1){
            let line=pending.slice(0,end); pending=pending.slice(end+1);
            if(line.length>262144) return socket.destroy();
            if(!authenticated){
                const key=Buffer.from('SBV1 '+config.token), actual=Buffer.from(line);
                if(key.length!==actual.length || !timingSafeEqual(key,actual)) return socket.destroy();
                publisher?.destroy(); publisher=socket; authenticated=true;
                continue;
            }
            if(socket!==publisher) return socket.destroy();
            try{const state=JSON.parse(line); if(state.version!==1 || !Number.isFinite(state.sampledAt)) return socket.destroy();liveFloor=state.floor;lastAt=Date.now();
                if(liveFloor?.controllerSamples){
                    const {controllerSamples,controllerRun,...summary}=liveFloor;
                    state.floor=summary;
                    line=JSON.stringify(state);
                }
            }
            catch{return socket.destroy();}
            latest=line; sequence++; clients.forEach(send);
        }
        if(pending.length>262144) socket.destroy();
    });
    socket.on('close',()=>{if(publisher===socket){publisher=null;latest=null;liveFloor=null;clients.forEach(send);}});
}).listen(config.port, process.env.PUBLISH_BIND || '127.0.0.1');
const types={'.mjs':'text/javascript','.html':'text/html','.js':'text/javascript','.wasm':'application/wasm','.json':'application/json','.gltf':'model/gltf+json','.png':'image/png','.css':'text/css'};
http.createServer((req,res)=>{
    const p=new URL(req.url,'http://localhost').pathname;
    if(p.startsWith('/api/round/')){
        const origin='http://127.0.0.1:'+port;
        if(!record || req.method!=='POST' || req.socket.remoteAddress!=='127.0.0.1'
            || req.headers.host!=='127.0.0.1:'+port || req.headers.origin!==origin
            || !/^\/api\/round\/(begin|chunk|end)$/.test(p))return res.writeHead(403).end();
        return record(req,res,new URL(req.url,origin));
    }
    const calibrationFile=station && /^\/tools\/scene-observer\/(calibrate\.html|(?:calibrate|calibration-(controller-ui|controller-run|spatial-ui|spatial|fit|solver)|station-profile)\.mjs)$/.test(p);
    if(calibrationFile && (req.socket.remoteAddress!=='127.0.0.1'||req.headers.host!=='127.0.0.1:'+port))return res.writeHead(403).end();
    if(station && (p.startsWith('/api/controller-frames/') || (p==='/api/station-camera' && req.method==='POST'))){
        if(req.headers.host!=='127.0.0.1:'+port)return res.writeHead(403).end();
        station(req,res,new URL(req.url,'http://127.0.0.1:'+port)).catch(e=>{if(!res.headersSent)res.writeHead(e.status??503);res.end();});
        return;
    }
    if(shell && shell(req,res,new URL(req.url,'http://localhost'),liveFloor))return;
    if(station && p.startsWith('/camera/')){
        station(req,res,new URL(req.url,'http://localhost')).catch(()=>{if(!res.headersSent)res.writeHead(503);res.end();});
        return;
    }
    if(p==='/state'){res.setHeader('content-type','application/json');return res.end(JSON.stringify({live:!!latest,sequence,viewers:clients.size}));}
    if(p==='/events'){
        res.writeHead(200,{'Content-Type':'text/event-stream','Cache-Control':'no-store'});res.flushHeaders();
        clients.add(res);send(res);res.on('close',()=>clients.delete(res));return;
    }
    const sharedModule=calibrationFile || shell && (["/tools/scene-observer/dashboard.js","/tools/scene-observer/observer.css","/tools/scene-observer/external-camera-feed.mjs"].includes(p) || /^\/tools\/scene-observer\/(round-recorder|external-camera-gltf|external-camera-viewport|camera-scene-sync|person-depth)\.mjs$/.test(p));
    const base=sharedModule ? resolve(dashboardRoot) : shared && /^\/(js|pkg)\//.test(p) ? resolve(shared) : root;
    // The local checkout may also contain build products and a signing key.
    if(p.startsWith('/native/') && !p.startsWith('/native/bird-hunt/assets/'))return res.writeHead(404).end();
    const file=resolve(base,'.'+(p==='/'?'/examples/'+arena+'/observer.html':p));
    if(!file.startsWith(base+sep) || !sharedModule && !/^\/(examples|js|pkg|native|assets)\//.test(p) && p!=='/'){res.writeHead(404);return res.end();}
    try{if(!statSync(file).isFile())throw Error();}catch{res.writeHead(404);return res.end();}
    res.setHeader('content-type',types[extname(file)]||'application/octet-stream');
    const stream=createReadStream(file);stream.on('error',()=>res.destroy());stream.pipe(res);
}).listen(Number(port),'0.0.0.0');
