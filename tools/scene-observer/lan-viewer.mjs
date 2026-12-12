// Opt-in viewer-only LAN gateway. The publisher and private native API stay loopback-only.
import {createIphoneStation} from './iphone-station.mjs';
import http from 'node:http';
import {timingSafeEqual} from 'node:crypto';
import {isIP} from 'node:net';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {WebSocket, WebSocketServer} from 'ws';
import {shortAccess, sessionSecret, permanentPairingCode} from './lan-access.mjs';

const cookieName = 'observer_viewer';
const dashboardPath = '/tools/scene-observer/';
const calibrationFiles = new Set(['calibrate.html','calibrate.mjs','calibration-controller-ui.mjs',
  'calibration-controller-run.mjs','calibration-spatial-ui.mjs','calibration-spatial.mjs','calibration-fit.mjs',
  'calibration-solver.mjs','station-profile.mjs'].map(name=>dashboardPath+name));
const baseDashboard = dashboardPath + '?source=native&backend=webgl&viewer=1';
const files = new Set([
  ...['vulture', 'blue', 'duck', 'green', 'cock', 'pistachio'].map(name=>'/tools/scene-observer/assets/slot-birds/slot-bird-feathers-'+name+'.gltf'),
  ...['flight','blue','duck','green','cock','pistachio','feathers'].flatMap(s=>['gltf','png'].map(ext=>'slot-bird-'+s+'.'+ext)).map(name=>`/tools/scene-observer/assets/slot-birds/${name}`),
  '/favicon.ico', '/examples/neon-arena/bird-flight.js',
  '/examples/neon-arena/cabinet.js', '/tools/scene-observer/assets/apollo-stellar/apollo-stellar.glb',
  ...['stealth-cat.gltf','stealth-cat.png','stealth-cat-carry.png'].map(name=>`/tools/scene-observer/assets/stealth-cat/${name}`),
  ...['neon-spotlight-shaft.png','neon-spotlight.gltf','neon-spotlight-color.png','neon-spotlight-mask.bin','neon-spotlight-profile.json'].map(name=>`/tools/scene-observer/assets/neon-spotlight/${name}`),
  ...['neon-floor-texture.gltf','neon-floor-texture-embedded-0.bin','neon-floor-color.png'].map(name=>`/tools/scene-observer/assets/neon-0.13.2/${name}`),
  ...['index.html','view.html','observer.css','dashboard.js','debug-bounds.mjs','viewer.js','protocol.mjs','scene.js','byte-delta.mjs','interpolation-policy.mjs','scene-inbox.mjs'].map(name => `/tools/scene-observer/${name}`),
  ...['person-depth.mjs','external-camera-gltf.mjs','external-camera-viewport.mjs','external-camera-feed.mjs','camera-scene-sync.mjs','round-recorder.mjs'].map(name=>dashboardPath+name),
  ...['engine.js','webxr.js','xr-presentation-profile.js','audio.js'].map(name => `/js/${name}`),
  '/examples/shared/audio-controls.js', '/examples/neon-arena/geometry.js',
  '/pkg/webgpu_wasm.js', '/pkg/webgpu_wasm_bg.wasm', '/assets/audio/neon/manifest.json',
]);
const statusKeys = new Set(['enabled','connected','publisher','viewers','session','sequence','cacheBytes','uncertaintyMs',
  'accepted','rejected','packets','bytes','limit','full','rawBytes','sentBytes','patchFrames','fullFrames','deltaFrames']);
function publicStatus(value) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return {};
  const result = {};
  for (const [key, item] of Object.entries(value)) {
    if (statusKeys.has(key) && (item === null || ['string','number','boolean'].includes(typeof item))) result[key] = item;
    else if (['scene','recording','egress'].includes(key)) result[key] = publicStatus(item);
  }
  return result;
}
function equalToken(value, token) {
  return typeof value === 'string' && /^[a-f0-9]{64}$/.test(value) && timingSafeEqual(Buffer.from(value), Buffer.from(token));
}

