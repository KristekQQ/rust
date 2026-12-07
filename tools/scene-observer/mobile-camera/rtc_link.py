import asyncio
import json
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
import threading
import time
from aiortc import RTCConfiguration, RTCPeerConnection, RTCSessionDescription
from websockets.asyncio.client import connect
from media_receiver import receive_matte

loop = asyncio.new_event_loop()
threading.Thread(target=loop.run_forever,daemon=True).start()
peers=set()
async def negotiate(offer, size=None):
    pc=RTCPeerConnection(RTCConfiguration(iceServers=[]))
    peers.add(pc)
    # An answer may never reach the phone. aiortc can then remain in "new"
    # indefinitely, retaining a UDP socket for every reconnect attempt.
    expires = loop.call_later(20, lambda: loop.create_task(pc.close()))
    @pc.on('connectionstatechange')
    async def state():
        if size and pc.connectionState=='connected':
            expires.cancel()
        if pc.connectionState in ('closed','failed'):
            expires.cancel()
            peers.discard(pc)
            if pc.connectionState!='closed': await pc.close()
    @pc.on('track')
    def got_track(track):
        if not size or track.kind!='video':
            track.stop()
            return
        async def run():
            try:
                await receive_matte(track,*size)
            finally:
                await pc.close()
        loop.create_task(run())
    @pc.on('datachannel')
    def start(channel):
        expires.cancel()
        q=asyncio.Queue(8)
        chunk=bytearray()
        @channel.on('message')
        def receive(msg):
            if not isinstance(msg,bytes) or not msg:return
            chunk.extend(msg[1:])
            if len(chunk)>5000000 or q.full():
                channel.close()
                return
            if msg[0]:
                q.put_nowait(bytes(chunk))
                chunk.clear()
        async def relay():
            try:
                async with connect('ws://127.0.0.1:19003',compression=None) as bridge:
                    while True:
                        pkt=await asyncio.wait_for(q.get(), timeout=12)
                        await bridge.send(pkt)
                        await asyncio.wait_for(bridge.recv(), timeout=6)
                        if channel.readyState=='open':channel.send(b'1')
            except TimeoutError:
                pass
            finally:
                if channel.readyState=='open':channel.close()
        task=asyncio.create_task(relay())
        @channel.on('close')
        def stop():
            task.cancel()
            loop.create_task(pc.close())
    try:
        await pc.setRemoteDescription(RTCSessionDescription(**offer))
        await pc.setLocalDescription(await pc.createAnswer())
        return {'sdp':pc.localDescription.sdp,'type':pc.localDescription.type}
    except Exception:
        await pc.close()
        raise
class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        received = time.time_ns()/1e6
        if self.path!='/clock' or self.headers.get('Origin')!='http://localhost:18997':
            return self.send_error(403)
        data = json.dumps({'received':received,'sent':time.time_ns()/1e6}).encode()
        self.send_response(200)
        self.send_header('Cache-Control','no-store')
        self.send_header('Content-Type','application/json')
        self.send_header('Access-Control-Allow-Origin','http://localhost:18997')
        self.send_header('Content-Length',str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        if self.path not in ('/offer','/media') or self.headers.get('Origin')!='http://localhost:18997':return self.send_error(403)
        n=int(self.headers.get('Content-Length',0))
        if not 0<n<65536:return self.send_error(400)
        try:
            offer=json.loads(self.rfile.read(n))
            size=None
            if self.path=='/media':
                size=tuple(offer.pop(k) for k in ('width','height'))
                if not all(type(v) is int and 64<=v<=1280 and v%4==0 for v in size):
                    return self.send_error(400)
            answer=asyncio.run_coroutine_threadsafe(negotiate(offer,size),loop).result(10)
        except Exception:return self.send_error(400)
        data=json.dumps(answer).encode()
        self.send_response(200)
        self.send_header('Access-Control-Allow-Origin','http://localhost:18997')
        self.send_header('Content-Length',str(len(data)))
        self.end_headers();self.wfile.write(data)
ThreadingHTTPServer(('127.0.0.1',19005),Handler).serve_forever()
