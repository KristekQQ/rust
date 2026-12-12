"""Generate the golden birds and two bonus icons from the Hunt assets (Pillow)."""

import argparse
import base64
import io
from itertools import accumulate
import json
import math
from pathlib import Path
import struct

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageStat

from make_bird_flight import uri


ASSETS = Path(__file__).with_name("assets")
BONUS_GRID = 3
BONUS_TIMES = tuple(
    milliseconds / 1000
    for milliseconds in accumulate((100, 80, 70, 70, 80, 90, 90, 80, 80), initial=0)
)


def png_uri(image):
    png = io.BytesIO()
    image.save(png, format="PNG", optimize=True)
    return uri(png.getvalue(), "image/png")


def gold_tile(tile):
    alpha = tile.getchannel("A")
    edge = alpha.filter(ImageFilter.MinFilter(5)).load()
    source = tile.load()
    gold = Image.new("RGBA", tile.size)
    target = gold.load()
    for y in range(tile.height):
        for x in range(tile.width):
            r, g, b, opacity = source[x, y]
            if not opacity:
                continue
            # Preserve the lighting on each feather and the sculpted facial detail.
            value = (0.36 * r + 0.5 * g + 0.14 * b) / 255
            lit = value ** 0.66
            bands = ((x - 0.60 * y) / tile.width + 0.22) % 0.43
            gleam = 0.35 * math.exp(-((bands - 0.18) / 0.036) ** 2) * lit
            rim = (1 - edge[x, y] / 255) * (0.58 - 0.34 * (x + y) / (tile.width + tile.height))
            gold_r = min(255, 42 + 292 * lit + 174 * gleam + 122 * rim)
            gold_g = min(255, 14 + 214 * lit + 200 * gleam + 143 * rim)
            gold_b = min(255, 2 + 67 * lit ** 2 + 138 * gleam + 118 * rim)

            # Retain bright eye whites and some red inside the open beak.
            neutral = max(0, 1 - (max(r, g, b) - min(r, g, b)) / 44)
            eyes = neutral * min(1, max(0, (value - 0.53) / 0.33))
            inner_beak = 0.72 if r > 1.6 * g and b > 0.32 * r else 0
            original = max(eyes, inner_beak)
            target[x, y] = tuple(round(a + (b - a) * original) for a, b in (
                (gold_r, r), (gold_g, g), (gold_b, b),
            )) + (opacity,)
    return gold


def gold_bird(source, species):
    model = json.loads((source / f"{species}.gltf").read_text())
    encoded = model["images"][0]["uri"].split(",", 1)[1]
    with Image.open(io.BytesIO(base64.b64decode(encoded))) as image:
        atlas = image.convert("RGBA")
    columns, rows = (model["extras"][key] for key in ("atlasColumns", "atlasRows"))
    cell_width, cell_height = atlas.width // columns, atlas.height // rows
    for y in range(0, atlas.height, cell_height):
        for x in range(0, atlas.width, cell_width):
            tile = atlas.crop((x, y, x + cell_width, y + cell_height))
            atlas.paste(gold_tile(tile), (x, y))
    model["images"][0]["uri"] = png_uri(atlas)
    model["materials"][0]["name"] += " – gold"
    return model


def ink(canvas, mask, color, blur=0, opacity=1):
    if blur:
        mask = mask.filter(ImageFilter.GaussianBlur(blur))
    if opacity != 1:
        mask = mask.point(lambda value: round(value * opacity))
    layer = Image.new("RGBA", canvas.size, color)
    layer.putalpha(mask)
    canvas.alpha_composite(layer)


def infinity_badge(size):
    badge = Image.new("RGBA", size)
    loop = []
    for step in range(129):
        phase = math.tau * step / 128
        loop.append((size[0] - 61 + 39 * math.cos(phase), 31 + 13 * math.sin(2 * phase)))
    for width, color, blur, opacity in (
        (14, "#00b5ee", 5, 0.6), (14, "#005873", 0, 0.95),
        (10, "#02d9ff", 0, 1), (6, "#8dfcff", 0, 1), (2, "#e7ffff", 0, 1),
    ):
        stroke = Image.new("L", size)
        ImageDraw.Draw(stroke).line(loop, fill=255, width=width, joint="curve")
        ink(badge, stroke, color, blur, opacity)
    return badge


def align_face(pose, reference):
    background = Image.new("RGBA", pose.size, "#252f43")
    gray = Image.alpha_composite(background, pose).convert("L")
    box = (154, 76, 237, 148)
    expected = reference.crop(box)

    def error(offset):
        x, y = offset
        sample = gray.crop((box[0] + x, box[1] + y, box[2] + x, box[3] + y))
        return ImageStat.Stat(ImageChops.difference(expected, sample)).mean[0]

    dx, dy = min(((x, y) for x in range(-24, 25, 3) for y in range(-24, 25, 3)), key=error)
    dx, dy = min(((x, y) for x in range(dx - 2, dx + 3) for y in range(dy - 2, dy + 3)), key=error)
    return pose.transform(pose.size, Image.Transform.AFFINE, (1, 0, dx, 0, 1, dy))


