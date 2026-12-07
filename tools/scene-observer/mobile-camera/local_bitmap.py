"""Lossless local transfer of RGBA without recompressing every decoded frame."""
import struct

def encode_rgba(image):
    width, height = image.size
    pixels = image.tobytes('raw','BGRA')
    # BITMAPV4HEADER, top-down rows and explicit alpha mask in sRGB.
    header = bytearray(108)
    struct.pack_into('<IiiHHII',header,0,108,width,-height,1,32,3,len(pixels))
    struct.pack_into('<IIIII',header,40,0xff0000,0xff00,0xff,0xff000000,0x73524742)
    return struct.pack('<2sIHHI',b'BM',122+len(pixels),0,0,122)+header+pixels
