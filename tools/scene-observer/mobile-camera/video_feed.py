from io import BytesIO
import struct
import math
from fractions import Fraction
import av
from local_bitmap import encode_rgba
from PIL import Image

class VideoFeed:
    def __init__(self):
        self.decoder = av.CodecContext.create('h264','r')
        self.decoder.thread_count = 1

    def unpack(self, packet):
        width, height = struct.unpack_from('>HH',packet,4)
        if not (32 <= width <= 1920 and 32 <= height <= 1920):
            raise ValueError('Invalid encoded image size')
        stamped = packet.startswith(b'MCV2')
        stamp = struct.unpack_from('>d',packet,8)[0] if stamped else None
        encoded = av.Packet(packet[16 if stamped else 8:])
        if stamp is not None and math.isfinite(stamp) and 0 < stamp < 1e14:
            encoded.time_base = Fraction(1,1000000)
            encoded.pts = round(stamp*1000)
        for frame in self.decoder.decode(encoded):
            image = frame.to_image()
            if image.width < width or image.height < height+height//2:
                raise ValueError('Invalid packed video dimensions')
            color = image.crop((0,0,width,height))
            mask = image.crop((0,height,width//2,height+height//2)).convert('L')
            raw = BytesIO()
            color.save(raw,'JPEG',quality=78)
            color.putalpha(mask.resize(color.size,Image.Resampling.BILINEAR))
            yield raw.getvalue(),encode_rgba(color),color.size,(frame.pts/1000 if frame.pts is not None else None)
