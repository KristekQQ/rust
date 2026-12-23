import {createServer as http} from 'node:http';
import {createServer as https} from 'node:https';
import {readFile} from 'node:fs/promises';
import {randomBytes, randomInt, timingSafeEqual} from 'node:crypto';
import {pathToFileURL} from 'node:url';
import {parseArgs} from 'node:util';

const directory = new URL('./',import.meta.url);
const modelDirectory = new URL('node_modules/@mediapipe/selfie_segmentation/',directory);

const cameraId = 'iphone-rear-1x';
const allowedAssets = new Set(['capture.js','room-matte.js','package/selfie_segmentation.js','package/selfie_segmentation.binarypb',
  'package/selfie_segmentation.tflite','package/selfie_segmentation_landscape.tflite','package/selfie_segmentation_solution_simd_wasm_bin.data',
  ...['','simd_'].flatMap(part => ['js','wasm'].map(ext => `package/selfie_segmentation_solution_${part}wasm_bin.${ext}`))]);
const assetType = {html:'text/html; charset=utf-8',js:'text/javascript; charset=utf-8',wasm:'application/wasm'};
const cookie = (req,key,value) => req.headers.cookie?.split(';').some(part => part.trim() === `${key}=${value}`);
const response = (res, code, body, type='text/plain; charset=utf-8', headers={}) => res.writeHead(code,{'Content-Type':type,...headers}).end(body);
const page = body => '<!doctype html><html lang="cs"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><style>body{background:#121419;color:white;font:18px system-ui;margin:1.2em;max-width:50em}a{color:#8ad9ff}button,input{font:inherit;padding:.6em}img{max-width:100%;max-height:62vh;background:#20354b}</style>'+body;

function common(req,res,origin) {
  res.setHeader('Cache-Control','no-store');
  res.setHeader('Referrer-Policy','no-referrer');
  res.setHeader('X-Content-Type-Options','nosniff');
  res.setHeader('X-Frame-Options','SAMEORIGIN');
  if(req.headers.host !== new URL(origin).host || (req.headers.origin && req.headers.origin !== origin)) { response(res,403,'Přístup odmítnut.'); return false; }
  return true;
}
async function body(req,limit) {
  const chunks=[];
  let length=0;
  for await (const chunk of req) {
    length+=chunk.length;
    if(length>limit) throw new RangeError('Body limit');
    chunks.push(chunk);
  }
  return Buffer.concat(chunks,length);
}
// A paired Mac can deliver the current pairing form to the phone in one launch.
// The fragment is cleared before submitting the normal same-origin PIN check.
const launchPairing = `<script>
  const launch = /^#start-([0-9]{6})$/.exec(location.hash);
  if (launch) {
    history.replaceState(null, '', '/capture');
    const form = document.querySelector('form');
    form.elements.code.value = launch[1];
    form.action = '/pair?start=1';
    form.submit();
  }
</script>`;

const sessionDurationSeconds = 8 * 60 * 60;

