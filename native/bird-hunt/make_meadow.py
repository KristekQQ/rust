"""Build the Slot Birds meadow, windmill sails and cover meshes with Python 3."""

from base64 import b64encode
import json
from math import cos, exp, pi, sin, sqrt
from pathlib import Path
from random import Random
from struct import pack

from make_clouds import prepare_cloud_sheets
from make_sunset import append_textured_surfaces

RNG = Random(428253)
SUN = (-0.78, 0.48, 0.40)
POSITIONS = []
COLORS = []
INDICES = []
VERTICES = {}
GROUND_FACES = []
MILL_HUB = (-1.40, 4.45, -20.0)


def subtract(a, b):
    return tuple(x - y for x, y in zip(a, b))


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0])


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def tint(color, amount):
    return tuple(min(255, max(0, round(channel * amount))) for channel in color)


def mix(a, b, fraction):
    return tuple(round(x + (y - x) * fraction) for x, y in zip(a, b))


def triangle(a, b, c, color, outward=None, light=0.0):
    normal = cross(subtract(b, a), subtract(c, a))
    length = sqrt(dot(normal, normal))
    if length < 1e-8:
        return
    if outward is not None and dot(normal, outward) < 0:
        b, c = c, b
        normal = tuple(-axis for axis in normal)
    if light:
        brightness = 1 - light + light * max(0, dot(normal, SUN) / length)
        color = tint(color, brightness)
    for point in (a, b, c):
        point = tuple(round(axis, 5) for axis in point)
        key = (point, color)
        if key not in VERTICES:
            VERTICES[key] = len(POSITIONS)
            POSITIONS.append(point)
            # glTF vertex colors are linear, while the authoring palette is sRGB.
            COLORS.append(tuple(SRGB_TO_LINEAR[channel] for channel in color) + (255,))
        INDICES.append(VERTICES[key])


def quad(a, b, c, d, color, outward, light=0.0):
    triangle(a, b, c, color, outward, light)
    triangle(a, c, d, color, outward, light)


