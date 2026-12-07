#!/usr/bin/env python3
"""Trace the approved Pinky two-cue PNG into the runtime's opaque ink meshes.

Requires Pillow, NumPy, contourpy, and Shapely 2.1.2.
Usage: python scripts/trace-pinky-prompts.py artwork/neon-arena/pinky-lettering.png
Pass --preview /tmp/pinky.png to render a side-by-side proof.
"""
import argparse
import math
import struct
from pathlib import Path

import numpy as np
from contourpy import contour_generator
from PIL import Image, ImageDraw
from shapely import constrained_delaunay_triangles
from shapely.geometry import Polygon

FOREGROUND = 132
PINK_RED_GREEN_GAP = 36
PALETTE = ((253, 249, 248), (241, 134, 151))
BACKGROUND = (24, 0, 20)
MAX_COORDINATE = 65535
HEADER = struct.Struct("<4H")
VERTEX = struct.Struct("<2H")
TRIANGLE = struct.Struct("<3HB")
CUES = (("pet", 0.60), ("boost", 0.83))
OUTPUT = Path(__file__).resolve().parents[1] / "games/neon-core/src/art/pinky-prompts"


def trace_cue(rgb, tolerance):
    # Both inks have similar red intensity. The midpoint between their red
    # channel and the dark backdrop interpolates the antialiased boundaries.
    contours = contour_generator(z=rgb[:, :, 0], fill_type="OuterOffset")
    pieces = []
    for points, offsets in zip(*contours.filled(FOREGROUND, 256)):
        outer, *holes = np.split(points, offsets[1:-1])
        original = Polygon(outer, holes)
        if original.area < 3:
            continue
        polygon = original.simplify(tolerance, preserve_topology=True)
        if not polygon.is_valid or len(polygon.interiors) != len(holes):
            raise ValueError("Contour simplification lost an ink boundary")
        sample = original.representative_point()
        red, green, _ = rgb[round(sample.y), round(sample.x)]
        palette = int(red - green >= PINK_RED_GREEN_GAP)
        pieces.append((original.bounds, polygon, palette))
    if not pieces:
        raise ValueError("No foreground ink found in cue")
    return pieces


def pack_cue(pieces):
    bounds = np.array([piece[0] for piece in pieces])
    x, y = bounds[:, :2].min(axis=0)
    right, bottom = bounds[:, 2:].max(axis=0)
    crop_x, crop_y = math.floor(x), math.floor(y)
    width, height = math.ceil(right) - crop_x, math.ceil(bottom) - crop_y
    simplified_bounds = np.array([polygon.bounds for _, polygon, _ in pieces])
    left, top = simplified_bounds[:, :2].min(axis=0)
    right, bottom = simplified_bounds[:, 2:].max(axis=0)
    if (
        min(width, height) <= 0
        or abs(width - (right - left)) > 2
        or abs(height - (bottom - top)) > 2
    ):
        raise ValueError("Simplified ink no longer matches the original crop bounds")

    vertices = {}
    triangles = []
    for _, polygon, palette in pieces:
        for triangle in constrained_delaunay_triangles(polygon).geoms:
            points = [
                (
                    round((px - left) * MAX_COORDINATE / (right - left)),
                    round((bottom - py) * MAX_COORDINATE / (bottom - top)),
                )
                for px, py in list(triangle.exterior.coords)[:3]
            ]
            (ax, ay), (bx, by), (cx, cy) = points
            cross = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax)
            if cross == 0:
                raise ValueError("Triangle became degenerate during quantization")
            if cross < 0:
                points[1], points[2] = points[2], points[1]
            indices = [vertices.setdefault(point, len(vertices)) for point in points]
            triangles.append((*indices, palette))

    data = HEADER.pack(len(vertices), len(triangles), width, height)
    data += b"".join(VERTEX.pack(*point) for point in vertices)
    data += b"".join(TRIANGLE.pack(*triangle) for triangle in triangles)
    return data, (left, top, right, bottom), (crop_x, crop_y)


def fill_pixel_centers(mask, points, palette):
    xs, ys = zip(*points)
    x0, x1 = math.ceil(min(xs)), math.floor(max(xs)) + 1
    y0, y1 = math.ceil(min(ys)), math.floor(max(ys)) + 1
    y, x = np.ogrid[y0:y1, x0:x1]
    inside = np.ones((y1 - y0, x1 - x0), dtype=bool)
    for (ax, ay), (bx, by) in zip(points, (*points[1:], points[0])):
        # Flipping Y into raster coordinates makes the triangles clockwise.
        inside &= (bx - ax) * (y - ay) - (by - ay) * (x - ax) <= 0
    mask[y0:y1, x0:x1][inside] = palette


