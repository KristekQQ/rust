#!/usr/bin/env python3
"""Bake cloud and landscape shadow depths and the rotating sail apertures."""

from array import array
from collections import deque
import math
from pathlib import Path
import struct
import sys

from make_sunset import EYE, SUN, SUN_RADIUS, cross, unit

SRC = Path(__file__).resolve().parent / "src"
SHADOW_WIDTH, SHADOW_HEIGHT = 384, 320
BROAD_WIDTH, BROAD_HEIGHT = 256, 192
# Keep the closest samples on the player side of the moving canvas.
HAZE_BANDS = ((-39., -20., 12), (-20., -11., 24), (-11., -.5, 12))
HAZE_PLANES = [(start + (i + .5) * (end - start) / count, (end - start) / count)
               for start, end, count in HAZE_BANDS for i in range(count)]
BROAD_SLICES = len(HAZE_PLANES)
SAIL_SIZE = 512
TEAR_REACH = 9.0
SAIL_EXTENT = 7.2
SAIL_PLANE_Z = -20.0
SHADOW_RECT = (-8.5, 0.6, 15.0, 10.0)  # x, y, width, height on the sail plane
DEPTH_MIN, DEPTH_MAX = -56.0, 6.0
GROUP = struct.Struct("<6fI")
TRIANGLE = struct.Struct("<9f")


def cover_triangles(path):
    """Decode bounds/count groups of triangles stored as origin and two edges."""
    data = path.read_bytes()
    offset = 0
    while offset < len(data):
        _, _, _, _, _, _, count = GROUP.unpack_from(data, offset)
        offset += GROUP.size
        for _ in range(count):
            x, y, z, dx1, dy1, dz1, dx2, dy2, dz2 = TRIANGLE.unpack_from(data, offset)
            yield ((x, y, z), (x + dx1, y + dy1, z + dz1), (x + dx2, y + dy2, z + dz2))
            offset += TRIANGLE.size


def rasterize(triangle, width, height):
    """Yield row-major texel indices and interpolated depths at sample centers."""
    (ax, ay, za), (bx, by, zb), (cx, cy, zc) = triangle
    abx, aby = bx - ax, by - ay
    acx, acy = cx - ax, cy - ay
    determinant = abx * acy - aby * acx
    if abs(determinant) < 1e-9:
        return
    inv_determinant = 1.0 / determinant
    x_start = max(0, math.ceil(min(ax, bx, cx) - 0.5))
    x_end = min(width - 1, math.floor(max(ax, bx, cx) - 0.5))
    y_start = max(0, math.ceil(min(ay, by, cy) - 0.5))
    y_end = min(height - 1, math.floor(max(ay, by, cy) - 0.5))
    for y in range(y_start, y_end + 1):
        py = y + 0.5 - ay
        for x in range(x_start, x_end + 1):
            px = x + 0.5 - ax
            u = (px * acy - py * acx) * inv_determinant
            v = (abx * py - aby * px) * inv_determinant
            if u >= -1e-9 and v >= -1e-9 and u + v <= 1.0 + 1e-9:
                yield y * width + x, za + u * (zb - za) + v * (zc - za)


def solar_slopes():
    """Equal-weight solar disc quadrature, exact to the second moment."""
    axis = unit(tuple(s - e for s, e in zip(SUN, EYE)))
    right = unit(cross(axis, (0, 1, 0)))
    up = cross(right, axis)
    ring = math.tan(SUN_RADIUS) * math.sqrt(5 / 8)
    offsets = [(0., 0.), (ring, 0.), (0., ring), (-ring, 0.), (0., -ring)]
    for u, v in offsets:
        x, y, z = (a + u * r + v * k for a, r, k in zip(axis, right, up))
        yield x / z, y / z