def box(x, y, z, width, height, depth, color, yaw=0):
    cx, sx = cos(yaw), sin(yaw)

    def point(px, py, pz):
        return (x + px * cx - pz * sx, y + py, z + px * sx + pz * cx)

    a, b, c, d = [point(px * width / 2, 0, pz * depth / 2)
                  for px, pz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    e, f, g, h = [point(px * width / 2, height, pz * depth / 2)
                  for px, pz in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    quad(e, f, g, h, color, (0, 1, 0), .22)
    quad(a, b, f, e, color, (sx, 0, -cx), .22)
    quad(b, c, g, f, color, (cx, 0, sx), .22)
    quad(c, d, h, g, color, (-sx, 0, cx), .22)
    quad(d, a, e, h, color, (-cx, 0, -sx), .22)


def lobe(x, y, z, width, height, depth, color, segments=7, light=.23):
    """An asymmetrical faceted ellipsoid used for foliage, stone and other scenery."""
    lower = []
    upper = []
    phase = RNG.uniform(0, pi)
    for index in range(segments):
        angle = phase + index * 2 * pi / segments
        radius = RNG.uniform(.9, 1.1)
        lower.append((x + width * cos(angle) * radius * .8,
                      y - height * RNG.uniform(.26, .42), z + depth * sin(angle) * radius * .8))
        angle += .28
        upper.append((x + width * cos(angle) * radius,
                      y + height * RNG.uniform(.13, .28), z + depth * sin(angle) * radius))
    top = (x - width * .12, y + height, z + depth * .08)
    bottom = (x + width * .10, y - height * .65, z - depth * .07)
    for index in range(segments):
        end = (index + 1) % segments
        outward = subtract(upper[index], (x, y, z))
        shade = tint(color, RNG.uniform(.95, 1.04))
        triangle(bottom, lower[end], lower[index], shade, (0, -1, 0), light)
        quad(lower[index], lower[end], upper[end], upper[index], shade, outward, light)
        triangle(upper[index], upper[end], top, shade, (0, 1, 0), light)


def terrain_height(x, z):
    distance = -z
    if distance < 14:
        return -.035
    advance = min(1, (distance - 14) / 11)
    hills = 0
    for center_x, center_z, extent_x, extent_z, height in (
        (-24, 32, 17, 13, 3.0), (20, 27, 16, 12, 2.6),
        (-51, 53, 24, 16, 7.6), (46, 51, 19, 17, 6.9),
        (-24, 68, 19, 14, 7.2), (14, 78, 29, 17, 9.8),
        (60, 81, 26, 13, 8.2), (-76, 83, 22, 19, 8.0),
    ):
        hills += height * exp(-((x - center_x) / extent_x) ** 2
                              - ((distance - center_z) / extent_z) ** 2)
    ripples = .33 * sin(x * .30 + z * .17) + .27 * sin(x * .16 - z * .22)
    return -.035 + advance * (hills + ripples)


def grass_color(x, z):
    depth = -z
    greener = (.5 + .5 * sin(x * .24 + z * .11)) * .65
    greener += (.5 + .5 * cos(x * .31 - z * .33)) * .35
    grass = mix((166, 164, 89), (106, 133, 74), greener)
    sky_haze = min(.82, max(0, (depth - 19) / 86))
    return mix(grass, (170, 147, 138), sky_haze)


def ground():
    # Fine polygons where the player can inspect the meadow and wider faces at distance.
    rows = []
    x_coordinates = (-106, -83, -65, -49, -36, -27, -20, -15, -11, -8, -6, -4,
                     -2, 0, 2, 4, 6, 8, 11, 15, 20, 27, 36, 49, 65, 83, 106)
    for row_index, z in enumerate((18, 9, 5, 2, 0, -2, -4, -6, -8, -10, -12, -14,
                                  -17, -20, -23, -27, -31, -36, -42, -49, -57,
                                  -65, -74, -83, -94)):
        row = []
        for column_index, x in enumerate(x_coordinates):
            jitter = 0 if column_index in (0, len(x_coordinates) - 1) else .57
            px = x + RNG.uniform(-jitter, jitter)
            pz = z + (RNG.uniform(-.56, .56) if row_index not in (0, 11, 24) else 0)
            row.append((px, terrain_height(px, pz), pz))
        rows.append(row)
    for near, far in zip(rows, rows[1:]):
        for a, b, c, d in zip(near, near[1:], far[1:], far):
            faces = ((a, b, d), (b, c, d)) if RNG.random() > .5 else ((a, b, c), (a, c, d))
            for face in faces:
                x = sum(point[0] for point in face) / 3
                z = sum(point[2] for point in face) / 3
                shade = tint(grass_color(x, z), RNG.uniform(.966, 1.035))
                triangle(*face, shade, (0, 1, 0), .14)
                GROUND_FACES.append(face)


def surface_height(x, z):
    # Sample the rendered facets so even trees on the coarse distant hills touch ground.
    for a, b, c in GROUND_FACES:
        if not min(a[0], b[0], c[0]) <= x <= max(a[0], b[0], c[0]):
            continue
        if not min(a[2], b[2], c[2]) <= z <= max(a[2], b[2], c[2]):
            continue
        ax, _, az = a
        bx, _, bz = b
        cx, _, cz = c
        area = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz)
        first = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / area
        second = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / area
        third = 1 - first - second
        if min(first, second, third) >= -1e-8:
            return first * a[1] + second * b[1] + third * c[1]
    raise ValueError(f"No terrain at ({x}, {z})")


def contact_shadow(x, z, width, depth, color):
    middle = (x, surface_height(x, z) + .013, z)
    rim = []
    for index in range(10):
        angle = 2 * pi * index / 10
        px = x + width * cos(angle) - .53 * depth * sin(angle)
        pz = z + depth * sin(angle)
        rim.append((px, surface_height(px, pz) + .013, pz))
    for a, b in zip(rim, rim[1:] + rim[:1]):
        triangle(middle, a, b, color, (0, 1, 0))


def path():
    # A narrow farm lane starts beside the player and fades into the meadow at a bend.
    def lane_center(z):
        return -2.55 + .19 * z + 1.4 * sin(z * .21)

    def path_point(edge, z, y):
        width = (.74 + .14 * cos(z * .57)) * min(1, max(.0, (z + 13.5) * .7))
        return (lane_center(z) + edge * width, y, z)

    for left, right, color, height in (
        (-1.23, 1.23, (177, 171, 105), -.032),
        (-1, 1, (191, 167, 113), -.028),
        (-.72, -.31, (209, 183, 135), -.023),
        (.37, .78, (208, 181, 133), -.023),
    ):
        for step in range(42):
            z = 7 - step * .49
            end = z - .49
            shade = tint(color, RNG.uniform(.975, 1.035))
            quad(path_point(left, z, height), path_point(right, z, height),
                 path_point(right, end, height), path_point(left, end, height),
                 shade, (0, 1, 0))
    return lane_center


def deciduous(x, z, scale, palette):
    y = surface_height(x, z) - .09
    contact_shadow(x + .39 * scale, z - .31 * scale, .83 * scale,
                   .43 * scale, tint(grass_color(x, z), .78))
    box(x, y, z, .19 * scale, 1.37 * scale, .22 * scale, (103, 79, 58), .24)
    for dx, dy, dz, width, height, color in (
        (-.44, 1.45, .08, .71, .65, palette[0]),
        (.37, 1.62, -.18, .78, .8, palette[1]),
        (.04, 1.93, .05, .76, .81, palette[2]),
    ):
        lobe(x + dx * scale, y + dy * scale, z + dz * scale,
             width * scale, height * scale, width * scale, color)


def spruce(x, z, scale, color):
    y = surface_height(x, z) - .10
    box(x, y, z, .14 * scale, .67 * scale, .14 * scale, (94, 79, 67), .16)
    phase = RNG.uniform(0, pi)
    for layer, (base, tip, radius) in enumerate(((.4, 1.52, .66), (.92, 2.0, .52), (1.45, 2.58, .39))):
        peak = (x + .06 * scale, y + tip * scale, z - .035 * scale)
        ring = [(x + radius * scale * cos(phase + side * pi / 3),
                 y + base * scale, z + radius * scale * sin(phase + side * pi / 3))
                for side in range(6)]
        for a, b in zip(ring, ring[1:] + ring[:1]):
            shade = tint(color, .93 + layer * .06 + RNG.uniform(-.045, .045))
            outward = ((a[0] + b[0]) / 2 - x, 0, (a[2] + b[2]) / 2 - z)
            triangle(a, b, peak, shade, outward, .23)


def forest():
    beech = ((92, 114, 64), (120, 131, 69), (151, 149, 79))
    orchard = ((87, 112, 75), (111, 130, 79), (146, 149, 89))
    for index, (x, z, scale) in enumerate((
        (-11.2, -13, 1.55), (-14.5, -15, 1.38), (-15.1, -11.9, 1.17),
        (12.3, -12.1, 1.55), (15.6, -16.2, 1.36), (16.8, -12.3, 1.22),
        (4.5, -21, .83), (6.8, -21.7, .86), (9.1, -22.6, .9),
        (-14, -22, 1.1), (-8.2, -23, 1.02), (-6.3, -24, .93),
    )):
        deciduous(x, z, scale, beech if index % 3 else orchard)
    for center_x, center_z, width, count in (
        (-21, -26, 14, 14), (27, -29, 14, 15), (-33, -47, 17, 14),
        (18, -50, 29, 20), (38, -58, 21, 18), (-4, -62, 24, 15),
        (7, -75, 24, 14),
    ):
        fog = min(.82, (-center_z - 18) / 68)
        for _ in range(count):
            x = RNG.uniform(center_x - width / 2, center_x + width / 2)
            z = RNG.uniform(center_z - 5, center_z + 3)
            color = mix((76, 106, 76), (161, 136, 132), fog)
            spruce(x, z, RNG.uniform(.65, 1.42), tint(color, RNG.uniform(.89, 1.13)))


def fence(points):
    wood = (152, 119, 79)
    for (ax, az), (bx, bz) in zip(points, points[1:]):
        dx, dz = bx - ax, bz - az
        length = sqrt(dx * dx + dz * dz)
        along = (dx / length, dz / length)
        crosswise = (-along[1], along[0])
        start_y, end_y = surface_height(ax, az), surface_height(bx, bz)
        plank = tint(wood, RNG.uniform(.91, 1.11))

        def board_point(x, y, z, sign, height):
            return (x + crosswise[0] * sign * .046, y + height,
                    z + crosswise[1] * sign * .046)

        for height in (.35, .71):
            y0, y1 = start_y + height, end_y + height + RNG.uniform(-.08, .04)
            a = board_point(ax, y0, az, -1, 0)
            b = board_point(bx, y1, bz, -1, 0)
            c = board_point(bx, y1, bz, 1, 0)
            d = board_point(ax, y0, az, 1, 0)
            e = board_point(ax, y0, az, -1, .104)
            f = board_point(bx, y1, bz, -1, .104)
            g = board_point(bx, y1, bz, 1, .104)
            h = board_point(ax, y0, az, 1, .104)
            quad(a, b, f, e, plank, (-crosswise[0], 0, -crosswise[1]), .30)
            quad(c, d, h, g, plank, (crosswise[0], 0, crosswise[1]), .30)
            quad(e, f, g, h, plank, (0, 1, 0), .18)
    for x, z in points:
        box(x, surface_height(x, z) - .055, z, .17, .94, .16,
            tint(wood, RNG.uniform(.82, 1.13)), RNG.uniform(-.15, .15))


def barn():
    """Timber-trimmed plaster barn with a genuinely open cock window."""
    x, z, width = 1.95, -10.95, 1.74
    front, back = z + 1.34, z - 1.34
    floor, eave = .17, 2.20
    plaster = (221, 189, 149)
    timber, plank = (103, 61, 42), (149, 97, 61)
    clay, fascia = (166, 86, 65), (129, 71, 54)
    opening, sill, lintel = x + .89, .91, 1.98
    left, right = opening - .56, opening + .56
    door, door_half, door_top = x - .97, .55, 1.82

    box(x, -.105, z, 2 * width + .12, floor + .105, 2.74, (146, 122, 100))
    for face_x in (x - width + .09, x + width - .09):
        box(face_x, floor, z, .18, eave - floor, 2.40, plaster)
    box(x, floor, back + .09, 2 * width, eave - floor, .18, plaster)

    def wall(start, end, low, high):
        box((start + end) / 2, low, front - .09, end - start, high - low, .18, plaster)

    for start, end in ((x - width, door - door_half), (door + door_half, left), (right, x + width)):
        wall(start, end, floor, eave)
    wall(door - door_half, door + door_half, door_top, eave)
    wall(left, right, floor, sill)
    wall(left, right, lintel, eave)
    for side in (-1, 1):
        box(x + side * (width - .055), floor, front + .01, .12, eave - floor, .09, timber)
    box(x, 2.09, front + .015, 2 * width + .09, .115, .10, timber)

    # Recessed jambs, lintel and broad lip keep the window aperture clear.
    box(opening, sill - .096, front - .025, 1.30, .096, .34, (183, 133, 84))
    box(opening, lintel, front - .018, 1.29, .105, .25, timber)
    for side in (-1, 1):
        hinge = opening + side * .60
        box(hinge, sill, front - .035, .081, 1.07, .25, timber)
        yaw = -side * .56
        shutter_x, shutter_z = hinge + side * .169 * cos(yaw), front + .065
        box(shutter_x, sill + .038, shutter_z, .334, .99, .048, (112, 80, 55), yaw)
        for index in range(4):
            offset = (index - 1.5) * .078
            box(shutter_x + offset * cos(yaw), sill + .059,
                shutter_z + offset * sin(yaw) + .030, .070, .947, .016,
                tint(plank, .87 + index * .05), yaw)
        for y in (sill + .19, sill + .83):
            box(shutter_x, y, shutter_z + .053, .31, .049, .021, timber, yaw)
            box(hinge, y + .006, front + .121, .061, .044, .025, (76, 66, 55))
    # This diffuse interior backboard sits behind the bird's flight plane.
    for index in range(7):
        px = opening + (index - 3) * .168
        box(px, sill - .12, front - .74, .167, 1.30, .024,
            tint((117, 83, 58), .77 + .06 * sin(index * 3.8)))

    # Door set back into the old stone sill, with visible Z bracing.
    box(door, floor, front + .046, 1.30, .078, .28, (169, 140, 110))
    for side in (-1, 1):
        box(door + side * .578, floor + .055, front + .019, .09, 1.63, .12, timber)
    box(door, door_top, front + .019, 1.25, .108, .12, timber)
    box(door, floor + .058, front - .064, 1.11, 1.59, .066, timber)
    for index in range(7):
        box(door + (index - 3) * .155, floor + .063, front - .019, .145, 1.58, .03,
            tint(plank, RNG.uniform(.88, 1.12)))
    for y in (.37, 1.53):
        box(door, y, front + .016, 1.08, .075, .043, timber)
    face = front + .042
    quad((door - .47, .43, face), (door - .35, .43, face),
         (door + .47, 1.53, face), (door + .36, 1.53, face), timber, (0, 0, 1))
    box(door + .30, 1.04, front + .038, .13, .04, .035, (201, 143, 70))

    def roof_y(distance):
        return eave + .116 + (width - abs(distance)) * .78

    for side in (-1, 1):
        face = z + side * 1.34
        gable_y = roof_y(0) - .105
        triangle((x - width, eave - .005, face), (x + width, eave - .005, face),
                 (x, gable_y, face), (177, 125, 87), (0, 0, side), .14)
        for index in range(-7, 8):
            dx = index * .196
            box(x + dx, eave + .008, face + side * .016, .028,
                gable_y - eave - abs(dx) * .78, .022, plank)
    box(x, 2.47, front + .043, .43, .40, .045, timber)
    box(x, 2.54, front + .069, .29, .25, .024, (102, 79, 72))

    overhang, roof_depth = width + .25, 1.58
    for side in (-1, 1):
        def roof_point(radial, depth, lift=0):
            return (x + side * radial, roof_y(radial) + lift, z + depth)

        for band in range(7):
            start, end = band * overhang / 7, (band + 1) * overhang / 7
            shade = tint(clay, RNG.uniform(.91, 1.09))
            for tile in range(11):
                low, high = (2 * tile / 11 - 1) * roof_depth, (2 * (tile + 1) / 11 - 1) * roof_depth
                color = tint(shade, 1 + .05 * sin(tile * 2.6 + band * 1.6))
                quad(roof_point(start, low), roof_point(end, low), roof_point(end, high),
                     roof_point(start, high), color, (0, 1, 0), .16)
                quad(roof_point(end - .028, low, .005), roof_point(end, low, .005),
                     roof_point(end, high, .005), roof_point(end - .028, high, .005),
                     tint(color, .79), (0, 1, 0))
        for end in (-1, 1):
            depth = end * roof_depth
            quad(roof_point(0, depth), roof_point(overhang, depth), roof_point(overhang, depth, -.13),
                 roof_point(0, depth, -.13), fascia, (0, 0, end))
        quad(roof_point(0, -roof_depth, -.13), roof_point(0, roof_depth, -.13),
             roof_point(overhang, roof_depth, -.13), roof_point(overhang, -roof_depth, -.13),
             timber, (0, -1, 0))
        quad(roof_point(overhang, -roof_depth), roof_point(overhang, roof_depth),
             roof_point(overhang, roof_depth, -.13), roof_point(overhang, -roof_depth, -.13),
             fascia, (side, 0, 0))
    box(x, roof_y(0) - .043, z, .14, .105, 2 * roof_depth + .035, (175, 87, 63))
    box(x + .64, 2.95, z - .56, .31, .94, .37, (165, 112, 89))
    box(x + .64, 3.86, z - .56, .40, .10, .44, (122, 77, 57))


def foreground_oak():
    # A broad bole at eye level gives the peeking bird real cover.
    x, z = 5.95, -5.8
    def ring(y, radius, dx):
        return [(x+dx+radius*cos(i*pi/4), y, z+radius*.85*sin(i*pi/4)) for i in range(8)]
    rings = [ring(-.09,.70,0), ring(.48,.48,.02), ring(2.58,.42,-.035), ring(3.64,.27,.14)]
    bark = ((89,61,42),(110,77,47),(126,86,54),(98,69,45))
    for low, high in zip(rings,rings[1:]):
        for i in range(8):
            j=(i+1)%8
            quad(low[i],low[j],high[j],high[i],bark[i%4],(low[i][0]-x,0,low[i][2]-z),.16)
    for dx,dy,dz,w,h,color in [(-.65,3.59,.10,.98,.82,(128,132,62)),
            (.62,3.82,-.18,1.13,1.03,(111,123,58)),(-.08,4.25,0,1.25,.97,(155,149,74))]:
        lobe(x+dx,dy,z+dz,w,h,w*.78,color,segments=9)


def straw_bale():
    x,z = -.40,-6.90
    box(x,-.06,z,1.55,1.12,.80,(201,156,67))
    for dx in (-.48,.48):
        box(x+dx,-.045,z,.048,1.122,.812,(136,99,50))
    for i in range(62):
        xx=x+RNG.uniform(-.72,.72)
        yy=RNG.uniform(.04,1.02)
        box(xx, yy,z+.402,RNG.uniform(.035,.11),.012,.009,
            RNG.choice(((224,182,89),(170,127,53),(215,167,72))))


def mill_tower():
    """Tapered timber smock on a stone base with a slate cap."""
    x, hub_y, hub_z = MILL_HUB
    # Keep the entire tapered base behind the rotating canvas plane.
    z = hub_z - 1.62
    y = min(surface_height(x + dx, z + dz) for dx in (-1.6, 0, 1.6)
            for dz in (-1.6, 0, 1.6)) - .20
    stone_top = y + .69
    chest, eave, crown = 2.8, hub_y + .40, hub_y + 1.52
    wood = (157, 102, 61)
    roof = (69, 98, 99)
    trim = (92, 59, 39)

    def ring(height, radius):
        return [(x + radius * cos((i + .5) * pi / 4), height,
                 z + radius * sin((i + .5) * pi / 4)) for i in range(8)]

    def wall(low, high, color, contrast):
        for i, a in enumerate(low):
            j = (i + 1) % 8
            normal = (a[0] + low[j][0] - 2*x, 0, a[2] + low[j][2] - 2*z)
            paint = tint(color, 1 + contrast * sin(i * 3.4))
            if i in (0, 1, 2) and high[i][1] > 2.76 and a[1] < 3.58:
                # The dormer cuts the front three facets of the octagonal tower.
                def edge(k, h):
                    t = (h-low[k][1]) / (high[k][1]-low[k][1])
                    return tuple(u+(v-u)*t for u,v in zip(low[k], high[k]))
                for bottom, top in ((a[1], min(high[i][1], 2.76)),
                                    (max(a[1], 3.58), high[i][1])):
                    if top > bottom:
                        quad(edge(i,bottom), edge(j,bottom), edge(j,top), edge(i,top),
                             paint, normal, .19)
                if i != 1:
                    k = i if i == 0 else j
                    bound = x + (.575 if i == 0 else -.575)
                    def cut(h):
                        u, v = edge(i,h), edge(j,h)
                        t = (bound-u[0])/(v[0]-u[0])
                        return (bound, h, u[2]+t*(v[2]-u[2]))
                    bottom, top = max(a[1],2.76), min(high[i][1],3.58)
                    quad(edge(k,bottom), cut(bottom), cut(top), edge(k,top), paint, normal, .19)
            else:
                quad(a, low[j], high[j], high[i], paint, normal, .19)

    wall(ring(y, 1.62), ring(stone_top, 1.50), (153, 140, 115), .12)
    wall(ring(stone_top, 1.50), ring(stone_top + .12, 1.48), trim, .09)
    wall(ring(stone_top + .12, 1.48), ring(chest, 1.21), wood, .12)
    wall(ring(chest, 1.21), ring(eave, 1.02), wood, .12)
    wall(ring(eave - .05, 1.02), ring(eave + .07, 1.18), trim, .04)
    wall(ring(eave + .07, 1.19), ring(eave + .43, .96), roof, .13)
    wall(ring(eave + .43, .96), ring(crown, .28), roof, .13)
    wall(ring(crown, .28), ring(crown + .17, .04), (84, 113, 111), .12)

    # Add the horizontal board lines and dark upright battens to the front face.
    for i in range(17):
        height = stone_top + .18 + i * (eave - stone_top - .23) / 17
        low_y, low_r, high_y, high_r = ((stone_top + .12, 1.48, chest, 1.21)
            if height < chest else (chest, 1.21, eave, 1.02))
        radius = low_r + (high_r - low_r) * (height - low_y) / (high_y - low_y)
        if 2.73 < height < 3.58:
            continue
        box(x, height, z + radius * cos(pi / 8) + .008,
            radius * 2 * sin(pi / 8) - .025, .027, .024, tint(trim, .91 + .13 * sin(i * 1.7)))
    for side in (-1, 1):
        a = (x + side * .53, stone_top + .12, z + 1.48 * cos(pi / 8) + .031)
        b = (x + side * .38, eave, z + 1.02 * cos(pi / 8) + .031)
        for bottom, top in ((a[1], 2.76), (3.58, b[1])):
            def at(h, offset):
                t = (h-a[1])/(b[1]-a[1])
                return (a[0]+(b[0]-a[0])*t+offset,h,a[2]+(b[2]-a[2])*t)
            quad(at(bottom,0), at(bottom,.084), at(top,.084), at(top,0), trim, (0,0,1))
    door = z + 1.40
    box(x, stone_top - .11, door, .66, 1.02, .13, trim)
    box(x, stone_top - .03, door + .073, .48, .87, .03, (120, 76, 45))
    for dx in (-.13, .02, .16):
        box(x + dx, stone_top, door + .094, .024, .80, .011, trim)
    box(x + .155, stone_top + .34, door + .105, .078, .044, .03, (198, 153, 84))
    for side in (-1, 1):
        box(x+side*.62, 2.72, -20.64, .09, .90, .40, trim)
    for h in (2.68, 3.58):
        box(x, h, -20.64, 1.36, .08, .42, wood)
    box(x, 2.72, -21.50, 1.34, .89, .04, (47,40,36))
    for height, front in ((hub_y, z + 1.08),):
        box(x, height - .25, front, .46, .50, .105, trim)
        box(x, height - .17, front + .056, .30, .34, .035, (47, 61, 57))
    box(x, hub_y - .116, hub_z - .38, .25, .232, .73, trim)


def rotor():
    """Taut linen panels with small, uneven splits in the warp and weft."""
    oak = (100, 67, 46)
    # Keep the outline mostly intact; the light should pass through the cloth.
    outlines = (
        ((.70,.15),(1.16,.56),(1.76,.77),(2.50,.77),(2.61,.65),(2.67,.74),(3.33,.68)),
        ((.73,.15),(1.18,.57),(1.70,.79),(2.25,.78),(2.49,.69),(2.55,.76),(3.35,.64)),
        ((.72,.15),(1.19,.56),(1.76,.75),(2.31,.78),(2.80,.73),(2.94,.62),(3.32,.65)),
        ((.79,.19),(1.18,.54),(1.69,.73),(2.21,.73),(2.53,.66),(2.61,.58),(2.69,.69),(3.32,.62)),
    )
    # Radial center, distance from spar, half length, half width, slope.
    # Clusters alternate with intact linen. None crosses a wooden rib.
    slits = ((1.04,.19,.060,.032,.28),(1.34,.46,.125,.115,-.32),
             (1.58,.51,.052,.026,-.41),(1.87,.23,.114,.119,.44),
             (2.085,.53,.071,.037,-.52),(2.43,.30,.108,.123,.23),
             (2.62,.53,.056,.031,.55),(2.95,.24,.126,.126,-.34),
             (3.176,.45,.073,.062,.29))

    def span(points, x):
        for (x0,lo0,hi0),(x1,lo1,hi1) in zip(points,points[1:]):
            if x0 <= x <= x1:
                t=(x-x0)/(x1-x0)
                return lo0+(lo1-lo0)*t, hi0+(hi1-hi0)*t
        raise ValueError("Missing canvas cross section")

    canvas = ((225, 197, 148), (244, 220, 175), (235, 207, 160))
    for blade in range(4):
        angle = blade * pi / 2

        def tip(radial, lateral, depth):
            return (radial * cos(angle) - lateral * sin(angle),
                    radial * sin(angle) + lateral * cos(angle), depth)

        def panel(u, v, w, q, depth, color):
            points = [tip(*point, depth) for point in (u, v, w, q)]
            quad(*points, color, (0, 0, 1))
            quad(*points, tint(color, .83), (0, 0, -1))

        panel((.04, -.060), (3.52, -.060), (3.52, .068), (.04, .068), .019, oak)
        outline=[(r,.055,h) for r,h in outlines[blade]]
        holes=[]
        for index,(r,y,rx,ry,slope) in enumerate(slits):
            r+=.020*sin(blade*2.1+index)
            y+=.028*sin(blade*1.7+index*.7)
            if blade%2: slope=-slope
            # A narrow point opens into a ragged central slit, then tapers off.
            cut=[]
            for u,lower,upper in [(-1,0,0),(-.49,-.70,.57),(-.16,-.39,1.0),
                                  (.14,-1.,.63),(.53,-.46,.75),(1,0,0)]:
                center=y+u*rx*slope
                cut.append((r+u*rx,center+lower*ry,center+upper*ry))
            holes.append(cut)
        assert all(left[-1][0] < right[0][0] for left, right in zip(holes, holes[1:]))
        breaks=sorted({x for strip in [outline,*holes] for x,_,_ in strip})
        for u,v in zip(breaks,breaks[1:]):
            mid=(u+v)*.5
            inner,edge=span(outline,u)
            next_inner,next_edge=span(outline,v)
            color=canvas[(int(mid*1.8)+blade)%len(canvas)]
            hole=next((cut for cut in holes if cut[0][0]<mid<cut[-1][0]),None)
            if hole:
                low,high=span(hole,u)
                next_low,next_high=span(hole,v)
                panel((u,inner),(v,next_inner),(v,next_low),(u,low),0,color)
                panel((u,high),(v,next_high),(v,next_edge),(u,edge),0,color)
            else:
                panel((u,inner),(v,next_inner),(v,next_edge),(u,edge),0,color)
        for radial, width in ((1.14, .57), (1.69, .78), (2.25, .83), (2.79, .80), (3.34, .71)):
            panel((radial - .025, .025), (radial + .026, .025), (radial + .026, width),
                  (radial - .025, width), .014, oak)
        # An old repair and its little diagonal thread marks on two of the cloths.
        if blade in (0, 2):
            panel((1.25, .17), (1.58, .18), (1.55, .43), (1.23, .38), .008, (200, 167, 119))
            for index in range(5):
                u = 1.26 + index * .061
                panel((u, .193), (u + .019, .193), (u + .038, .219),
                      (u + .021, .219), .012, (142, 110, 76))
    box(0, -.17, .038, .34, .34, .155, (114, 74, 46), pi / 4)
    box(0, -.081, .117, .17, .162, .059, (220, 173, 91), pi / 4)


def export_cover(data, start):
    points = [POSITIONS[i] for i in INDICES[start:]]
    export_cover_points(data, points)


def export_cover_points(data, points):
    lo = [min(p[a] for p in points) for a in range(3)]
    hi = [max(p[a] for p in points) for a in range(3)]
    data += pack('<6fI', *lo, *hi, len(points) // 3)
    for i in range(0, len(points), 3):
        a, b, c = points[i:i + 3]
        data += pack('<9f', *a, *subtract(b, a), *subtract(c, a))


def cover_meshes():
    # Export the exact faces used by the depth buffer, grouped by bounds.
    data = bytearray()
    sunlit_geometry = []
    for make in (barn, foreground_oak, straw_bale, mill_tower):
        start = len(INDICES)
        make()
        export_cover(data, start)
        if make in (barn, mill_tower):
            sunlit_geometry.append(range(start, len(INDICES), 3))
    (Path(__file__).with_name('src')/'cover.bin').write_bytes(data)
    return sunlit_geometry


def paint_sunlit_surfaces(geometry, cloud_triangles):
    """Tint sun-facing roof and cap facets with the same openings as the shafts."""
    from bake_sun_shadows import SHADOW_HEIGHT, SHADOW_RECT, SHADOW_WIDTH, SAIL_PLANE_Z
    from bake_sun_shadows import rasterize, solar_slopes

    width, height = SHADOW_WIDTH, SHADOW_HEIGHT
    x0, y0, size_x, size_y = SHADOW_RECT
    slopes = list(solar_slopes())
    masks = []

    def project(point, slope):
        x, y, z = point
        dx, dy = slope
        return ((x + (SAIL_PLANE_Z - z) * dx - x0) * width / size_x,
                (y + (SAIL_PLANE_Z - z) * dy - y0) * height / size_y, z)

    for slope in slopes:
        mask = bytearray(width * height)
        for points in cloud_triangles:
            triangle = tuple(project(point, slope) for point in points)
            for pixel, _ in rasterize(triangle, width, height):
                mask[pixel] = 1
        masks.append(mask)

    dx, dy = slopes[0]
    sun_direction = (-dx, -dy, -1.)
    ray_length = sqrt(dot(sun_direction, sun_direction))
    light_at_vertex = {}
    for region in geometry:
        for offset in region:
            ids = INDICES[offset:offset + 3]
            a, b, c = (POSITIONS[index] for index in ids)
            normal = cross(subtract(b, a), subtract(c, a))
            incidence = dot(normal, sun_direction) / (sqrt(dot(normal, normal)) * ray_length)
            if incidence <= 0.:
                continue
            for index in ids:
                clear = 0
                for slope, mask in zip(slopes, masks):
                    x, y, _ = project(POSITIONS[index], slope)
                    if 0 <= x < width and 0 <= y < height and not mask[int(y) * width + int(x)]:
                        clear += 1
                gain = incidence * clear / len(slopes)
                light_at_vertex[index] = max(gain, light_at_vertex.get(index, 0.))

    for index, light in light_at_vertex.items():
        r, g, b, a = COLORS[index]
        COLORS[index] = (min(255, round(r + 162 * light)),
                         min(255, round(g + 96 * light)),
                         min(255, round(b + 40 * light)), a)


def grain_fields():
    rng = Random(8713)
    fields = (
        # Near and far edges: z, left, right. Curved swaths stay off the farm lane.
        (-5.0, 2.14, 7.6, -10.3, 2.23, 10.5, 38),
        (-6.8, -9.4, -5.45, -11.6, -12.8, -6.1, 28),
        (-10.8, -.91, 1.05, -18.85, -2.3, 1.8, 37),
        (-14.1, 2.95, 13.3, -30.6, 3.9, 19.5, 57),
        (-15.9, -18.5, -6.0, -30.9, -19.9, -2.9, 48),
    )
    terrain = []
    for a, b, c in GROUND_FACES:
        normal = cross(subtract(b, a), subtract(c, a))
        if normal[1] < 0:
            b, c = c, b
            normal = tuple(-component for component in normal)
        xs, zs = [point[0] for point in (a, b, c)], [point[2] for point in (a, b, c)]
        terrain.append((a, b, c, normal, min(xs), max(xs), min(zs), max(zs)))

    def crop_point(field, u, v):
        near_z, left, right, far_z, far_left, far_right, _ = field
        edge_taper = sin(pi * u) * .66
        x_near = left + u * (right - left)
        x_far = far_left + u * (far_right - far_left)
        x = x_near + (x_far - x_near) * v + sin(pi * v) * .4
        z = near_z + (far_z - near_z) * v + edge_taper
        return (x, surface_height(x, z) + .035, z)

    def plant_strip(corners, shade):
        # Keep gold above every terrain facet instead of bridging hill creases.
        xz = [(point[0], point[2]) for point in corners]
        xs, zs = zip(*xz)
        min_x, max_x, min_z, max_z = min(xs), max(xs), min(zs), max(zs)
        for a, b, c, normal, left, right, far, near in terrain:
            if max_x < left or min_x > right or max_z < far or min_z > near:
                continue
            clipped = xz
            for start, end in ((a, b), (b, c), (c, a)):
                def side(point):
                    return ((end[2] - start[2]) * (point[0] - start[0])
                            - (end[0] - start[0]) * (point[1] - start[2]))

                polygon, clipped = clipped, []
                for p, q in zip(polygon, polygon[1:] + polygon[:1]):
                    before, after = side(p), side(q)
                    if before >= 0:
                        clipped.append(p)
                    if (before >= 0) != (after >= 0):
                        t = before / (before - after)
                        clipped.append((p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])))
            on_ground = [(x, a[1] + .035 - (normal[0] * (x - a[0])
                          + normal[2] * (z - a[2])) / normal[1], z) for x, z in clipped]
            for p, q in zip(on_ground[1:], on_ground[2:]):
                triangle(on_ground[0], p, q, shade, (0, 1, 0))

    def ear(x, y, z, height, scale, angle):
        dx, dz = cos(angle), sin(angle)
        head = tint((230, 186, 86), rng.uniform(.93, 1.15))

        def face(a, b, c, color):
            triangle(a, b, c, color)
            triangle(a, c, b, tint(color, .89))

        for direction in (angle, angle + pi / 2):
            a = (x + .009 * scale * cos(direction), y, z + .009 * scale * sin(direction))
            b = (x - .009 * scale * cos(direction), y, z - .009 * scale * sin(direction))
            c = (x + .09 * scale * dx, y + height, z + .09 * scale * dz)
            face(a, b, c, tint(head, .78))
        for rank in range(4):
            lift = height + rank * .033 * scale
            middle = (x + (.067 + rank * .019) * scale * dx, y + lift, z + (.067 + rank * .019) * scale * dz)
            width = (.046 - rank * .007) * scale
            for side in (-1, 1):
                a = (middle[0] + side * dx * width, middle[1] + .035 * scale,
                     middle[2] + side * dz * width)
                tip = (middle[0] + side * dx * width * 1.22, middle[1] + .086 * scale,
                       middle[2] + side * dz * width * 1.22)
                face(middle, a, tip, tint(head, 1.05 if side < 0 else .93))
                face(middle, tip, (middle[0], middle[1] + .047 * scale, middle[2]), head)

    for field in fields:
        steps = max(7, int((field[0] - field[3]) / .82))
        strips = 11
        colors = ((200, 164, 76), (220, 182, 86), (231, 192, 99), (210, 170, 78))
        for row in range(strips):
            for step in range(steps):
                u, v = row / strips, step / steps
                next_u, next_v = (row + 1) / strips, (step + 1) / steps
                shade = tint(colors[row % len(colors)], rng.uniform(.97, 1.05))
                if row in (0, strips - 1) or step in (0, steps - 1):
                    shade = mix(shade, (166, 170, 87), .34)
                plant_strip([crop_point(field, u, v), crop_point(field, next_u, v),
                             crop_point(field, next_u, next_v), crop_point(field, u, next_v)], shade)
        for _ in range(field[-1]):
            u, v = rng.uniform(.03, .98), rng.uniform(.04, .97)
            x, y, z = crop_point(field, u, v)
            ear(x, y, z, rng.uniform(.26, .52), 1.22 if z < -11 else .91, rng.uniform(0, pi))

    # Defined seed heads at the playable edge, offset from the bird corridor.
    for side, center in ((-1, -2.12), (1, 2.02)):
        for _ in range(14):
            x = center + side * rng.uniform(.04, .55)
            z = rng.uniform(-4.85, -3.35)
            ear(x, surface_height(x, z), z, rng.uniform(.33, .59),
                rng.uniform(.85, 1.12), rng.uniform(0, pi))


