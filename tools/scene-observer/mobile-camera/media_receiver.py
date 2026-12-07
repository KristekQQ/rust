"""Receive a pre-segmented video track; keep the local observer packet interface."""
import asyncio
from fractions import Fraction
import struct
import time

import av
from aiortc.mediastreams import MediaStreamError
from websockets.asyncio.client import connect


def capture_time(frame):
    plane = frame.planes[0]
    pixels = memoryview(plane)
    values = []
    for row in range(7):
        y = int(frame.height * (2/3 + (row+.5)/21))
        byte = 0
        for bit in range(8):
            x = int(frame.width * (.5+(bit+.5)/16))
            value = pixels[y*plane.line_size+x]
            if 88 < value < 170:
                return None
            if value >= 170:
                byte |= 1 << bit
        values.append(byte)
    stamp = int.from_bytes(bytes(values[:6]), 'little')
    if sum(values[:6]) % 256 == values[6] and abs(stamp-time.time()*1000) < 10000:
        return stamp
    return None


async def receive_matte(track, width, height):
    packed_height = height + height//2
    codec = av.CodecContext.create('libx264', 'w')
    codec.width, codec.height = width, packed_height
    codec.pix_fmt = 'yuv420p'
    codec.time_base = Fraction(1, 30)
    codec.thread_count = 1
    codec.options = {'preset':'ultrafast','tune':'zerolatency','crf':'17','x264-params':'keyint=15:scenecut=0'}
    sequence = 0
    try:
        async with connect('ws://127.0.0.1:19003',compression=None) as bridge:
            while True:
                frame = await asyncio.wait_for(track.recv(), 12)
                frame = frame.reformat(width=width,height=packed_height,format='yuv420p')
                stamp = capture_time(frame)
                prefix = struct.pack('>4sHH',b'MCV1' if stamp is None else b'MCV2',width,height)
                if stamp is not None:
                    prefix += struct.pack('>d',stamp)
                frame.pts = sequence
                frame.time_base = codec.time_base
                sequence += 1
                for packet in codec.encode(frame):
                    await bridge.send(prefix+bytes(packet))
                    await asyncio.wait_for(bridge.recv(), 2)
    except (MediaStreamError, TimeoutError):
        return