export function createCameraHandlers({origin: capture, sharp}) {
  const pin = String(randomInt(1000000)).padStart(6,'0');
  const expires = Date.now() + sessionDurationSeconds * 1000;

  let latest,sequence=0,uploadSession;
  let generation=0,processing=0,viewUntil=0;

  async function receiveMatte(req,res){
    if(req.headers.origin!==capture || req.headers['content-type']!=='application/octet-stream')return response(res,403,'Přístup odmítnut.');
    const owner=generation;
    const full=req.headers['x-full-view']==='1';
    res.setHeader('X-Need-View',Date.now()<viewUntil?'1':'0');
    const packet=await body(req,2*1024*1024);
    if(packet.length<68)return response(res,400,'Neplatný snímek.');
    const arrived=Date.now(), size=packet.readUInt32BE(0),age=packet.readUInt32BE(4);
    const stamp=packet.readDoubleBE(8),id=packet.readUInt32BE(16),started=packet.readDoubleBE(24);
    if(!Number.isFinite(started)||!id||age>3000||size<4||size>packet.length-64)return response(res,400,'Neplatná data.');
    const obsolete=()=>owner!==generation || latest?.started>started || (latest?.started===started && latest.id>=id);
    if(obsolete()||processing>=2)return res.writeHead(202).end();
    const raw=packet.subarray(32,32+size),alpha=packet.subarray(32+size);
    if(raw.readUInt16BE()!==0xffd8 || alpha.readBigUInt64BE()!==0x89504e470d0a1a0an)return response(res,400,'Neplatný formát snímku.');
    const synced=Number.isFinite(stamp)&&stamp>=arrived-3000&&stamp<=arrived-age+10;
    const capturedAt=synced?Math.min(arrived,Math.round(stamp)):arrived-age;
    processing++;
    try{
      const rgb=sharp(raw,{limitInputPixels:1280*1280});
      const {width,height}=await rgb.metadata();
      if(width>1280||height>1280||alpha.readUInt32BE(16)!==Math.floor(width/2)||alpha.readUInt32BE(20)!==Math.floor(height/2))return response(res,400,'Neplatné rozměry.');
      // The viewer decodes the phone's foreground and mask directly. Legacy
      // image consumers share a single lazy PNG conversion per camera frame.
      const packed=full?null:Buffer.concat([packet.subarray(0,4),raw,alpha]);
      const renderPng=async()=>{
        const silhouette=sharp(alpha,{limitInputPixels:640*640}).resize(width,height,{kernel:'linear'}).ensureAlpha();
        const mask=await silhouette.png().toBuffer();
        return rgb.ensureAlpha().composite([{input:mask,blend:'dest-in'}]).png({compressionLevel:1}).toBuffer();
      };
      if(obsolete())return res.writeHead(202).end();
      const timing={full,bytes:packet.length,rgbBytes:size,maskBytes:alpha.length,modelMs:packet.readUInt16BE(22),
        phoneMs:age,networkMs:synced?arrived-capturedAt-age:null,clockBoundMs:synced?packet.readUInt16BE(20):null,composeMs:Date.now()-arrived};
      latest={width,height,raw:full?raw:null,packed,renderPng,sequence:++sequence,capturedAt,started,id,timing};
      res.writeHead(204).end();
    }finally{processing--;}
  }
  const attempts = new Map();
  let attemptWindow = 0, attemptCount = 0;

  async function staticFile(res,path) {
    const ext = path.split('.').pop();
    const url = path.startsWith('package/')
      ? new URL(path.slice('package/'.length), modelDirectory)
      : new URL(path, directory);
    response(res,200,await readFile(url),assetType[ext]??'application/octet-stream');
  }
  function frameStatus() {
    const current=latest;
    return {cameraId,width:current?.width??0,height:current?.height??0,sequence:current?.sequence??0,
      capturedAt:current?.capturedAt??null,ageMs:current?Date.now()-current.capturedAt:null,timing:current?.timing};
  }
  async function feed(res,url) {
    const path=url.pathname;
    if(path==='/status') return response(res,200,JSON.stringify(frameStatus()),'application/json');
    const isRaw=path==='/raw.jpg';
    if(isRaw)viewUntil=Date.now()+650;
    const frame=latest, owner=generation;
    if(!frame || (isRaw&&!frame.raw) || Date.now()-frame.capturedAt>3000 || Number(url.searchParams.get('after')??-1)===frame.sequence) {res.writeHead(204).end();return;}
    const packed=path==='/packed'&&frame.packed;
    let bytes=isRaw?frame.raw:packed;
    if(!bytes){
      try{bytes=await (frame.matte??=frame.renderPng());}
      catch{return response(res,502,'Výřez je poškozený.');}
      if(owner!==generation || frame.started!==latest?.started)return res.writeHead(204).end();
    }
    response(res,200,bytes,isRaw?'image/jpeg':packed?'application/x-neon-matte':'image/png',{
      'X-Frame-Sequence':String(frame.sequence),'X-Camera-Id':cameraId,'X-Capture-Time-Ms':String(frame.capturedAt),
      'X-Clock-Bound-Ms':String(frame.timing.clockBoundMs ?? 'unknown'),
    });
  }
  const pairingPage = page(`<title>Párování kamery iPhonu</title><h1>Kamera iPhonu</h1><form action="/pair" method="post"><label>Šestimístný kód <input name="code" inputmode="numeric" pattern="[0-9]{6}" maxlength="6" required></label> <button>Připojit iPhone</button></form>`);
  const readRoutes = ['/status','/frame','/raw.jpg','/packed'];
  async function publishing(req,res){
    try {
      if(!common(req,res,capture))return;
      const url=new URL(req.url,capture);
      if(Date.now()>expires)return response(res,410,'Relace kamery skončila.');
      if(url.pathname==='/pair' && req.method==='POST'){
        if(req.headers.origin!==capture || req.headers['content-type']!=='application/x-www-form-urlencoded')return response(res,403,'Přístup odmítnut.');
        const address=req.socket.remoteAddress, now=Date.now();
        if(now-attemptWindow>15*60*1000){attempts.clear();attemptWindow=now;attemptCount=0;}
        if((attempts.get(address)??0)>=6 || attemptCount>=20)return response(res,429,'Zkus to později.');
        attempts.set(address,(attempts.get(address)??0)+1);attemptCount++;
        const entered=new URLSearchParams((await body(req,128)).toString()).get('code')??'';
        if(!/^\d{6}$/.test(entered)||!timingSafeEqual(Buffer.from(entered),Buffer.from(pin)))return response(res,401,'Nesprávný kód.');
        // A new pairing replaces the previous uploader. Viewer credentials cannot publish.
        uploadSession=randomBytes(32).toString('hex');
        generation++;latest=null;
        const location=url.searchParams.get('start')==='1'?'/capture#start':'/capture';
        return res.writeHead(303,{'Set-Cookie':`iphone_capture=${uploadSession}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=${sessionDurationSeconds}`,Location:location}).end();
      }
      const paired=uploadSession&&cookie(req,'iphone_capture',uploadSession);
      if(!paired){
        if(url.pathname==='/capture' && req.method==='GET'){
          res.setHeader('Referrer-Policy','same-origin');
          return response(res,200,pairingPage+launchPairing,assetType.html);
        }
        return response(res,401,'Nejdřív spáruj iPhone.');
      }
      if(req.method==='GET'){
        if(url.pathname==='/api/clock')return response(res,200,String(Date.now()));
        if(url.pathname==='/capture')return await staticFile(res,'capture.html');
        if(allowedAssets.has(url.pathname.slice(1)))return await staticFile(res,url.pathname.slice(1));
      }
      if(req.method==='POST' && url.pathname==='/api/matte')return await receiveMatte(req,res);
      if(req.method==='POST' && url.pathname==='/api/frame'){
        if(req.headers.origin!==capture || req.headers['content-type']!=='application/octet-stream')return response(res,403,'Přístup odmítnut.');
        const owner=generation;
        const packet=await body(req,2*1024*1024);
        if(owner!==generation)return response(res,401,'Relace se změnila.');
        if(packet.length<50)return response(res,400,'Neplatný snímek.');
        const size=packet.readUInt32BE(0),age=packet.readUInt32BE(4);
        if(size<4 || size>=packet.length-32 || age>3000)return response(res,400,'Neplatný snímek.');
        const raw=packet.subarray(8,8+size),matte=packet.subarray(8+size);
        if(raw.readUInt16BE()!==0xffd8 || matte.readBigUInt64BE()!==0x89504e470d0a1a0an)return response(res,400,'Neplatný formát snímku.');
        const width=matte.readUInt32BE(16),height=matte.readUInt32BE(20);
        if(width<1 || height<1 || width>1280 || height>1280)return response(res,400,'Neplatné rozměry snímku.');
        latest={width,height,raw,matte,sequence:++sequence,capturedAt:Date.now()-age};
        return res.writeHead(204).end();
      }
      if(req.method==='POST' && url.pathname==='/api/stop' && req.headers.origin===capture){generation++;latest=null;return res.writeHead(204).end();}
      response(res,404,'Nenalezeno.');
    } catch(error) { if(!res.headersSent)response(res,error instanceof RangeError?413:500,'Požadavek se nepodařil.');else res.destroy(); }
  }
  async function loopback(req,res) {
    res.setHeader('Cache-Control','no-store');
    const host = `127.0.0.1:${req.socket.localPort}`;
    if(req.headers.host!==host || req.headers.origin) return response(res,403,'Přístup odmítnut.');
    try {
      const url = new URL(req.url,`http://${host}`);
      if(req.method!=='GET' || !readRoutes.includes(url.pathname)) return response(res,404,'Nenalezeno.');
      return await feed(res,url);
    } catch {
      return response(res,400,'Neplatný požadavek.');
    }
  }
  return {publishing,loopback,pin,expires};
}

