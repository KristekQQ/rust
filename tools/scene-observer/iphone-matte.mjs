import {setTimeout as delay} from 'node:timers/promises';

// Keep a single loopback read per image type, even when several viewers wait.
export function createIphoneFrames(camera) {
  const sources = new Map();
  async function readLatest(source,path) {
    const target=new URL(path,camera);
    target.searchParams.set('after',String(source.latest?.sequence ?? -1));
    const reply=await fetch(target,{signal:AbortSignal.timeout(1500)});
    if(reply.status===204){
      await delay(10);
      return;
    }
    if(!reply.ok)throw Error('iPhone feed unavailable');
    const bytes=Buffer.from(await reply.arrayBuffer());
    source.latest={bytes,headers:reply.headers,sequence:Number(reply.headers.get('x-frame-sequence')),
      capturedAt:Number(reply.headers.get('x-capture-time-ms'))};
  }
  async function nextFrame(path,after,signal){
    if(!sources.has(path))sources.set(path,{latest:null,pending:null});
    const source=sources.get(path);
    const deadline=Date.now()+750;
    while(!signal.aborted && Date.now()<deadline){
      const frame=source.latest;
      if(frame && frame.sequence!==after && Date.now()-frame.capturedAt<500)return frame;
      source.pending??=readLatest(source,path).finally(()=>{source.pending=null;});
      await source.pending;
    }
    return null;
  }
  return async function serveIphoneFrame(req, res, path, stream, after) {
    const cancel = new AbortController();
    res.once('close', () => cancel.abort());
    try {
      while(!cancel.signal.aborted) {
        const frame=await nextFrame(path,after,cancel.signal);
        if(cancel.signal.aborted)return;
        if(!frame){if(!res.headersSent)res.writeHead(204);res.end();return;}
        const {bytes,headers,sequence}=frame;
        const type=headers.get('content-type');
        after=sequence;
        if(!stream){
          const outgoing={'Content-Type':type, 'Content-Length':bytes.length};
          for(const key of ['x-frame-sequence','x-capture-time-ms','x-camera-id'])outgoing[key]=headers.get(key);
          if(headers.has('x-clock-bound-ms'))outgoing['x-clock-bound-ms']=headers.get('x-clock-bound-ms');
          res.writeHead(200,outgoing).end(req.method==='HEAD'?undefined:bytes);return;
        }
        if(!res.headersSent)res.writeHead(200,{'Content-Type':'multipart/x-mixed-replace; boundary=frame'});
        if(req.method==='HEAD'){res.end();return;}
        res.cork();
        res.write(`--frame\r\nContent-Type: ${type}\r\nContent-Length: ${bytes.length}\r\n\r\n`);
        res.write(bytes);
        const ready=res.write('\r\n');
        res.uncork();
        if(!ready)await new Promise(resolve=>{
          function done(){res.off('drain',done);res.off('close',done);resolve();}
          if(res.destroyed)resolve();else{res.once('drain',done);res.once('close',done);}
        });
      }
    }catch{if(res.destroyed)return;if(!res.headersSent)res.writeHead(502).end();else res.destroy();}
  };
}