export async function createLanViewer({host, port = 8894, upstream = 'http://127.0.0.1:8891', token: providedToken, authFile, pairCode, pairCodeFile, streamConfig, streamConfigFile, streamPort, now, iphoneStation, iphonePort, recordingDir, sceneOffsetMs} = {}) {
  const token = providedToken ?? await sessionSecret(authFile);
  // Explicit IPv4 bind also prevents accidentally publishing on all interfaces.
  if (isIP(host) !== 4 || host === '0.0.0.0') throw Error('An explicit local IPv4 --host is required');
  if (!/^[a-f0-9]{64}$/.test(token)) throw Error('Viewer token must be 32 random bytes encoded as hex');
  const source = new URL(upstream);
  if (source.protocol !== 'http:' || source.hostname !== '127.0.0.1' || source.username || source.password || source.pathname !== '/' || source.search || source.hash) throw Error('Upstream must be loopback HTTP');
  let authority;
  const pending = new Set(), sockets = new Set();
  const wss = new WebSocketServer({noServer:true, maxPayload:4096, perMessageDeflate:{
    threshold:4096,serverNoContextTakeover:true,clientNoContextTakeover:true,
    zlibDeflateOptions:{level:1},concurrencyLimit:2,
  }});
  function allowedOrigin(req) { return req.headers.host === authority && (!req.headers.origin || req.headers.origin === `http://${authority}`); }
  function authenticated(req) {
    return (req.headers.cookie ?? '').split(';').some(part => {
      const [name, ...rest] = part.trim().split('=');
      return name === cookieName && equalToken(rest.join('='), token);
    });
  }
  function headers(res) {
    res.setHeader('Cache-Control','no-store');
    res.setHeader('Referrer-Policy','no-referrer');
    res.setHeader('X-Content-Type-Options','nosniff');
    res.setHeader('X-Frame-Options','SAMEORIGIN');
  }
  const setCookie = res => res.setHeader('Set-Cookie',`${cookieName}=${token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000`);
  const savedCode = pairCodeFile ? await permanentPairingCode(pairCodeFile) : undefined;
  const access = shortAccess({pairCode:savedCode ?? pairCode,permanent:!!pairCodeFile,setCookie,authenticated,streamConfig,streamConfigFile,streamPort,now});
  const station = iphoneStation && createIphoneStation({source,directory:iphoneStation,port:iphonePort,recordingDir,sceneOffsetMs});
  const server = http.createServer(async (req, res) => {
    headers(res);
    if (!allowedOrigin(req)) { res.writeHead(403).end('Forbidden origin'); return; }
    let url;
    try { url = new URL(req.url, `http://${authority}`); } catch { res.writeHead(400).end(); return; }
    if (url.pathname === '/pair' && req.method === 'POST') {
      if (req.headers.origin !== `http://${authority}`) {res.writeHead(403).end('Forbidden origin'); req.resume(); return;}
      await access.pair(req,res,url); return;
    }
    const local = req.socket.remoteAddress===host;
    const dashboardRoute = !station ? baseDashboard : baseDashboard+'&camera=external&feed=mobile&iphone=1'
      + (local?'&operator=1'+(recordingDir?'&record=1':''):'');
    if (station && req.method==='POST') {
      if(!local||!authenticated(req)||req.headers.origin!==`http://${authority}`){res.writeHead(403).end();req.resume();return;}
      try { await station.handle(req,res,url,local); }
      catch(error){ if(!res.headersSent)res.writeHead(error.status??502).end();else res.destroy(); }
      return;
    }
    if (!['GET','HEAD'].includes(req.method)) { res.writeHead(405).end(); return; }
    if (url.searchParams.has('token')) {
      if (req.method !== 'GET' || !['/','/tools/scene-observer/','/tools/scene-observer/index.html'].includes(url.pathname) || !equalToken(url.searchParams.get('token'), token)) { res.writeHead(401).end('Unauthorized'); return; }
      const clean = new URL(dashboardRoute, `http://${authority}`);
      setCookie(res);
      res.writeHead(303,{Location:clean.pathname + clean.search}).end(); return;
    }
    if(station && url.pathname==='/observer' && authenticated(req)){
      res.writeHead(303,{Location:dashboardRoute}).end();return;
    }
    try { if (await access.route(req,res,url)) return; }
    catch { if (!res.headersSent) res.writeHead(503).end('Viewer není dostupný.'); else res.destroy(); return; }
    if (!authenticated(req)) { res.writeHead(401).end('Unauthorized'); return; }
    if ([dashboardPath,dashboardPath+'index.html'].includes(url.pathname) && url.pathname + url.search !== dashboardRoute) {
      res.writeHead(303,{Location:dashboardRoute}).end(); return;
    }
    const pathname = url.pathname === '/tools/scene-observer/' ? '/tools/scene-observer/index.html' : url.pathname;
    const calibrationFile = station && local && calibrationFiles.has(pathname);
    if(calibrationFile && pathname===dashboardPath+'calibrate.html' && url.search!=='?feed=mobile&iphone=1&operator=1'){
      res.writeHead(303,{Location:pathname+'?feed=mobile&iphone=1&operator=1'}).end();return;
    }
    if(station && (pathname.startsWith('/camera/') || pathname.startsWith('/api/controller-frames/') ||
        pathname==='/api/calibration' || pathname==='/api/station-camera')){
      try { await station.handle(req,res,url,local); }
      catch{ if(!res.headersSent)res.writeHead(502).end();else res.destroy(); }
      return;
    }
    const status = ['/api/native','/api/scene','/api/status'].includes(pathname);
    if (!status && !calibrationFile && !files.has(pathname) && !/^\/assets\/audio\/neon\/[a-z0-9_-]+\.wav$/.test(pathname)) { res.writeHead(404).end(); return; }
    // Never pass cookies, bearer credentials, Origin, or client-controlled proxy headers upstream.
    const target = new URL(pathname, source);
    if (!status && url.searchParams.has('v')) target.searchParams.set('v',url.searchParams.get('v'));
    const proxy = http.get(target, {timeout:10000}, reply => {
      if (status) {
        const chunks = []; let length = 0;
        reply.on('data', chunk => { length += chunk.length; if (length > 1024 * 1024) reply.destroy(Error('Status too large')); else chunks.push(chunk); });
        reply.on('end', () => {
          try { const body = JSON.stringify(publicStatus(JSON.parse(Buffer.concat(chunks).toString()))); res.writeHead(reply.statusCode,{'Content-Type':'application/json'}).end(req.method === 'HEAD' ? undefined : body); }
          catch { if (!res.headersSent) res.writeHead(502).end(); }
        });
      } else {
        const type = pathname.endsWith('.wav') ? 'audio/wav' : reply.headers['content-type'] ?? 'application/octet-stream';
        res.writeHead(reply.statusCode, {'Content-Type':type});
        if (req.method === 'HEAD') { reply.resume(); res.end(); } else reply.pipe(res);
      }
      reply.on('error', () => { if (!res.headersSent) res.writeHead(502).end(); else res.destroy(); });
    });
    proxy.on('timeout', () => proxy.destroy(Error('Upstream timeout')));
    proxy.on('error', () => { if (!res.headersSent) res.writeHead(502).end(); else res.destroy(); });
    res.on('close', () => proxy.destroy());
  });
  server.requestTimeout = 10000;
  server.headersTimeout = 10000;
  server.on('upgrade', (req, socket, head) => {
    let url;
    try { url = new URL(req.url, `http://${authority}`); } catch { socket.destroy(); return; }
    const allowed = allowedOrigin(req) && authenticated(req) && url.pathname === '/observer' &&
      url.searchParams.getAll('role').length === 1 && url.searchParams.get('role') === 'viewer' &&
      [...url.searchParams.keys()].every(key => ['role','source','encoding'].includes(key)) &&
      (!url.searchParams.has('source') || url.searchParams.get('source') === 'native') &&
      (!url.searchParams.has('encoding') || url.searchParams.get('encoding') === 'ndp1');
    if (!allowed) { socket.end('HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n'); return; }
    const target = new URL('/observer' + url.search, source); target.protocol = 'ws:';
    const peer = new WebSocket(target, {handshakeTimeout:5000, perMessageDeflate:false});
    pending.add(peer);
    socket.once('close', () => { if (peer.readyState === WebSocket.CONNECTING) peer.terminate(); });
    peer.on('error', () => socket.destroy());
    peer.once('open', () => {
      pending.delete(peer);
      if (socket.destroyed) { peer.terminate(); return; }
      wss.handleUpgrade(req, socket, head, viewer => {
        const close = () => { viewer.terminate(); peer.terminate(); };
        peer.on('message', (data, binary) => { if (viewer.readyState === WebSocket.OPEN) viewer.send(data,{binary}); });
        viewer.on('message', (data, binary) => {
          try {
            const control = JSON.parse(data.toString());
            if (binary || !['ready','ack','clock'].includes(control.type) || (control.type === 'clock' && !Number.isFinite(control.sentAt))) throw Error('Invalid viewer control');
            if (peer.readyState === WebSocket.OPEN) peer.send(data,{binary:false});
          } catch { viewer.close(1008,'Viewer controls only'); }
        });
        viewer.on('error',close); viewer.on('close', () => peer.close());
        peer.on('close', () => viewer.close()); peer.on('error',close);
      });
    });
    peer.once('close', () => pending.delete(peer));
  });
  server.on('connection', socket => { sockets.add(socket); socket.once('close', () => sockets.delete(socket)); });
  await new Promise((resolve,reject) => { server.once('error',reject); server.listen(port,host,resolve); });
  authority = `${host}:${server.address().port}`;
  return {server, token, pairCode:access.pairCode, expiresAt:access.expiresAt, landingUrl:`http://${authority}/`, observerUrl:`http://${authority}/observer`, streamUrl:`http://${authority}/stream`, url:`http://${authority}/tools/scene-observer/?token=${token}`, async close() {
    station?.close();
    for (const peer of pending) peer.terminate();
    for (const viewer of wss.clients) viewer.terminate();
    for (const socket of sockets) socket.destroy();
    await new Promise(resolve => server.close(resolve)); wss.close();
  }};
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), options = {};
  for (let i = 0; i < args.length; i += 2) {
    const name = args[i];
    if (!['--host','--port','--upstream','--auth-file','--stream-config','--pair-code-file','--iphone-station','--iphone-port','--recording-dir','--scene-offset-ms'].includes(name) || !args[i+1]) throw Error('Usage: node tools/scene-observer/lan-viewer.mjs --host 192.168.0.17 [--port 8894] [--upstream http://127.0.0.1:8891] [--auth-file private-auth.txt] [--stream-config private-stream.json] [--pair-code-file private-code.txt] [--iphone-station DIR [--iphone-port 19006] [--scene-offset-ms -80] [--recording-dir DIR]]');
    options[{'--iphone-station':'iphoneStation','--iphone-port':'iphonePort','--scene-offset-ms':'sceneOffsetMs','--recording-dir':'recordingDir','--auth-file':'authFile','--stream-config':'streamConfigFile','--pair-code-file':'pairCodeFile'}[name] ?? name.slice(2)] = ['--port','--iphone-port','--scene-offset-ms'].includes(name) ? Number(args[i+1]) : args[i+1];
  }
  const gateway = await createLanViewer(options);
  console.log(`Scéna: ${gateway.observerUrl}\nObraz: ${gateway.streamUrl}\nPárovací kód: ${gateway.pairCode} (${gateway.expiresAt === null ? "trvalý kód" : "platí 15 minut; nový kód po restartu brány"})`);
  for (const signal of ['SIGINT','SIGTERM']) process.once(signal, () => { void gateway.close(); });
}