const usage = 'node server.mjs --origin https://<host>:8896 --tls-cert <file> --tls-key <file> [--bind <ip>] [--feed-port <port>]';

function listen(server,port,host) {
  server.requestTimeout=15000;
  return new Promise((resolve,reject)=>{
    server.once('error',reject);
    server.listen(port,host,()=>{
      server.off('error',reject);
      resolve();
    });
  });
}

async function start() {
  const {values} = parseArgs({options:{
    origin:{type:'string'},
    'tls-cert':{type:'string'},
    'tls-key':{type:'string'},
    bind:{type:'string'},
    'feed-port':{type:'string',default:'19006'},
    help:{type:'boolean'},
  }});
  if(values.help){
    console.log(usage);
    return;
  }
  if(!values.origin || !values['tls-cert'] || !values['tls-key']) throw new Error(usage);
  const origin = new URL(values.origin);
  const feedPort = Number(values['feed-port']);
  if(origin.protocol!=='https:' || !['','/'].includes(origin.pathname) || origin.search || origin.hash ||
      origin.username || origin.password || origin.port==='0') throw new Error('--origin must be an HTTPS origin.');
  if(!/^\d+$/.test(values['feed-port']) || feedPort<1 || feedPort>65535) throw new Error('--feed-port must be between 1 and 65535.');
  const [key,cert,{default:sharp}] = await Promise.all([
    readFile(values['tls-key']),
    readFile(values['tls-cert']),
    import('sharp'),
  ]);
  const {publishing,loopback,pin,expires} = createCameraHandlers({origin:origin.origin,sharp});
  const uploader = https({key,cert,minVersion:'TLSv1.2'},publishing);
  const feedServer = http(loopback);
  try {
    await listen(uploader,Number(origin.port || 443),values.bind ?? origin.hostname.replace(/^\[|\]$/g,''));
    await listen(feedServer,feedPort,'127.0.0.1');
  } catch(error) {
    uploader.close();
    feedServer.close();
    throw error;
  }
  console.log(`Capture ${origin.origin}/capture\nPIN ${pin}\nFeed http://127.0.0.1:${feedPort}`);
  setTimeout(()=>process.exit(0),expires-Date.now()).unref();
}

if(process.argv[1] && import.meta.url===pathToFileURL(process.argv[1]).href){
  try {
    await start();
  } catch(error) {
    console.error(error.message);
    process.exitCode=1;
  }
}
