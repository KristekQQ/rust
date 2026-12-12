"""Build Hunt glTFs from the existing Neon Slot Birds atlas directory (Pillow)."""

import argparse
import base64
import io
import json
from pathlib import Path
import struct

from PIL import Image


SPECIES = ("blue", "duck", "cock", "green", "pistachio", "flight")
GRID = 4
FRAMES = GRID * GRID
CELL = 192
GUTTER = 2
FLAP = (0, 0, 1, 2, 2, 2, 3, 3) * 2
# Duck's third drawing is horizontal. Walk back through it from the downstroke.
DUCK_FLAP = (0, 1, 2, 3, 3, 2, 1, 0) * 2


def uri(payload, mime="application/octet-stream"):
    return f"data:{mime};base64,{base64.b64encode(payload).decode('ascii')}"


def flight_tiles(source, species):
    with Image.open(source / f"slot-bird-{species}.png") as image:
        atlas = image.convert("RGBA")
    is_vulture = species == "flight"
    if is_vulture:
        # The upper 1280 square contains the original 16 shadow-cleaned FLY poses.
        if atlas.size != (1280, 2534):
            raise ValueError(f"Unexpected vulture atlas dimensions: {atlas.size}")
        atlas = atlas.crop((0, 0, 1280, 1280))
    elif atlas.size != (1254, 1254):
        raise ValueError(f"Unexpected {species} atlas dimensions: {atlas.size}")

    step = atlas.width / GRID
    poses = []
    for index in range(FRAMES if is_vulture else GRID):
        x, y = index % GRID * step, index // GRID * step
        # A clear gutter keeps bilinear atlas sampling inside the current pose.
        tile = Image.new("RGBA", (CELL, CELL))
        pose = atlas.crop((round(x), round(y), round(x + step), round(y + step)))
        pose = pose.resize((CELL - GUTTER * 2,) * 2, Image.Resampling.LANCZOS)
        tile.paste(pose, (GUTTER, GUTTER))
        poses.append(tile)
    sequence = tuple(range(FRAMES)) if is_vulture else DUCK_FLAP if species == "duck" else FLAP
    return poses, sequence


def make_model(source, species):
    poses, sequence = flight_tiles(source, species)
    atlas = Image.new("RGBA", (GRID * CELL, GRID * CELL))
    for frame, pose in enumerate(sequence):
        atlas.paste(poses[pose], (frame % GRID * CELL, frame // GRID * CELL))
    png = io.BytesIO()
    atlas.save(png, format="PNG", optimize=True)

    binary = bytearray()
    views, accessors = [], []

    def accessor(values, shape, count, *, indices=False, **bounds):
        binary.extend(bytes(-len(binary) % 4))
        offset = len(binary)
        binary.extend(struct.pack(f"<{len(values)}{'H' if indices else 'f'}", *values))
        views.append({"buffer": 0, "byteOffset": offset, "byteLength": len(binary) - offset})
        accessors.append({
            "bufferView": len(views) - 1, "componentType": 5123 if indices else 5126,
            "count": count, "type": shape, **bounds,
        })
        return len(accessors) - 1

    position = accessor(
        (-.5, -.5, 0, .5, -.5, 0, .5, .5, 0, -.5, .5, 0), "VEC3", 4,
        min=[-.5, -.5, 0], max=[.5, .5, 0],
    )
    normal = accessor((0, 0, 1) * 4, "VEC3", 4)
    triangles = accessor((0, 1, 2, 0, 2, 3), "SCALAR", 6, indices=True)
    time = accessor(tuple(i / FRAMES for i in range(FRAMES + 1)), "SCALAR", FRAMES + 1,
                    min=[0], max=[1])

    meshes, nodes, samplers, channels = [], [], [], []
    for pose in range(len(poses)):
        # Repeated poses can use the first occurrence in the texture. The
        # duplicated cells still let native ray hits use the direct frame index.
        cell = sequence.index(pose)
        left, top = (cell % GRID) / GRID, (cell // GRID) / GRID
        right, bottom = left + 1 / GRID, top + 1 / GRID
        texcoord = accessor((left, bottom, right, bottom, right, top, left, top), "VEC2", 4)
        meshes.append({"primitives": [{
            "attributes": {"POSITION": position, "NORMAL": normal, "TEXCOORD_0": texcoord},
            "indices": triangles, "material": 0,
        }]})
        nodes.append({"mesh": pose, "scale": [int(pose == sequence[0])] * 3})
        scales = tuple(int(active == pose) for active in (*sequence, sequence[0]) for _ in range(3))
        samplers.append({
            "input": time, "output": accessor(scales, "VEC3", FRAMES + 1), "interpolation": "STEP",
        })
        channels.append({"sampler": pose, "target": {"node": pose, "path": "scale"}})

    return {
        "asset": {"version": "2.0", "generator": "Slot Birds Hunt flight atlas packer"},
        "extensionsUsed": ["KHR_materials_unlit"],
        "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes, "meshes": meshes,
        "animations": [{"name": "Flight", "samplers": samplers, "channels": channels}],
        "materials": [{
            "name": f"Apollo Slot Birds – {species}", "extensions": {"KHR_materials_unlit": {}},
            "alphaMode": "MASK", "alphaCutoff": .25, "doubleSided": True,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}, "metallicFactor": 0},
        }],
        "samplers": [{"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}],
        "textures": [{"sampler": 0, "source": 0}],
        "images": [{"uri": uri(png.getvalue(), "image/png")}],
        "buffers": [{"uri": uri(binary), "byteLength": len(binary)}],
        "bufferViews": views, "accessors": accessors,
        "extras": {
            "atlasColumns": GRID, "atlasRows": GRID, "atlasFrames": FRAMES,
            "animationProvenance": (
                "Original Apollo vulture FLY poses with the exterior drop shadow removed."
                if species == "flight" else
                "Front wing poses from the existing Neon flight adaptations of Apollo characters."
            ),
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Directory containing the six Neon slot-bird PNG atlases")
    parser.add_argument("--output", type=Path, default=Path(__file__).with_name("assets"))
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    for species in SPECIES:
        model = make_model(args.source, species)
        (args.output / f"{species}.gltf").write_text(json.dumps(model, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