def broad_radiance(depth_layers, slopes):
    """Single-scattering source: visible solar-disc fraction times local dust."""
    result = bytearray()
    xmin, ymin, width, height = SHADOW_RECT
    base_dx, base_dy = slopes[0]
    depth_scale = 65534 / (DEPTH_MAX - DEPTH_MIN)

    for z, _ in HAZE_PLANES:
        dz = z - SAIL_PLANE_Z
        lower = (z - .07 - DEPTH_MIN) * depth_scale
        upper = (z + .07 - DEPTH_MIN) * depth_scale
        visibility = [0.] * (BROAD_WIDTH * BROAD_HEIGHT)
        for depth, (dx, dy) in zip(depth_layers, slopes):
            offset_x = -dz * (dx - base_dx) / width
            offset_y = -dz * (dy - base_dy) / height
            columns = [math.floor(((x + .5) / BROAD_WIDTH + offset_x) * SHADOW_WIDTH)
                       for x in range(BROAD_WIDTH)]
            for y in range(BROAD_HEIGHT):
                sy = math.floor(((y + .5) / BROAD_HEIGHT + offset_y) * SHADOW_HEIGHT)
                if not 0 <= sy < SHADOW_HEIGHT:
                    continue
                row = sy * SHADOW_WIDTH
                target = y * BROAD_WIDTH
                for x, sx in enumerate(columns):
                    if 0 <= sx < SHADOW_WIDTH:
                        address = 2 * (row + sx)
                        blocker = min(depth[address], depth[address + 1])
                        visibility[target + x] += min(1., max(0., (blocker - lower) / (upper - lower)))

        # Dust drifts a few metres across the sail plane. Its density depends
        # on position in the meadow and is independent of the sun and rotor.
        dust_z = math.exp(-.5 * ((dz - 1.6) / 4.5) ** 2)
        dust_x = [math.exp(-.5 * ((xmin + width * (x + .5) / BROAD_WIDTH
                                  + dz * base_dx + 1.4 - .15 * dz) / 3.8) ** 2)
                  for x in range(BROAD_WIDTH)]
        for y in range(BROAD_HEIGHT):
            world_y = ymin + height * (y + .5) / BROAD_HEIGHT + dz * base_dy
            dust_y = math.exp(-.5 * ((world_y - 3.8) / 2.45) ** 2)
            # Milling dust settles below the crown of the sails. Fade the
            # thin upper edge before it reaches the limits of the baked volume.
            settling = math.exp(-.5 * (max(0., world_y - 5.3) / 1.55) ** 2)
            for x in range(BROAD_WIDTH):
                density = settling * (.025 + .92 * dust_x[x] * dust_y * dust_z)
                result.append(round(255 * density * visibility[y * BROAD_WIDTH + x] / len(slopes)))
    return result


def static_shadow_maps():
    """One depth layer per solar direction, RG = clouds and landscape geometries."""
    models = [
        list(cover_triangles(SRC / "sun-cloud-cover.bin")),
        list(cover_triangles(SRC / "cover.bin")),
    ]
    slopes = list(solar_slopes())
    payload = bytearray(struct.pack("<4f", *SHADOW_RECT))
    payload.extend(b"".join(struct.pack("<2f", *slope) for slope in slopes))
    min_x, min_y, width, height = SHADOW_RECT
    inv_depth_range = 65534.0 / (DEPTH_MAX - DEPTH_MIN)
    depth_layers = []
    for dx, dy in slopes:
        def project(vertex):
            x, y, z = vertex
            distance = SAIL_PLANE_Z - z
            return ((x + distance * dx - min_x) * SHADOW_WIDTH / width,
                    (y + distance * dy - min_y) * SHADOW_HEIGHT / height, z)

        depth = array("H", [65535]) * (2 * SHADOW_WIDTH * SHADOW_HEIGHT)
        for channel, triangles in enumerate(models):
            for triangle in triangles:
                projected = tuple(map(project, triangle))
                for index, z in rasterize(projected, SHADOW_WIDTH, SHADOW_HEIGHT):
                    encoded = max(0, min(65534, round((z - DEPTH_MIN) * inv_depth_range)))
                    address = 2 * index + channel
                    if encoded < depth[address]:
                        depth[address] = encoded
        depth_layers.append(depth)
        if sys.byteorder == "big":
            depth = array("H", depth)
            depth.byteswap()
        payload.extend(depth.tobytes())
    payload.extend(broad_radiance(depth_layers, slopes))
    return payload


