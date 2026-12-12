"""Generate a meter-scale arcade blaster, aimed along controller-local -Z."""

from math import cos, pi, sin
from pathlib import Path

from make_meadow import box, quad, subtract, triangle, write_gltf

INK = (27, 47, 68)
RUBBER = (49, 67, 82)
DEEP_CYAN = (18, 112, 146)
CYAN = (34, 197, 213)
ICE = (149, 244, 239)
CREAM = (255, 241, 189)
AMBER = (255, 176, 55)
HONEY = (217, 118, 35)


def chamfered_rectangle(half_width, half_height, bevel):
    x, y, b = half_width, half_height, bevel
    return (
        (-x + b, -y), (x - b, -y), (x, -y + b), (x, y - b),
        (x - b, y), (-x + b, y), (-x, y - b), (-x, -y + b),
    )


def receiver_ring(z, width, height, bevel, y=0):
    return [(x, y + dy, z) for x, dy in chamfered_rectangle(width, height, bevel)]


def grip_ring(y, width, depth, center_z):
    return [(x, y, center_z + dz) for x, dz in chamfered_rectangle(width, depth, .005)]


def circle(z, radius, x=0, y=0, segments=16):
    return [
        (x + radius * cos(i * 2 * pi / segments), y + radius * sin(i * 2 * pi / segments), z)
        for i in range(segments)
    ]


def center(ring):
    return tuple(sum(coordinates) / len(ring) for coordinates in zip(*ring))


def join_rings(first, last, color, *, inside=False, normal=None, light=.20):
    middle = center(first)
    for i, a in enumerate(first):
        j = (i + 1) % len(first)
        b = first[j]
        edge_middle = tuple((u + v) / 2 for u, v in zip(a, b))
        radial = subtract(edge_middle, middle)
        outward = normal or (tuple(-axis for axis in radial) if inside else radial)
        quad(a, b, last[j], last[i], color, outward, light)


def cap(ring, outward, color):
    middle = center(ring)
    for i, point in enumerate(ring):
        triangle(middle, point, ring[(i + 1) % len(ring)], color, outward, .12)


def receiver():
    # Rounded toy-like shell, with a darker aft cap and stepped forward collar.
    sections = [
        (.045, .022, .019, .008, -.003),
        (.038, .029, .025, .009, -.003),
        (.024, .029, .025, .009, -.003),
        (.020, .033, .027, .010, -.003),
        (-.083, .035, .029, .011, -.004),
        (-.107, .032, .024, .009, -.003),
        (-.136, .027, .021, .008, 0),
        (-.146, .024, .019, .007, 0),
    ]
    rings = [receiver_ring(*section) for section in sections]
    for first, last, color in zip(
        rings, rings[1:], (RUBBER, INK, ICE, CYAN, CYAN, DEEP_CYAN, INK)
    ):
        join_rings(first, last, color)
    cap(rings[0], (0, 0, 1), INK)
    cap(rings[-1], (0, 0, -1), INK)

    # A low fin makes the direction legible from above the controller.
    top = [
        receiver_ring(.010, .010, .003, .001, .025),
        receiver_ring(-.013, .013, .006, .002, .027),
        receiver_ring(-.074, .012, .006, .002, .027),
        receiver_ring(-.089, .007, .002, .001, .025),
    ]
    for first, last in zip(top, top[1:]):
        join_rings(first, last, ICE)
    cap(top[0], (0, 0, 1), ICE)
    cap(top[-1], (0, 0, -1), ICE)
    box(0, .033, -.043, .009, .0015, .047, DEEP_CYAN)


def side_panel(side):
    def plate(x, face, color):
        points = [(side * x, y, z) for y, z in face]
        for i in range(1, len(points) - 1):
            triangle(points[0], points[i], points[i + 1], color, (side, 0, 0))

    # The exposed cartridge is framed in dark blue. Its marks mirror on both sides.
    outline = ((-.018, .013), (.014, .004), (.017, -.058),
               (.005, -.092), (-.017, -.079), (-.023, -.013))
    panel_base = [(side * .032, y, z) for y, z in outline]
    panel_face = [(side * .035, y, z) for y, z in outline]
    join_rings(panel_base, panel_face, INK)
    for x, color, face in (
        (.0350, INK, outline),
        (.0355, DEEP_CYAN, ((-.015, .005), (.010, -.003), (.013, -.055),
                            (.003, -.083), (-.013, -.075), (-.018, -.013))),
        (.0360, AMBER, ((-.009, -.007), (.005, -.014), (.005, -.065),
                        (.000, -.074), (-.010, -.070))),
        (.0365, CREAM, ((.001, -.015), (.003, -.017), (.003, -.064),
                        (.000, -.069), (-.002, -.067))),
    ):
        plate(x, face, color)

    for z in (-.021, -.037, -.053):
        plate(.037, ((-.011, z), (.006, z - .004), (.006, z - .007), (-.011, z - .003)), INK)


def grip():
    # Keeps hand mass under the ray and sweeps back towards the palm.
    sections = [
        (-.019, .022, .022, .002),
        (-.037, .020, .022, .005),
        (-.065, .017, .019, .013),
        (-.094, .018, .021, .022),
        (-.101, .021, .024, .024),
        (-.108, .020, .024, .025),
        (-.112, .016, .021, .025),
    ]
    rings = [grip_ring(*section) for section in sections]
    for first, last, color in zip(rings, rings[1:], (DEEP_CYAN, RUBBER, RUBBER, INK, CYAN, DEEP_CYAN)):
        join_rings(first, last, color)
    cap(rings[0], (0, 1, 0), DEEP_CYAN)
    cap(rings[-1], (0, -1, 0), DEEP_CYAN)
    for y, z in ((-.044, .008), (-.055, .010), (-.067, .014), (-.079, .018), (-.090, .021)):
        first = grip_ring(y, .0195, .021, z)
        last = grip_ring(y - .003, .0195, .021, z + .001)
        join_rings(first, last, INK)
        cap(first, (0, 1, 0), INK)
        cap(last, (0, -1, 0), INK)


def muzzle():
    # The orange tip surrounds a recessed cyan cell centered on the aiming axis.
    sections = [
        (-.135, .021), (-.149, .022), (-.151, .018),
        (-.163, .018), (-.166, .022), (-.179, .022),
        (-.182, .024), (-.209, .024), (-.216, .026),
        (-.220, .022),
    ]
    rings = [circle(*section) for section in sections]
    for first, last, color in zip(
        rings, rings[1:], (DEEP_CYAN, INK, AMBER, HONEY, CYAN, DEEP_CYAN, INK, AMBER, CREAM)
    ):
        join_rings(first, last, color)

    rim = circle(-.220, .014)
    recess = circle(-.208, .012)
    cell = circle(-.208, .007)
    join_rings(rings[-1], rim, AMBER, normal=(0, 0, -1))
    join_rings(rim, recess, INK, inside=True)
    join_rings(recess, cell, DEEP_CYAN, normal=(0, 0, -1))
    cap(cell, (0, 0, -1), ICE)

    for side in (-1, 1):
        for z in (-.186, -.195, -.204):
            box(side * .023, -.004, z, .003, .008, .004, ICE)


if __name__ == "__main__":
    receiver()
    grip()
    muzzle()
    for sign in (-1, 1):
        side_panel(sign)
    write_gltf(Path(__file__).with_name("assets") / "blaster.gltf", "Arcade blaster")
