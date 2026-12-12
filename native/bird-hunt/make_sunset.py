"""Bake the bird hunt sky, solar disc and localized glare sprite."""

from base64 import b64encode
import json
from math import asin, atan, atan2, cos, exp, pi, radians, sin, sqrt, tau
from pathlib import Path
from struct import pack
from zlib import compress, crc32

ASSETS = Path(__file__).resolve().parent / "assets"
EYE = (0, 1.58, 0)
SKY_RADIUS = 85
SUN = json.loads((ASSETS / "sun-position.json").read_text())
SUN_AZIMUTH = atan(SUN[0] / -SUN[2])
SUN_ELEVATION = atan((SUN[1] - EYE[1]) * cos(SUN_AZIMUTH) / -SUN[2])
SUN_RADIUS = radians(.53 / 2)  # Mean apparent solar diameter from Earth.
DITHER = ((0, 8, 2, 10), (12, 4, 14, 6), (3, 11, 1, 9), (15, 7, 13, 5))


def direction(azimuth, elevation):
    return (sin(azimuth) * cos(elevation), sin(elevation), -cos(azimuth) * cos(elevation))


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def scaled(vector, factor):
    return tuple(axis * factor for axis in vector)


def unit(vector):
    return scaled(vector, 1 / sqrt(sum(axis * axis for axis in vector)))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def clamp(value, low=0, high=1):
    return max(low, min(high, value))


def smooth(low, high, value):
    t = clamp((value - low) / (high - low))
    return t * t * (3 - 2 * t)


def mix(a, b, weight):
    return tuple(x + (y - x) * weight for x, y in zip(a, b))


