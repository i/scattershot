"""Draws Scattershot's app icon: a seven-blade iris on a graphite tile.

Writes packaging/macos/AppIcon.icns for the app bundle,
crates/app/assets/icon.png, which the app hands to macOS when it runs
outside the bundle, and crates/app/assets/menu-bar.png, the template glyph
for the menu bar. Run from anywhere: python3 tools/app-icon.py
"""

import math
import shutil
import subprocess
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
CANVAS = 1024
SUPERSAMPLE = 4

# Apple's macOS icon grid: an 824 px tile centred on the 1024 px canvas.
TILE = 824
TILE_RADIUS = 185
TILE_TOP = (58, 59, 64)
TILE_BOTTOM = (28, 29, 33)
SHADOW_OFFSET = 12
SHADOW_BLUR = 20
SHADOW_ALPHA = 90

# The iris, in units of a 200-unit tile.
UNIT = TILE / 200
RIM_RADIUS = 78
BLADE_RADIUS = 72
OPENING_RADIUS = 22
SEAM_WIDTH = 1.4
INK = (20, 21, 24)
BLADES = 7
REPEATED = [(255, 94, 87), (255, 159, 28), (255, 210, 63)]
SINGLE = (47, 123, 255)
# Where the single blade sits, in screen degrees: 0 is right, -90 is up.
SINGLE_ANGLE = -45

ICONSET_SIZES = [16, 32, 128, 256, 512]

# The menu bar glyph, in pixels at 2x: a 16 pt iris in a 22 pt bar.
GLYPH_CANVAS = 44
GLYPH_RADIUS = 16
GLYPH_SEAM = 1.6


def opening_corners(rotation):
    step = 360 / BLADES
    return [
        (
            OPENING_RADIUS * math.cos(math.radians(rotation + step * index)),
            OPENING_RADIUS * math.sin(math.radians(rotation + step * index)),
        )
        for index in range(BLADES)
    ]


def to_rim(start, through):
    """Where the ray from `start` through `through` leaves the blade circle."""
    dx, dy = through[0] - start[0], through[1] - start[1]
    a = dx * dx + dy * dy
    b = 2 * (through[0] * dx + through[1] * dy)
    c = through[0] ** 2 + through[1] ** 2 - BLADE_RADIUS**2
    t = (-b + math.sqrt(b * b - 4 * a * c)) / (2 * a)
    return (through[0] + t * dx, through[1] + t * dy)


def blades(rotation):
    """Each blade as a closed outline around the origin, clockwise on screen.

    A blade runs from one corner of the opening, along the next side of the
    opening out to the rim, and back along the rim.
    """
    corners = opening_corners(rotation)
    outlines = []
    for index in range(BLADES):
        corner = corners[(index + 1) % BLADES]
        start = to_rim(corner, corners[index])
        end = to_rim(corners[(index + 2) % BLADES], corner)
        first = math.atan2(start[1], start[0])
        last = math.atan2(end[1], end[0])
        if last < first:
            last += math.tau
        arc = [
            (
                BLADE_RADIUS * math.cos(first + (last - first) * step / 64),
                BLADE_RADIUS * math.sin(first + (last - first) * step / 64),
            )
            for step in range(65)
        ]
        outlines.append([corner, *arc])
    return outlines


def centre_angle(outline):
    x = sum(point[0] for point in outline) / len(outline)
    y = sum(point[1] for point in outline) / len(outline)
    return math.degrees(math.atan2(y, x))


def rotation_for_single():
    # The last blade carries the single colour; turning the iris turns it
    # by the same angle.
    return SINGLE_ANGLE - centre_angle(blades(0)[-1])


def tile_mask(scale):
    mask = Image.new("L", (CANVAS * scale, CANVAS * scale), 0)
    inset = (CANVAS - TILE) // 2 * scale
    ImageDraw.Draw(mask).rounded_rectangle(
        (inset, inset, (CANVAS * scale) - inset - 1, (CANVAS * scale) - inset - 1),
        radius=TILE_RADIUS * scale,
        fill=255,
    )
    return mask