def blue_ridge():
    # Bring the ridge inside the sky stage while preserving its angular silhouette.
    for old_z, z, lift, color in ((-109, -75, 3.9, (162, 135, 146)),
                                  (-101, -68, .4, (138, 124, 137))):
        rim = [(-105, 9), (-86, 12), (-73, 17), (-59, 14), (-44, 19), (-32, 15),
               (-21, 13), (-10, 17), (2, 15), (15, 18), (28, 13), (40, 16),
               (57, 21), (70, 16), (90, 12), (108, 15)]
        ratio = z / old_z
        rim = [(x * ratio, 1.58 + (y + lift - 1.58) * ratio) for x, y in rim]
        for i, ((x, y), (next_x, next_y)) in enumerate(zip(rim, rim[1:])):
            shade = tint(color, 1 + .035 * sin(i * 2.8 + z))
            quad((x, -.6, z), (next_x, -.6, z), (next_x, next_y, z),
                 (x, y, z), shade, (0, 0, 1))


def wildflowers(lane_center):
    petal_colors = ((246, 224, 133), (244, 235, 217), (215, 131, 111), (171, 153, 201))
    for index in range(430):
        radius = RNG.uniform(2.6, 3.85) if index < 60 else RNG.uniform(3.9, 12.3)
        angle = RNG.uniform(0, 2 * pi)
        x, z = radius * cos(angle), .85 * radius * sin(angle) - .55
        if z > 5 or (abs(x - lane_center(z)) < 1.1 and z > -13.5):
            continue
        if abs(x) < 2.2 and -3.4 < z < .4:
            continue
        y = surface_height(x, z)
        stalk = RNG.uniform(.09, .25)
        blade = tint((123, 157, 77), RNG.uniform(.88, 1.22))
        for phase in (angle, angle + 1.86):
            dx = .045 * cos(phase)
            dz = .045 * sin(phase)
            a = (x - dx, y, z - dz)
            b = (x + dx, y, z + dz)
            c = (x + 2 * dx, y + stalk * .75, z + 2 * dz)
            triangle(a, b, c, blade)
            triangle(a, c, b, blade)
        if index % 3:
            continue
        petal = petal_colors[(index // 3) % len(petal_colors)]
        middle = (x, y + stalk, z)
        size = RNG.uniform(.035, .072)
        for side in range(5):
            theta = 2 * pi * side / 5 + angle
            tip = (x + .76 * size * cos(theta), y + stalk + .01, z + .76 * size * sin(theta))
            for sign in (-1, 1):
                feather = theta + sign * .56
                rim = (x + size * cos(feather), y + stalk + .027, z + size * sin(feather))
                triangle(middle, rim, tip, tint(petal, .99 + sign * .045), (0, 1, 0))
        triangle((x - size * .23, y + stalk + .005, z + size * .17),
                 (x + size * .23, y + stalk + .005, z + size * .17),
                 (x, y + stalk + .01, z - size * .26), (233, 171, 73), (0, 1, 0))


SRGB_TO_LINEAR = [
    round(255 * (value / 12.92 if value <= .04045 else ((value + .055) / 1.055) ** 2.4))
    for value in (channel / 255 for channel in range(256))
]


def write_gltf(destination, name, surfaces=()):
    positions = b"".join(pack("<3f", *point) for point in POSITIONS)
    colors = b"".join(bytes(color) for color in COLORS)
    assert len(POSITIONS) <= 65536, "Landscape no longer fits 16-bit indices"
    indices = pack(f"<{len(INDICES)}H", *INDICES)
    buffer = bytearray(positions + colors + indices)
    minima = [min(point[axis] for point in POSITIONS) for axis in range(3)]
    maxima = [max(point[axis] for point in POSITIONS) for axis in range(3)]
    gltf = {
        "asset": {"version": "2.0", "generator": "Slot Birds meadow"},
        "extensionsUsed": ["KHR_materials_unlit"],
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0, "name": name}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "COLOR_0": 1}, "indices": 2, "material": 0,
        }]}],
        "materials": [{
            "name": name, "extensions": {"KHR_materials_unlit": {}},
            "pbrMetallicRoughness": {"metallicFactor": 0, "roughnessFactor": 1},
        }],
        "buffers": [],
        "bufferViews": [
            {"buffer": 0, "byteLength": len(positions), "target": 34962},
            {"buffer": 0, "byteOffset": len(positions), "byteLength": len(colors), "target": 34962},
            {"buffer": 0, "byteOffset": len(positions) + len(colors),
             "byteLength": len(indices), "target": 34963},
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": len(POSITIONS),
             "type": "VEC3", "min": minima, "max": maxima},
            {"bufferView": 1, "componentType": 5121, "normalized": True,
             "count": len(COLORS), "type": "VEC4"},
            {"bufferView": 2, "componentType": 5123, "count": len(INDICES), "type": "SCALAR"},
        ],
    }
    if surfaces:
        append_textured_surfaces(gltf, buffer, surfaces)
    gltf["buffers"] = [{
        "byteLength": len(buffer),
        "uri": "data:application/octet-stream;base64," + b64encode(buffer).decode("ascii"),
    }]
    destination.write_text(json.dumps(gltf, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"{destination.name}: {len(POSITIONS):,} vertices, {len(INDICES) // 3:,} triangles")


if __name__ == "__main__":
    ground()
    lane = path()
    forest()
    fence([(-9, -12.1), (-7.5, -12.9), (-5.9, -13.8), (-4.5, -14.35)])
    fence([(4.5, -12.9), (5.8, -12.45), (7.1, -11.7), (8.55, -10.7),
           (9.9, -9.48), (11.3, -8.1)])
    sunlit_geometry = cover_meshes()
    wildflowers(lane)
    surfaces, shadow_layers = zip(*prepare_cloud_sheets())
    cloud_triangles = [triangle for layer in shadow_layers for triangle in layer]
    paint_sunlit_surfaces(sunlit_geometry, cloud_triangles)
    cloud_cover = bytearray()
    export_cover_points(cloud_cover, [point for triangle in cloud_triangles for point in triangle])
    (Path(__file__).with_name('src') / 'sun-cloud-cover.bin').write_bytes(cloud_cover)
    grain_fields()
    blue_ridge()
    asset_dir = Path(__file__).with_name("assets")
    write_gltf(asset_dir / "meadow.gltf", "Sunny Bohemian meadow", surfaces)

    for geometry in (POSITIONS, COLORS, INDICES, VERTICES):
        geometry.clear()
    rotor()
    cover = bytearray()
    export_cover(cover, 0)
    (Path(__file__).with_name("src") / "rotor-cover.bin").write_bytes(cover)
    write_gltf(asset_dir / "sails.gltf", "Windmill sails")

    for geometry in (POSITIONS, COLORS, INDICES, VERTICES):
        geometry.clear()
    # Pivot is supplied at runtime. Both faces are detailed as the leaves swing out.
    for i, tone in enumerate((.92, 1.04, .97, 1.08)):
        box((i-1.5)*.143, -.41, 0, .142, .82, .046, tint((148,71,48), tone))
    for face in (-1, 1):
        for h in (-.27,.20):
            box(0, h, face*.032, .56, .075, .018, (99,56,39))
    write_gltf(asset_dir / "mill-shutter.gltf", "Mill shutter")