def flex_tail(pose, phase, padding):
    # Protect the painted wings and shoulders. The mesh pulls the tail's eye
    # spots and surrounding barbs together, while the central body stays put.
    wing_pixels = Image.new("L", pose.size)
    wing_pixels.putdata([
        255 if a > 32 and g > 1.1 * r and g > 1.4 * b else 0
        for r, g, b, a in struct.iter_unpack("4B", pose.tobytes())
    ])
    protection = wing_pixels.filter(ImageFilter.MaxFilter(29)).filter(ImageFilter.GaussianBlur(7))
    protected = protection.load()
    width, height = pose.size

    def smoothstep(value):
        value = max(0, min(1, value))
        return value * value * (3 - 2 * value)

    def source_point(x, y):
        local_x = x - padding
        left = smoothstep((150 - local_x) / 88)
        right = smoothstep((local_x - 289) / 78)
        amount = max(left, right) * smoothstep((y - 100) / 55) * smoothstep((325 - y) / 30)
        amount *= 1 - protected[min(x, width - 1), min(y, height - 1)] / 255
        # The outer feathers flex later than the feathers near the base.
        delay = 1.13 + 0.48 * max(left, right)
        bend = phase - delay + (y - 205) * 0.008
        dx = (right - left) * amount * (3 + 15 * math.sin(bend))
        dy = amount * 12 * math.cos(bend)
        return x - dx, y - dy

    mesh = []
    for top in range(0, height, 8):
        bottom = min(top + 8, height)
        for left in range(0, width, 8):
            right = min(left + 8, width)
            box = (left, top, right, bottom)
            quad = (*source_point(left, top), *source_point(left, bottom),
                    *source_point(right, bottom), *source_point(right, top))
            mesh.append((box, quad))
    return pose.transform(pose.size, Image.Transform.MESH, mesh, Image.Resampling.BICUBIC)


def infinity_art():
    with Image.open(ASSETS.parent / "art/sated-bonus-flight-poses.png") as original:
        source = original.convert("RGBA")
    if source.size != (1263, 1246):
        raise ValueError("Unexpected sated bonus flight sheet dimensions")
    pose_width, pose_height = 421, 380
    padding = 16
    reference = source.crop((0, 0, pose_width, pose_height))
    reference_gray = Image.alpha_composite(
        Image.new("RGBA", reference.size, "#252f43"), reference,
    ).convert("L")
    # Fix the face, belly and toes to the first drawing. Leave both shoulders
    # and the full reach of the two painted wings available to the flight poses.
    moving = Image.new("L", reference.size)
    draw = ImageDraw.Draw(moving)
    draw.polygon([(0, 62), (101, 62), (114, 115), (111, 135), (158, 170),
                  (146, 190), (130, 224), (121, 315), (0, 315)], fill=255)
    draw.polygon([(421, 58), (295, 58), (278, 108), (267, 149), (249, 173),
                  (261, 210), (279, 253), (295, 316), (421, 316)], fill=255)
    moving = moving.filter(ImageFilter.GaussianBlur(2))
    badge = infinity_badge((pose_width + 2 * padding, pose_height))
    width, height = 288, 242
    atlas = Image.new("RGBA", (BONUS_GRID * width, BONUS_GRID * height))
    for index in range(BONUS_GRID ** 2):
        row, column = divmod(index, BONUS_GRID)
        x, y = column * pose_width, round(row * source.height / BONUS_GRID)
        flight = source.crop((x, y, x + pose_width, y + pose_height))
        aligned = align_face(flight, reference_gray)
        anchored = Image.composite(aligned, reference, moving)
        alpha = anchored.getchannel("A")
        # Preserve translucent outlines while suppressing isolated low-alpha
        # flecks from the generated sheet's background.
        near_silhouette = alpha.point(lambda value: 255 if value > 35 else 0)
        anchored.putalpha(ImageChops.multiply(alpha, near_silhouette.filter(ImageFilter.MaxFilter(7))))
        pose = Image.new("RGBA", badge.size)
        pose.alpha_composite(anchored, (padding, 0))
        phase = math.tau * BONUS_TIMES[index] / BONUS_TIMES[-1]
        pose = flex_tail(pose, phase, padding)
        pose.alpha_composite(badge)
        content = pose.resize((width - 4, height - 4), Image.Resampling.LANCZOS)
        atlas.paste(content, (column * width + 2, row * height + 2))
    return atlas