def image_png(width, height, channels, paint):
    def chunk(tag, data):
        return pack(">I", len(data)) + tag + data + pack(">I", crc32(tag + data))

    data = bytearray()
    for row in range(height):
        # Sub filter keeps the gradients and straight alpha compact.
        data.append(1)
        previous = (0,) * channels
        for column in range(width):
            pixel = paint((column + .5) / width, (row + .5) / height, column, row)
            data.extend((value - last) & 255 for value, last in zip(pixel, previous))
            previous = pixel
    header = pack(">IIBBBBB", width, height, 8, 2 if channels == 3 else 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", compress(data, 9)) + chunk(b"IEND", b"")


def write_asset(filename, title, surfaces):
    data = bytearray()
    gltf = {
        "asset": {"version": "2.0", "generator": "Bird hunt sunset baker"},
        "extensionsUsed": ["KHR_materials_unlit"],
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": title}],
        "meshes": [{"primitives": []}],
        "bufferViews": [], "accessors": [], "materials": [], "textures": [], "images": [],
        "samplers": [{"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}],
    }

    append_textured_surfaces(gltf, data, surfaces)
    gltf["buffers"] = [{"byteLength": len(data), "uri": "data:application/octet-stream;base64," + b64encode(data).decode("ascii")}]
    (ASSETS / filename).write_text(json.dumps(gltf, separators=(",", ":")) + "\n", encoding="utf-8")


def append_textured_surfaces(gltf, data, surfaces):
    """Append textured primitives to the existing mesh and embedded buffer."""
    gltf.setdefault("textures", [])
    gltf.setdefault("images", [])
    gltf.setdefault("samplers", [{"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}])

    def accessor(values, fmt, component, shape, target, bounds=False):
        data.extend(b"\0" * (-len(data) % 4))
        offset = len(data)
        for value in values:
            data.extend(pack("<" + fmt, *value))
        view = len(gltf["bufferViews"])
        gltf["bufferViews"].append({"buffer": 0, "byteOffset": offset, "byteLength": len(data) - offset, "target": target})
        entry = {"bufferView": view, "componentType": component, "count": len(values), "type": shape}
        if bounds:
            entry.update(min=list(map(min, zip(*values))), max=list(map(max, zip(*values))))
        gltf["accessors"].append(entry)
        return len(gltf["accessors"]) - 1

    for name, positions, uv, triangles, texture, blend in surfaces:
        material = len(gltf["materials"])
        texture_index = len(gltf["textures"])
        image_index = len(gltf["images"])
        gltf["images"].append({"uri": "data:image/png;base64," + b64encode(texture).decode("ascii")})
        gltf["textures"].append({"sampler": 0, "source": image_index})
        gltf["materials"].append({
            "name": name,
            "extensions": {"KHR_materials_unlit": {}},
            "alphaMode": "BLEND" if blend else "OPAQUE",
            "doubleSided": blend,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": texture_index}},
        })
        attributes = {
            "POSITION": accessor(positions, "3f", 5126, "VEC3", 34962, bounds=True),
            "TEXCOORD_0": accessor(uv, "2f", 5126, "VEC2", 34962),
        }
        indices = accessor([(i,) for triangle in triangles for i in triangle], "H", 5123, "SCALAR", 34963)
        gltf["meshes"][0]["primitives"].append({"attributes": attributes, "indices": indices, "material": material})


def sky_color(u, v, column, row):
    azimuth = (u - .5) * tau
    height = (.5 - v) * pi
    # Warmth falls off away from the low sun. High sky retains violet and blue.
    distance = (azimuth - SUN_AZIMUTH + pi) % tau - pi
    lift = height - SUN_ELEVATION
    color = mix((222, 150, 112), (154, 135, 170), smooth(-.05, .53, height))
    color = mix(color, (81, 108, 152), smooth(.38, 1.14, height))
    low_light = exp(-abs(lift) * 3.0 - (distance / 1.5) ** 2)
    color = mix(color, (250, 154, 83), low_light * .82)
    broad_glow = exp(-((distance / .43) ** 2 + (lift / .19) ** 2))
    color = mix(color, (255, 177, 86), broad_glow * .55)

    # Two intermittent, thin high cloud decks with warmer undersides.
    warp = .010 * sin(distance * 3 - .5) + .014 * sin(distance * 7 + .6)
    cloud = 0.0
    for center, thickness, phase, strength in ((.262, .029, .6, .56), (.356, .033, 3.0, .43), (.477, .032, .1, .23)):
        deck = (height - center - warp) / thickness
        if abs(deck) > 3:
            continue
        wisps = sin(17 * distance + phase + deck * 1.8) + .55 * sin(41 * distance - deck * 4 + phase)
        breakup = .50 + .28 * sin(7 * distance + phase) + .22 * sin(3 * distance - phase)
        cloud += exp(-deck * deck) * smooth(-.55, 1.4, wisps + breakup) * strength * .43
    cloud_color = mix((128, 106, 142), (222, 143, 129), exp(-((distance / 1.32) ** 2)))
    color = mix(color, cloud_color, clamp(cloud))
    dither = (DITHER[row % 4][column % 4] - 7.5) / 16
    return tuple(round(clamp(channel + dither, 0, 255)) for channel in color)


def sky_shell():
    columns, rows = 48, 24
    positions, uv, triangles = [], [], []
    for j in range(rows + 1):
        v = j / rows
        for i in range(columns + 1):
            u = i / columns
            ray = direction((u - .5) * tau, (.5 - v) * pi)
            positions.append(add(EYE, scaled(ray, SKY_RADIUS)))
            uv.append((u, v))
    for j in range(rows):
        for i in range(columns):
            a = j * (columns + 1) + i
            b = a + columns + 1
            if j > 0:
                triangles.append((a, b, a + 1))
            if j < rows - 1:
                triangles.append((a + 1, b, b + 1))
    return ("Twilight sky", positions, uv, triangles, image_png(1024, 512, 3, sky_color), False)


def solar_disk():
    def paint(u, v, _column, _row):
        x, y = 2 * u - 1, 2 * v - 1
        # Disc radii keep the solar diameter stable as the optical wings widen.
        x, y = x * 11, y * 8
        radius = sqrt(x*x + y*y)
        disc = 1 - smooth(.88, 1.06, radius)
        height = y - .09*sin(1.8*x+.5)
        haze = .22*exp(-((height-.69)/.15)**2) + .14*smooth(.58,1.02,height)
        limb = smooth(.40,1.02,radius)
        color = mix((255,255,237), (255,204,103), .64*limb + .28*smooth(-.25,1.02,height))
        core_alpha = disc*(1-haze)
        corona = .62*exp(-(radius/2.0)**2) + .38*exp(-(radius/4.8)**2)
        glow_alpha = corona * (1-smooth(6,8,abs(y))) * (1-smooth(8,11,abs(x)))
        alpha = core_alpha + (1-core_alpha)*glow_alpha
        glow_color = mix((255,173,49),(255,248,183),exp(-(radius/2.8)**2))
        color = mix(glow_color,color,core_alpha/max(.0001,alpha))
        # Composite onto the local patch of sky before storing the opaque texture.
        # Foreground scattering then attenuates the disc and corona in depth order.
        sky_ray = unit(add(axis, add(scaled(right, (2*u-1)*extent*11/8/distance),
                                     scaled(up, (1-2*v)*extent/distance))))
        sky_u = atan2(sky_ray[0], -sky_ray[2])/tau + .5
        sky_v = .5 - asin(sky_ray[1])/pi
        background = sky_color(sky_u, sky_v, int(sky_u*1024), int(sky_v*512))
        return tuple(round(value) for value in mix(background, color, alpha))

    axis = direction(SUN_AZIMUTH, SUN_ELEVATION)
    right = unit(cross(axis, (0, 1, 0)))
    up = cross(right, axis)
    distance = SKY_RADIUS * .94
    extent = 8 * distance * sin(SUN_RADIUS)
    center = add(EYE, scaled(axis, distance))
    positions = [add(center, add(scaled(right, x * extent * 11 / 8), scaled(up, y * extent)))
                 for x, y in ((-1, 1), (-1, -1), (1, -1), (1, 1))]
    uv = [(0, 0), (0, 1), (1, 1), (1, 0)]
    triangles = [(0, 1, 2), (0, 2, 3)]
    return ("Solar disc", positions, uv, triangles, image_png(448, 256, 3, paint), False)


def solar_glare():
    def paint(u, v, _column, _row):
        x, y = 2 * u - 1, 2 * v - 1
        radius = sqrt(x * x + y * y)
        core = exp(-((radius / .14) ** 2))
        glow = exp(-((radius / .33) ** 2))
        tail = exp(-((radius / .64) ** 2))
        streak = .72 * exp(-((x/.63)**2 + (y/.014)**2))
        aureole = .35 * core + .21 * glow + .09 * tail
        opacity = (1-(1-aureole)*(1-streak)) * (1-smooth(.75, .99, radius))
        color = mix((255, 157, 61), (255, 246, 195), max(glow, streak))
        return (*map(round, color), round(255 * opacity))

    positions = [(-1, 1, 0), (-1, -1, 0), (1, -1, 0), (1, 1, 0)]
    uv = [(0, 0), (0, 1), (1, 1), (1, 0)]
    triangles = [(0, 1, 2), (0, 2, 3)]
    return ("Solar glare", positions, uv, triangles, image_png(256, 256, 4, paint), True)


def mill_shaft():
    # Local Y follows the light. Soft lateral falloff and a long fading tail
    # keep the edge of the two triangles invisible from either eye.
    def dust(u, v, _column, _row):
        across = 2 * u - 1
        along = 1 - v
        density = exp(-4.6 * across * across) * (1 - smooth(.08, 1., along))
        density *= smooth(0., .035, along) * (1 - smooth(.77, 1., abs(across)))
        return (255, 224, 151, round(160 * density))

    return ("Sunlight through linen", [(-.16,0,0),(.16,0,0),(1,1,0),(-1,1,0)],
            [(0,1),(1,1),(1,0),(0,0)], [(0,1,2),(0,2,3)], image_png(64,128,4,dust), True)


def main():
    ASSETS.mkdir(parents=True, exist_ok=True)
    write_asset("sunset-sky.gltf", "Sunset sky", [sky_shell(), solar_disk()])
    write_asset("mill-shaft.gltf", "Windmill sunlight", [mill_shaft()])
    write_asset("sun-glare.gltf", "Solar glare", [solar_glare()])


if __name__ == "__main__":
    main()
