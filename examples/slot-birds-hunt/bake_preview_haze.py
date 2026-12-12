"""Pack the native cloud/landscape scattering slices for the WebGL scene preview."""
from pathlib import Path
import math
import struct
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'native/bird-hunt'))
from bake_sun_shadows import (BROAD_HEIGHT, BROAD_WIDTH, BROAD_SLICES, HAZE_PLANES,
                             SAIL_PLANE_Z, SRC)
from make_sunset import image_png, write_asset, smooth

data = (SRC / 'sun-static.bin').read_bytes()
xmin, ymin, width, height, dx, dy = struct.unpack_from('<6f', data)
plane_size = BROAD_WIDTH * BROAD_HEIGHT
light = memoryview(data)[-plane_size * BROAD_SLICES:]
stride = 1
count = BROAD_SLICES // stride
cols = 8
rows = math.ceil(count / cols)
tile_w, tile_h = BROAD_WIDTH//2, BROAD_HEIGHT//2
positions, texcoords, triangles = [], [], []

for slot in range(count):
    z, _ = HAZE_PLANES[slot]
    for u, v in [(0,0), (1,0), (1,1), (0,1)]:
        positions.append((xmin + width*u + (z-SAIL_PLANE_Z)*dx,
                          ymin + height*v + (z-SAIL_PLANE_Z)*dy, z))
        texcoords.append(((slot%cols + u)/cols, (slot//cols + v)/rows))
    a = slot * 4
    triangles.extend([(a, a+1, a+2), (a, a+2, a+3)])

def paint(u, v, x, y):
    slot = (y//tile_h)*cols + x//tile_w
    i, j = 2*(x%tile_w)+1, 2*(y%tile_h)+1
    sample = light[(slot*stride+stride//2)*plane_size + j*BROAD_WIDTH+i] / 255.
    if not sample:
        return 255, 225, 172, 0
    edge = min(i/BROAD_WIDTH, j/BROAD_HEIGHT, 1-(i+1)/BROAD_WIDTH, 1-(j+1)/BROAD_HEIGHT)
    z, step = HAZE_PLANES[slot]
    opacity = .11 * sample * step
    opacity *= smooth(0,.15,edge) * smooth(-39,-33.5,z)
    return 255, 225, 172, round(255 * (1-math.exp(-opacity)))

atlas = image_png(tile_w*cols, tile_h*rows, 4, paint)
destination = Path(__file__).with_name('preview-haze.gltf')
write_asset(destination, 'Slunce mezi mlynem a domem',
            [('Sunlit haze', positions, texcoords, triangles, atlas, True)])