def exterior_air(coverage, size):
    """Keep air between blades distinct from enclosed tears in the canvas."""
    exterior = bytearray(size * size)
    frontier = deque()

    def enter(index):
        if not coverage[index] and not exterior[index]:
            exterior[index] = 1
            frontier.append(index)

    for n in range(size):
        enter(n)
        enter((size - 1) * size + n)
        enter(n * size)
        enter(n * size + size - 1)
    while frontier:
        index = frontier.popleft()
        x = index % size
        if x > 0:
            enter(index - 1)
        if x + 1 < size:
            enter(index + 1)
        if index >= size:
            enter(index - size)
        if index + size < len(coverage):
            enter(index + size)
    return exterior


def sail_shadow_map():
    """RG sail coverage = actual cloth/spars, and the same shape with tears filled."""
    sample_size = 2 * SAIL_SIZE
    coverage = bytearray(sample_size * sample_size)
    for triangle in cover_triangles(SRC / "rotor-cover.bin"):
        projected = tuple(
            ((x / SAIL_EXTENT + 0.5) * sample_size,
             (y / SAIL_EXTENT + 0.5) * sample_size, z)
            for x, y, z in triangle
        )
        for index, _ in rasterize(projected, sample_size, sample_size):
            coverage[index] = 1
    exterior = exterior_air(coverage, sample_size)

    output = bytearray(2 * SAIL_SIZE * SAIL_SIZE)
    aperture_points = [[] for _ in range(4)]
    for y in range(SAIL_SIZE):
        top = 2 * y * sample_size
        for x in range(SAIL_SIZE):
            upper = top + 2 * x
            lower = upper + sample_size
            actual = coverage[upper] + coverage[upper + 1] + coverage[lower] + coverage[lower + 1]
            air = exterior[upper] + exterior[upper + 1] + exterior[lower] + exterior[lower + 1]
            target = 2 * (y * SAIL_SIZE + x)
            output[target] = (255 * actual + 2) // 4
            output[target + 1] = (255 * (4 - air) + 2) // 4
            if output[target + 1] > output[target]:
                u = ((x + .5) / SAIL_SIZE - .5) * SAIL_EXTENT
                v = ((y + .5) / SAIL_SIZE - .5) * SAIL_EXTENT
                axis = max(range(4), key=(u, v, -u, -v).__getitem__)
                aperture_points[axis].append(((u, v), (v, -u), (-u, -v), (-v, u))[axis])
    slopes = list(solar_slopes())
    pad = TEAR_REACH * max(math.dist(slopes[0], slope) for slope in slopes)
    pad += SAIL_EXTENT / SAIL_SIZE
    bounds = []
    for points in aperture_points:
        cast_range, cross_range = zip(*points)
        bounds.extend((min(cast_range) - pad, min(cross_range) - pad,
                       max(cast_range) + pad, max(cross_range) + pad))
    # A finite solar disc blurs small apertures with distance. Preserve the
    # area of subpixel tears by filtering the actual and filled masks together.
    chain = bytearray(output)
    size = SAIL_SIZE
    while size > 1:
        half = size // 2
        level = bytearray(2 * half * half)
        for y in range(half):
            for x in range(half):
                src = 4 * y * size + 4 * x
                for c in (0, 1):
                    taps = (src+c, src+c+2, src+c+2*size, src+c+2*size+2)
                    level[2*(y*half+x)+c] = (sum(output[i] for i in taps)+2)//4
        chain.extend(level)
        output, size = level, half
    return struct.pack("<16f", *bounds) + chain


if __name__ == "__main__":
    (SRC / "sun-static.bin").write_bytes(static_shadow_maps())
    (SRC / "sun-sail.bin").write_bytes(sail_shadow_map())
