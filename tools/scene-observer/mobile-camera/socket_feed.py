import queue
import struct
import time
import threading
from collections import deque
from websockets.sync.server import serve
from websockets.exceptions import ConnectionClosed
from video_feed import VideoFeed

condition = threading.Condition()
history = deque(maxlen=32)
serial = 0
last_video = None

def is_key(packet):
    pos=16 if packet.startswith(b'MCV2') else 8
    while True:
        marker=packet.find(b'\x00\x00\x01',pos)
        if marker<0 or marker+3>=len(packet):
            return False
        kind=packet[marker+3]&31
        if kind in (1,5):
            return kind==5
        pos=marker+4

def fanout(packet,key):
    global serial,last_video
    width,height=struct.unpack_from('>HH',packet,4)
    stamp=struct.unpack_from('>d',packet,8)[0] if packet.startswith(b'MCV2') else None
    with condition:
        serial += 1
        last_video = (time.monotonic(),serial,width,height,stamp)
        history.append((serial,key,packet))
        condition.notify_all()

def video_status():
    with condition:
        if last_video is None:
            return None
        received,seq,w,h,stamp=last_video
        return dict(cameraId='browser-rear-1x',width=w,height=h,sequence=seq,
                    capturedAt=stamp,ageMs=round((time.monotonic()-received)*1000))

def watch(connection):
    seen = None
    try:
        while True:
            with condition:
                def available():
                    if seen is None or (history and seen < history[0][0]-1):
                        return next((entry for entry in reversed(history) if entry[1]),None)
                    return next((entry for entry in history if entry[0]>seen),None)
                if not condition.wait_for(available,timeout=10):
                    return
                seen,_,packet=available()
            connection.send(packet)
    except ConnectionClosed:
        pass

def start_socket_receiver(accept,publish,decode_requested):
    def receive(connection):
        work = queue.Queue(maxsize=3)
        done = threading.Event()
        def render():
            decoder = None
            while not done.is_set():
                try:
                    packet,reset = work.get(timeout=.5)
                except queue.Empty:
                    continue
                try:
                    if reset or decoder is None:
                        decoder = VideoFeed()
                    for raw,matte,size,stamp in decoder.unpack(packet):
                        if not done.is_set():
                            publish(raw,matte,size,'browser-rear-1x',stamp)
                except ValueError:
                    decoder=None
        worker=threading.Thread(target=render,daemon=True)
        worker.start()
        needs_key=True
        with condition:
            history.clear()
        try:
            for packet in connection:
                if not isinstance(packet,bytes):
                    continue
                if packet.startswith((b'MCV1',b'MCV2')):
                    if len(packet)<(17 if packet.startswith(b'MCV2') else 9):
                        continue
                    key=is_key(packet)
                    fanout(packet,key)
                    connection.send(b'1')
                    if not decode_requested():
                        needs_key=True
                        continue
                    if needs_key and not key:
                        continue
                    try:
                        work.put_nowait((packet,needs_key))
                        needs_key=False
                    except queue.Full:
                        needs_key=True
                else:
                    accept(packet)
                    connection.send(b'1')
        except ConnectionClosed:
            pass
        finally:
            done.set()
    def run(handler,port,origins):
        with serve(handler,'127.0.0.1',port,origins=origins,compression=None,max_size=5000000) as listener:
            listener.serve_forever()
    threading.Thread(target=run,args=(watch,19004,['http://127.0.0.1:8891','http://localhost:8891',None]),daemon=True).start()
    threading.Thread(target=run,args=(receive,19003,['http://localhost:18997',None]),daemon=True).start()