def arrow_art():
    size = (448, 448)
    canvas = Image.new("RGBA", size)
    arrow = Image.new("L", size)
    left, right = [], []
    # Sample a tapered cubic shaft and let the broad arrowhead carry the final turn.
    for step in range(33):
        t = step / 32
        u = 1 - t
        x = u ** 3 * 35 + 3 * u * u * t * 149 + 3 * u * t * t * 355 + t ** 3 * 340
        y = u ** 3 * 44 + 3 * u * u * t * 23 + 3 * u * t * t * 101 + t ** 3 * 300
        dx = 3 * (u * u * 114 + 2 * u * t * 206 - t * t * 15)
        dy = 3 * (-u * u * 21 + 2 * u * t * 78 + t * t * 199)
        half = (2 + 26 * t ** 1.3) / math.hypot(dx, dy)
        left.append((x + dy * half, y - dx * half))
        right.append((x - dy * half, y + dx * half))
    ImageDraw.Draw(arrow).polygon(left + [(409, 295), (337, 415), (268, 293)] + right[::-1], fill=255)
    ink(canvas, arrow, "#ff790b", blur=15, opacity=0.72)
    ink(canvas, arrow, "#ffffb5")
    ink(canvas, arrow.filter(ImageFilter.MinFilter(9)), "#ffbd1c")
    ink(canvas, arrow.filter(ImageFilter.MinFilter(17)), "#ff9d0c")
    return canvas.resize((256, 256), Image.Resampling.LANCZOS)


def icon_model(name, image, width, height, *, grid=1):
    x, y = width / 2, height / 2
    binary = bytearray()
    views, accessors = [], []

    def accessor(values, shape, count, *, indices=False, **bounds):
        binary.extend(bytes(-len(binary) % 4))
        offset = len(binary)
        scalar = "H" if indices else "f"
        binary.extend(struct.pack(f"<{len(values)}{scalar}", *values))
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(binary) - offset})
        accessors.append({
            "bufferView": len(views) - 1, "componentType": 5123 if indices else 5126,
            "count": count, "type": shape, **bounds,
        })
        return len(accessors) - 1

    position = accessor((-x, -y, 0, x, -y, 0, x, y, 0, -x, y, 0), "VEC3", 4,
                        min=[-x, -y, 0], max=[x, y, 0])
    normal = accessor((0, 0, 1) * 4, "VEC3", 4)
    triangles = accessor((0, 1, 2, 0, 2, 3), "SCALAR", 6, indices=True)
    frames = grid ** 2
    nodes, meshes = [], []
    for frame in range(frames):
        row, column = divmod(frame, grid)
        left, right = column / grid, (column + 1) / grid
        top, bottom = row / grid, (row + 1) / grid
        uv = accessor((left, bottom, right, bottom, right, top, left, top), "VEC2", 4)
        nodes.append({"mesh": frame, "name": name, "scale": [int(frame == 0)] * 3})
        meshes.append({"primitives": [{
            "attributes": {"POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv},
            "indices": triangles, "material": 0,
        }]})

    model = {
        "asset": {"version": "2.0", "generator": "Slot Birds Hunt gold bonus packer"},
        "extensionsUsed": ["KHR_materials_unlit"],
        "scene": 0,
        "scenes": [{"nodes": list(range(frames))}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": [{
            "extensions": {"KHR_materials_unlit": {}},
            "alphaMode": "BLEND", "doubleSided": True,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0},
        }],
        "samplers": [{"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}],
        "textures": [{"sampler": 0, "source": 0}],
        "images": [{"uri": png_uri(image)}],
        "bufferViews": views,
        "accessors": accessors,
    }
    if frames > 1:
        sequence = (*range(frames), 0)
        times = BONUS_TIMES
        if len(times) != len(sequence):
            raise ValueError("Bonus timing must contain one entry per pose and the loop end")
        time = accessor(times, "SCALAR", len(times), min=[0], max=[times[-1]])
        samplers, channels = [], []
        for frame in range(frames):
            scales = tuple(int(active == frame) for active in sequence for _ in range(3))
            samplers.append({
                "input": time, "output": accessor(scales, "VEC3", len(times)), "interpolation": "STEP",
            })
            channels.append({"sampler": frame, "target": {"node": frame, "path": "scale"}})
        model["animations"] = [{"name": "BASE", "samplers": samplers, "channels": channels}]
    model["buffers"] = [{"byteLength": len(binary), "uri": uri(binary)}]
    return model


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=ASSETS)
    output = parser.parse_args().output
    output.mkdir(parents=True, exist_ok=True)
    models = {f"gold-{species}": gold_bird(ASSETS, species) for species in ("cock", "green")}
    models["ammo-infinity"] = icon_model(
        "Apollo bonus bird – unlimited ammo", infinity_art(), 0.76, 0.64, grid=BONUS_GRID,
    )
    models["reload-arrow"] = icon_model("Reload", arrow_art(), 1, 1)
    for name, model in models.items():
        (output / f"{name}.gltf").write_text(json.dumps(model, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
