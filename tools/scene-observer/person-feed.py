#!/usr/bin/env python3
"""Serve a live transparent person layer from the existing Canon MJPEG feed."""
import os
import subprocess
import threading
import urllib.request
from urllib.parse import parse_qs, urlsplit
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOURCE = "http://127.0.0.1:8898/live"
condition = threading.Condition()
latest = b""
sequence = 0


def capture():
    global latest, sequence
    default_binary = HERE.parents[1] / "output/camera-debug/person-alpha"
    binary = Path(os.environ.get("PERSON_ALPHA_BIN", default_binary))
    if not binary.is_file():
        raise RuntimeError(f"Build person-alpha and set PERSON_ALPHA_BIN (missing {binary})")
    matte = subprocess.Popen([str(binary)], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    while True:
        try:
            # One request per frame asks the capture server for its newest frame;
            # the segmentation work cannot accumulate a stale TCP video backlog.
            with urllib.request.urlopen(SOURCE, timeout=10) as response:
                boundary = response.headers.get("Content-Type", "").split("boundary=", 1)[-1].strip('"')
                marker = b"--" + boundary.encode()
                while not (line := response.readline()).startswith(marker):
                    if not line:
                        raise RuntimeError("Canon feed closed")
                headers = {}
                while (line := response.readline()).strip():
                    key, _, value = line.partition(b":")
                    headers[key.lower()] = value.strip()
                size = int(headers.get(b"content-length", b"0"))
                frame = response.read(size)
                if len(frame) != size:
                    raise RuntimeError("Incomplete Canon frame")
            matte.stdin.write(len(frame).to_bytes(4, "big") + frame)
            matte.stdin.flush()
            length_bytes = matte.stdout.read(4)
            if len(length_bytes) != 4:
                raise RuntimeError("Matting process stopped")
            output_size = int.from_bytes(length_bytes, "big")
            png = matte.stdout.read(output_size) if output_size else b""
            if len(png) == output_size and png:
                with condition:
                    latest = png
                    sequence += 1
                    condition.notify_all()
        except Exception as error:
            print(f"person feed reconnecting: {error}", flush=True)
            threading.Event().wait(1)


class Handler(BaseHTTPRequestHandler):
    def log_request(self, code="-", size="-"):
        if not self.path.startswith("/frame?") or code not in (200, 204):
            super().log_request(code, size)

    def do_GET(self):
        route = urlsplit(self.path)
        if route.path == "/frame":
            try:
                after = int(parse_qs(route.query).get("after", ["-1"])[0])
            except ValueError:
                self.send_error(400)
                return
            with condition:
                ready = condition.wait_for(lambda: latest and sequence != after, timeout=5)
                frame, current = latest, sequence
            self.send_response(200 if ready else 204)
            self.send_header("Content-Type", "image/png")
            self.send_header("Access-Control-Allow-Origin", "*")
            self.send_header("Access-Control-Expose-Headers", "X-Frame-Sequence")
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Frame-Sequence", str(current))
            self.send_header("Content-Length", str(len(frame) if ready else 0))
            self.end_headers()
            if ready:
                try:
                    self.wfile.write(frame)
                except (BrokenPipeError, ConnectionResetError):
                    pass
            return
        if self.path != "/person":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", "multipart/x-mixed-replace; boundary=person")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        seen = -1
        try:
            while True:
                with condition:
                    if not condition.wait_for(lambda: latest and sequence != seen, timeout=60):
                        return
                    png, seen_now = latest, sequence
                self.wfile.write(b"--person\r\nContent-Type: image/png\r\nContent-Length: " + str(len(png)).encode() + b"\r\n\r\n" + png + b"\r\n")
                seen = seen_now
        except (BrokenPipeError, ConnectionResetError):
            pass


threading.Thread(target=capture, daemon=True).start()
print("Transparent person layer: http://127.0.0.1:8899/person", flush=True)
ThreadingHTTPServer(("127.0.0.1", 8899), Handler).serve_forever()