def rasterize(data, shape, bounds):
    vertex_count, _, _, _ = HEADER.unpack_from(data)
    face_offset = HEADER.size + vertex_count * VERTEX.size
    left, top, right, bottom = bounds
    scale = 4
    vertices = [
        (left + x * (right - left) / MAX_COORDINATE,
         bottom - y * (bottom - top) / MAX_COORDINATE)
        for x, y in VERTEX.iter_unpack(data[HEADER.size:face_offset])
    ]
    height, width = shape
    sample = np.zeros(shape, dtype=np.uint8)
    preview_mask = Image.new("L", (scale * width, scale * height))
    draw = ImageDraw.Draw(preview_mask)
    for a, b, c, palette in TRIANGLE.iter_unpack(data[face_offset:]):
        points = [vertices[a], vertices[b], vertices[c]]
        fill_pixel_centers(sample, points, palette + 1)
        draw.polygon([(round(scale * x), round(scale * y)) for x, y in points], fill=palette + 1)

    palette_image = Image.fromarray(
        np.array((BACKGROUND, *PALETTE), dtype=np.uint8)[np.asarray(preview_mask)]
    )
    preview = palette_image.resize((width, height), Image.Resampling.LANCZOS)
    return sample, preview


def iou(a, b):
    return np.count_nonzero(a & b) / np.count_nonzero(a | b)


def convert_cue(name, rgb, tolerance):
    pieces = trace_cue(rgb, tolerance)
    data, bounds, (crop_x, crop_y) = pack_cue(pieces)
    vertex_count, triangle_count, width, height = HEADER.unpack_from(data)
    raster, preview = rasterize(data, rgb.shape[:2], bounds)
    foreground = rgb[:, :, 0] > FOREGROUND
    pink = foreground & (rgb[:, :, 0] - rgb[:, :, 1] >= PINK_RED_GREEN_GAP)
    silhouette_iou = iou(foreground, raster > 0)
    pink_iou = iou(pink, raster == 2)
    if silhouette_iou < 0.975 or pink_iou < 0.95:
        raise ValueError(f"{name} ink differs from source: silhouette {silhouette_iou:.4f}, pink {pink_iou:.4f}")

    holes = sum(len(polygon.interiors) for _, polygon, _ in pieces)
    print(f"{name}: {width}×{height}, {len(pieces)} pieces, {holes} holes, {vertex_count} vertices, "
          f"{triangle_count} triangles, {len(data)} bytes, mask IoU {silhouette_iou:.4f}, pink IoU {pink_iou:.4f}")
    return data, preview.crop((crop_x, crop_y, crop_x + width, crop_y + height))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Original approved two-cue PNG")
    parser.add_argument("--output", type=Path, default=OUTPUT, help="Directory for pet.ink and boost.ink")
    parser.add_argument("--preview", type=Path, help="Optional side-by-side rendering of the packed meshes")
    parser.add_argument("--praise", action="store_true", help="Trace a single praise cue instead of the two-cue source")
    args = parser.parse_args()

    source = np.asarray(Image.open(args.source).convert("RGB"), dtype=np.int16)
    halves = [source] if args.praise else np.array_split(source, 2, axis=1)
    cues = (("praise", 0.60),) if args.praise else CUES
    converted = {
        name: convert_cue(name, rgb, tolerance)
        for (name, tolerance), rgb in zip(cues, halves)
    }
    args.output.mkdir(parents=True, exist_ok=True)
    for name, (data, _) in converted.items():
        (args.output / f"{name}.ink").write_bytes(data)

    if args.preview:
        previews = [preview for _, preview in converted.values()]
        padding = 20
        image = Image.new("RGB", (sum(p.width for p in previews) + padding * 3,
                                 max(p.height for p in previews) + padding * 2), BACKGROUND)
        x = padding
        for preview in previews:
            image.paste(preview, (x, (image.height - preview.height) // 2))
            x += preview.width + padding
        image.thumbnail((960, 960), Image.Resampling.LANCZOS)
        image.save(args.preview)


if __name__ == "__main__":
    main()
