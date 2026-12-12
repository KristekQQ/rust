"""Bake soft world-space cloud sheets and their matching shadow silhouettes."""

from dataclasses import dataclass
from pathlib import Path
from struct import unpack_from
from subprocess import check_output

from make_sunset import EYE, SUN, image_png

ART = Path(__file__).with_name("art") / "cumulus-sunset.png"


@dataclass(frozen=True)
class CloudSheet:
    name: str
    bounds: tuple[float, float, float, float, float]
    size: tuple[int, int]

    def bake_cloud_shafts(self, colors, alpha):
        """Integrate distant sunlit mist into the existing cloud card at authoring time."""
        from PIL import Image, ImageChops, ImageFilter, ImageMath
        import math

        w, h = self.size
        x0, y0, x1, y1, cloud_z = self.bounds
        sun_x = EYE[0] + (SUN[0] - EYE[0]) * cloud_z / SUN[2]
        sun_y = EYE[1] + (SUN[1] - EYE[1]) * cloud_z / SUN[2]
        u = (sun_x - x0) * w / (x1 - x0)
        v = (y1 - sun_y) * h / (y1 - y0)
        cover = Image.frombytes("L", self.size, bytes(alpha))
        # The soft outer fringe of a cloud can transmit sunlight. Emphasize
        # openings beside dense cloud, where illuminated mist has a dark surround.
        clear = cover.point(lambda a: round(255 * (1 - a / 255) ** 2))
        adjacent = cover.filter(ImageFilter.GaussianBlur(radius=18))
        aperture = ImageChops.multiply(clear, adjacent)
        fluence = Image.new("F", self.size)
        steps = 32
        for i in range(steps):
            f = .48 + .50 * (i + .5) / steps
            # At this eye-ray depth, project back along the central solar ray
            # onto the same cloud silhouette that appears in the texture.
            layer = aperture.transform(self.size, Image.Transform.AFFINE,
                (f, 0, (1-f)*u, 0, f, (1-f)*v), Image.Resampling.BILINEAR)
            weight = math.sin(math.pi * (i + .5) / steps) ** 2
            fluence = ImageMath.lambda_eval(lambda im: im["total"] + im["term"],
                total=fluence, term=layer.convert("F").point(lambda x: x * weight / steps))
        field = fluence.load()
        haze = Image.new("RGBA", self.size)
        pixels = haze.load()
        for row in range(h):
            for col in range(w):
                dx, dy = (col-u)*(x1-x0)/w, (row-v)*(y1-y0)/h
                # A continuous mist bank, fading before any texture boundary.
                envelope = math.exp(-.5*((dx/8.5)**2 + (dy/6.0)**2))
                border = max(0., min(1., min(col,w-1-col,row,h-1-row)/22.))
                # Leave the separately rendered solar core visible through the gap.
                core_distance = min(1., (dx*dx + dy*dy) / 1.8**2)
                core_fade = core_distance**2 * (3 - 2*core_distance)
                opacity = (.09 + .85*core_fade) * (1 - math.exp(-.057 * field[col,row] * envelope * border))
                pixels[col,row] = (255, 227, 173, round(255 * opacity))
        cloud = Image.frombytes("RGBA", self.size, bytes(colors))
        return Image.alpha_composite(cloud, haze).tobytes()

    def pack_surface(self, colors, alpha, shafts):
        x0, y0, x1, y1, z = self.bounds
        width, height = self.size
        if shafts:
            colors = self.bake_cloud_shafts(colors, alpha)
        png = image_png(width, height, 4, lambda _, __, x, y:
                        colors[4 * (y * width + x):4 * (y * width + x + 1)])
        positions = ((x0, y1, z), (x0, y0, z), (x1, y0, z), (x1, y1, z))
        surface = (self.name, positions, ((0, 0), (0, 1), (1, 1), (1, 0)),
                   ((0, 1, 2), (0, 2, 3)), png, True)
        return surface, self.shadow_triangles(alpha)

    def prepare_art(self, art, placements, shafts=False):
        """Composite each puff in world space before deriving any shadow geometry."""
        source, source_w, source_h, left, top, right, bottom = art
        x0, y0, x1, y1, _ = self.bounds
        width, height = self.size
        alpha = bytearray(width * height)
        colors = bytearray((183, 153, 156, 0)) * (width * height)

        for cx, cy, rx, ry, lean, opacity, flip in placements:
            for row in range(height):
                y = y1 - (row + .5) * (y1 - y0) / height
                v = .5 + (cy - y) / (2 * ry)
                if not 0. < v < 1.:
                    continue
                sy = min(source_h - 1, round(top + v * (bottom - top)))
                mid = cx + lean * (y - cy)
                start = max(0, int((mid - rx - x0) * width / (x1 - x0)))
                end = min(width, int((mid + rx - x0) * width / (x1 - x0)) + 1)
                for col in range(start, end):
                    x = x0 + (col + .5) * (x1 - x0) / width
                    u = .5 + (x - mid) / (2 * rx)
                    if not 0. < u < 1.:
                        continue
                    u = 1. - u if flip else u
                    sx = min(source_w - 1, round(left + u * (right - left)))
                    a0 = 4 * (sy * source_w + sx)
                    r, g, b, a = source[a0:a0 + 4]
                    if not a:
                        continue
                    target = row * width + col
                    a_in = (a / 255) * opacity
                    a_base = (alpha[target] / 255) * (1. - a_in)
                    clear = a_in + a_base
                    if not clear:
                        continue
                    dst = 4 * target
                    shade = .89 + .11 * (1. - v)
                    color = [round((a_in * c * shade + a_base * colors[dst + j]) / clear)
                             for j, c in enumerate((r, g, b))]
                    alpha[target] = round(clear * 255)
                    colors[dst:dst + 4] = bytes((*color, alpha[target]))
        return self.pack_surface(colors, alpha, shafts)

    def shadow_triangles(self, alpha):
        x0, y0, x1, y1, z = self.bounds
        width, height = self.size
        # Take the same density field as the visible artwork. Threshold only
        # the substantial cloud bodies and resolve the cutouts with 2×2 taps.
        step = 2
        for row in range(0, height, step):
            covered = []
            for x in range(0, width, step):
                a = sum(alpha[(row + dy) * width + x + dx]
                        for dx in range(step) for dy in range(step))
                covered.append(a >= 4 * 148)
            y_up = y1 - row * (y1 - y0) / height
            y_down = y1 - (row + step) * (y1 - y0) / height
            x = 0
            while x < len(covered):
                if not covered[x]:
                    x += 1
                    continue
                start = x
                while x < len(covered) and covered[x]:
                    x += 1
                a = x0 + start * step * (x1 - x0) / width
                b = x0 + x * step * (x1 - x0) / width
                yield ((a, y_down, z), (b, y_down, z), (b, y_up, z))
                yield ((a, y_down, z), (b, y_up, z), (a, y_up, z))


