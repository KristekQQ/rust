from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from io import BytesIO
from PIL import Image, UnidentifiedImageError
import json
import struct
import threading
import time
from urllib.parse import urlsplit, parse_qs

changed = threading.Condition()
sequence = 0
latest = None
received = 0

decode_until = 0
def require_decoded():
    global decode_until
    decode_until = time.monotonic()+2

def decode_requested():
    return time.monotonic()<decode_until

identity = None
dimensions = (0,0)

def publish(raw, matte, size, camera_id, captured_at=None):
    global latest, sequence, received, identity, dimensions
    with changed:
        latest = (raw, matte, captured_at)
        received = time.monotonic()
        identity = camera_id
        dimensions = size
        sequence += 1
        changed.notify_all()

def accept_packet(packet, path='/pair', camera_id='browser-rear-1x'):
    global latest, sequence, received
    if len(packet) < 8:
        return False
    split = 4 + struct.unpack('>I', packet[:4])[0]
    if not 4 < split < len(packet) or packet[4:6] != b'\xff\xd8':
        return False
    raw, matte = packet[4:split], packet[split:]
    if path == '/pair':
        try:
            color = Image.open(BytesIO(raw))
            mask = Image.open(BytesIO(matte))
            if color.width*color.height > 3000000 or mask.width*mask.height > 3000000:
                return False
            color = color.convert('RGBA')
            color.putalpha(mask.convert('L').resize(color.size, Image.Resampling.BILINEAR))
            result = BytesIO()
            color.save(result, 'WEBP', quality=76, method=0)
            matte = result.getvalue()
        except (UnidentifiedImageError, OSError, ValueError):
            return False
    elif matte[:8] != b'\x89PNG\r\n\x1a\n' and matte[8:12] != b'WEBP':
        return False
    publish(raw,matte,Image.open(BytesIO(raw)).size,camera_id)
    return True

class CameraHandler(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'

    def handle(self):
        try:
            super().handle()
        except (ConnectionResetError,BrokenPipeError):
            pass

    def log_request(self, *args):
        pass

    def do_POST(self):
        global latest, sequence, received
        if self.path not in ('/pair','/upload') or self.headers.get('Origin') not in (None,'http://localhost:18997'):
            return self.send_error(403)
        size = int(self.headers.get('Content-Length', 0))
        if not 4 < size <= 5000000:
            return self.send_error(400)
        packet = self.rfile.read(size)
        if not accept_packet(packet, self.path, self.headers.get('X-Camera-Id','browser-rear-1x')):
            return self.send_error(400)
        self.send_response(204)
        self.send_header('Access-Control-Allow-Origin','http://localhost:18997')
        self.end_headers()

    def do_GET(self):
        route = urlsplit(self.path)
        if route.path == '/status':
            with changed:
                fallback = dict(cameraId=identity,width=dimensions[0],height=dimensions[1],sequence=sequence,capturedAt=latest[2] if latest else None,ageMs=round((time.monotonic()-received)*1000) if latest else None)
                direct = video_status()
                data = json.dumps(direct if direct and (fallback['ageMs'] is None or direct['ageMs'] <= fallback['ageMs']+100) else fallback).encode()
            self.send_response(200)
            self.send_header('Access-Control-Allow-Origin','*')
            self.send_header('Cache-Control','no-store')
            self.send_header('Content-Type','application/json')
            self.send_header('Content-Length',str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        if route.path not in ('/live','/person','/frame','/still.jpg'):
            return self.send_error(404)
        single = route.path in ('/frame','/still.jpg')
        raw = route.path in ('/live','/still.jpg')
        mime = 'image/jpeg' if raw else 'image/png'
        try:
            seen = int(parse_qs(route.query).get('after',['-1'])[0])
        except ValueError:
            return self.send_error(400)
        started = False
        try:
            while True:
                require_decoded()
                with changed:
                    ready = changed.wait_for(lambda: latest and sequence != seen and time.monotonic()-received < 3, 5)
                    if ready:
                        seen = sequence
                        camera_id = identity
                        stamp = latest[2]
                        data = latest[0 if raw else 1]
                        if not raw:
                            mime = 'image/bmp' if data[:2] == b'BM' else ('image/webp' if data[8:12] == b'WEBP' else 'image/png')
                if not ready:
                    if not started:
                        self.send_response(204)
                        self.send_header('Access-Control-Allow-Origin','*')
                        self.end_headers()
                    return
                if not started:
                    self.send_response(200)
                    self.send_header('Content-Type',mime if single else 'multipart/x-mixed-replace; boundary=frame')
                    self.send_header('Cache-Control','no-store')
                    self.send_header('Access-Control-Allow-Origin','*')
                    if single:
                        self.send_header('X-Frame-Sequence',str(seen))
                        self.send_header('X-Camera-Id',camera_id)
                        if stamp is not None: self.send_header('X-Capture-Time-Ms',str(stamp))
                        self.send_header('Access-Control-Expose-Headers','X-Frame-Sequence, X-Camera-Id, X-Capture-Time-Ms')
                        self.send_header('Content-Length',str(len(data)))
                    if not single:
                        self.send_header('Connection','close')
                        self.close_connection = True
                    self.end_headers()
                    started = True
                if single:
                    self.wfile.write(data)
                    return
                self.wfile.write(f'--frame\r\nContent-Type: {mime}\r\nContent-Length: {len(data)}\r\n\r\n'.encode() + data + b'\r\n')
        except (ConnectionError,TimeoutError):
            return

from socket_feed import start_socket_receiver,video_status
start_socket_receiver(accept_packet,publish,decode_requested)

ThreadingHTTPServer(('127.0.0.1',19002),CameraHandler).serve_forever()