def gradient(scale):
    size = CANVAS * scale
    inset = (CANVAS - TILE) // 2 * scale
    column = Image.new("RGB", (1, size))
    for y in range(size):
        t = min(max((y - inset) / (TILE * scale), 0.0), 1.0)
        column.putpixel(
            (0, y), tuple(round(a + (b - a) * t) for a, b in zip(TILE_TOP, TILE_BOTTOM))
        )
    return column.resize((size, size))


def draw_master():
    scale = SUPERSAMPLE
    size = CANVAS * scale
    centre = size / 2

    def place(point):
        return (centre + point[0] * UNIT * scale, centre + point[1] * UNIT * scale)

    mask = tile_mask(scale)
    shadow = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    shadow.putalpha(mask.point(lambda value: value * SHADOW_ALPHA // 255))
    shadow = shadow.transform(
        shadow.size,
        Image.AFFINE,
        (1, 0, 0, 0, 1, -SHADOW_OFFSET * scale),
    ).filter(ImageFilter.GaussianBlur(SHADOW_BLUR * scale))

    icon = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    icon.alpha_composite(shadow)
    tile = gradient(scale).convert("RGBA")
    tile.putalpha(mask)
    icon.alpha_composite(tile)

    draw = ImageDraw.Draw(icon)
    rim = RIM_RADIUS * UNIT * scale
    draw.ellipse((centre - rim, centre - rim, centre + rim, centre + rim), fill=INK)
    rotation = rotation_for_single()
    colours = REPEATED + REPEATED + [SINGLE]
    seam = round(SEAM_WIDTH * UNIT * scale)
    for outline, colour in zip(blades(rotation), colours):
        points = [place(point) for point in outline]
        draw.polygon(points, fill=colour)
        draw.line([*points, points[0]], fill=INK, width=seam, joint="curve")
    draw.polygon([place(point) for point in opening_corners(rotation)], fill=INK)
    return icon.resize((CANVAS, CANVAS), Image.LANCZOS)


def draw_menu_glyph():
    """The iris in black on transparent; macOS tints it by its alpha alone.

    Seams and the opening are cut out, so the blades read at 16 pt.
    """
    scale = 8
    size = GLYPH_CANVAS * scale
    centre = size / 2
    unit = GLYPH_RADIUS / BLADE_RADIUS * scale

    def place(point):
        return (centre + point[0] * unit, centre + point[1] * unit)

    glyph = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(glyph)
    rotation = rotation_for_single()
    clear = (0, 0, 0, 0)
    for outline in blades(rotation):
        draw.polygon([place(point) for point in outline], fill=(0, 0, 0, 255))
    seam = round(GLYPH_SEAM * scale)
    for outline in blades(rotation):
        # Only the straight edges between blades; the rim stays solid.
        draw.line([place(outline[0]), place(outline[1])], fill=clear, width=seam)
    draw.polygon([place(point) for point in opening_corners(rotation)], fill=clear)
    return glyph.resize((GLYPH_CANVAS, GLYPH_CANVAS), Image.LANCZOS)


def write_icns(master, destination):
    with tempfile.TemporaryDirectory() as directory:
        iconset = Path(directory) / "AppIcon.iconset"
        iconset.mkdir()
        for size in ICONSET_SIZES:
            master.resize((size, size), Image.LANCZOS).save(iconset / f"icon_{size}x{size}.png")
            master.resize((size * 2, size * 2), Image.LANCZOS).save(
                iconset / f"icon_{size}x{size}@2x.png"
            )
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(destination)], check=True)


def main():
    if shutil.which("iconutil") is None:
        raise SystemExit("app-icon.py needs macOS's iconutil to build the .icns.")
    master = draw_master()
    png = ROOT / "crates/app/assets/icon.png"
    png.parent.mkdir(parents=True, exist_ok=True)
    master.resize((512, 512), Image.LANCZOS).save(png, optimize=True)
    write_icns(master, ROOT / "packaging/macos/AppIcon.icns")
    draw_menu_glyph().save(ROOT / "crates/app/assets/menu-bar.png", optimize=True)
    print("wrote the app icon, its .icns and the menu bar glyph")


if __name__ == "__main__":
    main()