def read_cloud_art(path):
    with path.open("rb") as file:
        header = file.read(24)
    if header[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{path.name} must be a PNG")
    width, height = unpack_from(">II", header, 16)
    pixels = check_output(["ffmpeg", "-v", "error", "-i", str(path), "-frames:v", "1",
                           "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
    occupied = [i for i in range(width * height) if pixels[4 * i + 3] > 38]
    if not occupied or min(pixels[3::4]) == 255:
        raise ValueError(f"{path.name} needs an alpha channel")
    left = max(0, min(i % width for i in occupied) - 5)
    right = min(width - 1, max(i % width for i in occupied) + 5)
    top = max(0, min(i // width for i in occupied) - 5)
    bottom = min(height - 1, max(i // width for i in occupied) + 5)
    return pixels, width, height, left, top, right, bottom


def prepare_cloud_sheets():
    if not ART.exists():
        raise FileNotFoundError(f"Required cloud source is missing: {ART}")
    art = read_cloud_art(ART)
    low = CloudSheet("Low sunset clouds", (-34., -3., 22., 24., -40.4), (1024, 496))
    high = CloudSheet("Distant cloud layer", (-83., 13., 83., 36., -63.), (1024, 160))
    foreground = (
        (-26.5, 15.41, 5.18, 1.24, .32, .77, True),
        # Place the disc through the organically broken lower-right end
        # of the largest bank. Smaller banks frame the neighboring shafts.
        (-16.00, 12.29, 10.30, 2.80, -.11, .98, False),
        (-10.84, 9.15, 1.94, .58, -.29, .80, True),
        (-7.18, 9.82, 2.45, .90, -.38, .98, True),
        (-4.62, 12.46, 3.62, 1.49, .24, .98, True),
        (-2.22, 10.36, 1.95, .82, .34, .94, False),
        (2.40, 12.95, 3.53, 1.18, .46, .83, False),
    )
    background = (
        (-64., 21.4, 13.1, 2.65, .6, .72, False),
        (-36., 24.0, 8.9, 1.95, -.55, .58, True),
        (-13.5, 30.8, 11.3, 2.46, .33, .64, False),
        (29., 29.6, 8.3, 1.55, .20, .44, True),
        (37., 19.6, 9.95, 2.31, .58, .74, False),
        (64., 23.8, 14.1, 2.18, -.30, .64, True),
    )
    return low.prepare_art(art, foreground, shafts=True), high.prepare_art(art, background)
