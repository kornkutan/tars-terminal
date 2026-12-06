#!/usr/bin/env python3
"""Draws the app icon: a macOS style squircle tile, a prompt chevron, and TARS in morse."""
import math, pathlib, subprocess, tempfile
import numpy
from PIL import Image, ImageDraw, ImageFilter

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "apps/tars" / "resources"
SIZE = 1024
# macOS draws the artwork inside an 824 px box of the 1024 canvas.
ART = 824
SS = 4  # supersampling for smooth shapes
# Apple's tile is a squircle: a superellipse with exponent 5 is the usual stand-in.
SQUIRCLE = 5.0

TILE_TOP = (24, 26, 31)
TILE_BOTTOM = (8, 9, 11)
GLYPH_TOP = (255, 255, 255)
GLYPH_BOTTOM = (214, 216, 222)
YELLOW_TOP = (255, 219, 128)
YELLOW_BOTTOM = (240, 166, 34)

# TARS in morse: - .- .-. ...  The prompt is followed by the name.
MORSE_ROWS = ["- .-", ".-. ..."]
ELEMENT_GAP = 0.5  # in dots, between two marks of one letter
LETTER_GAP = 1.4  # in dots, between two letters


def squircle_mask(size: int) -> Image.Image:
    mask = Image.new("L", (size * SS, size * SS), 0)
    a = size * SS / 2
    pts = []
    for i in range(720):
        t = 2 * math.pi * i / 720
        x = a + a * math.copysign(abs(math.cos(t)) ** (2 / SQUIRCLE), math.cos(t)) * 0.998
        y = a + a * math.copysign(abs(math.sin(t)) ** (2 / SQUIRCLE), math.sin(t)) * 0.998
        pts.append((x, y))
    ImageDraw.Draw(mask).polygon(pts, fill=255)
    return mask.resize((size, size), Image.LANCZOS)


def vertical_gradient(width: int, height: int, top, bottom) -> Image.Image:
    img = Image.new("RGBA", (1, height))
    for y in range(height):
        img.putpixel((0, y), tuple(int(a + (b - a) * y / (height - 1)) for a, b in zip(top, bottom)) + (255,))
    return img.resize((width, height))


def radial_glow(size: int, center, radius, strength: float) -> Image.Image:
    yy, xx = numpy.mgrid[0:size, 0:size]
    d = numpy.hypot(xx - center[0], yy - center[1]) / radius
    alpha = numpy.clip(1 - d, 0, 1) ** 2 * 255 * strength
    return Image.fromarray(numpy.dstack([numpy.full((size, size), 255, numpy.uint8)] * 3 + [alpha.astype(numpy.uint8)]), "RGBA")


def tile(size: int) -> Image.Image:
    base = vertical_gradient(size, size, TILE_TOP, TILE_BOTTOM)
    base.alpha_composite(radial_glow(size, (size / 2, -size * 0.15), size * 1.1, 0.16))

    # Fine grain so the dark gradient does not band.
    arr = numpy.array(base).astype(numpy.int16)
    noise = numpy.random.default_rng(7).integers(-2, 3, (size, size, 1))
    arr[..., :3] = numpy.clip(arr[..., :3] + noise, 0, 255)
    base = Image.fromarray(arr.astype(numpy.uint8), "RGBA")

    mask = squircle_mask(size)
    base.putalpha(mask)

    # Light along the top edge and shade along the bottom edge, inside the tile.
    inner = mask.filter(ImageFilter.MinFilter(3))
    edge = Image.fromarray(numpy.clip(numpy.array(mask, numpy.int16) - numpy.array(inner, numpy.int16), 0, 255).astype(numpy.uint8))
    fade_top = Image.linear_gradient("L").resize((size, size)).transpose(Image.Transpose.FLIP_TOP_BOTTOM).point(lambda v: v // 2)
    fade_bottom = Image.linear_gradient("L").resize((size, size)).point(lambda v: v // 2)
    rim = Image.new("RGBA", (size, size), (255, 255, 255, 0))
    rim.putalpha(Image.fromarray((numpy.array(edge, numpy.int16) * numpy.array(fade_top, numpy.int16) // 255).astype(numpy.uint8)))
    shade = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    shade.putalpha(Image.fromarray((numpy.array(edge, numpy.int16) * numpy.array(fade_bottom, numpy.int16) // 255).astype(numpy.uint8)))
    out = Image.alpha_composite(base, shade)
    out.alpha_composite(rim)
    return out


def chevron(height: int, stroke: int) -> Image.Image:
    size = int(height * 0.62)
    img = Image.new("L", (size * SS, height * SS), 0)
    d = ImageDraw.Draw(img)
    r = stroke * SS // 2
    pts = [(r, r), ((size * SS) - r, height * SS // 2), (r, height * SS - r)]
    d.line(pts, fill=255, width=stroke * SS, joint="curve")
    for x, y in pts:
        d.ellipse((x - r, y - r, x + r, y + r), fill=255)
    return img.resize((size, height), Image.LANCZOS)


def units(code: str) -> int:
    # dot = 1, dash = 3
    marks = sum(c in ".-" for c in code)
    return sum(3 if c == "-" else LETTER_GAP if c == " " else 1 for c in code) + ELEMENT_GAP * (marks - 1)


def morse(dot: int) -> Image.Image:
    # Rows are right aligned on a common edge, stacked with a one dot gap.
    width = math.ceil(max(units(code) for code in MORSE_ROWS) * dot)
    height = len(MORSE_ROWS) * 2 * dot - dot
    img = Image.new("L", (width * SS, height * SS), 0)
    d = ImageDraw.Draw(img)
    for ri, code in enumerate(MORSE_ROWS):
        x = width - units(code) * dot
        cy = dot // 2 + ri * 2 * dot
        for c in code:
            if c == " ":
                x += dot * LETTER_GAP
                continue
            length = dot * (3 if c == "-" else 1)
            d.rounded_rectangle((x * SS, (cy - dot // 2) * SS, (x + length) * SS, (cy + dot // 2) * SS), radius=dot * SS // 2, fill=255)
            x += length + dot * ELEMENT_GAP
    return img.resize((width, height), Image.LANCZOS)


def shape(mask: Image.Image, top, bottom) -> Image.Image:
    img = vertical_gradient(mask.width, mask.height, top, bottom)
    img.putalpha(mask)
    return img


def place(art: Image.Image, mask: Image.Image, xy, top, bottom, shadow_blur, shadow_alpha, shadow_drop, clip, glow=None):
    """Put a shape on the tile with a drop shadow for depth, and an optional colored halo."""
    x, y = xy
    w, h = mask.size
    pad = shadow_blur * 3 + ART // 50
    field = Image.new("L", (w + 2 * pad, h + 2 * pad), 0)
    field.paste(mask, (pad, pad))
    field = field.filter(ImageFilter.GaussianBlur(shadow_blur))
    shadow = Image.new("RGBA", field.size, (0, 0, 0, 0))
    shadow.putalpha(field.point(lambda v: v * shadow_alpha // 100))
    art.alpha_composite(shadow, (x - pad, y - pad + shadow_drop))
    if glow:
        color, blur, alpha = glow
        halo = Image.new("RGBA", field.size, color + (0,))
        halo.putalpha(field.filter(ImageFilter.GaussianBlur(blur - shadow_blur)).point(lambda v: v * alpha // 100))
        art.alpha_composite(halo, (x - pad, y - pad))
    art.alpha_composite(shape(mask, top, bottom), (x, y))
    # Shadows and glow may reach past the tile; the tile edge stays clean.
    art.putalpha(clip)


def master() -> Image.Image:
    art = tile(ART)
    tile_mask = art.getchannel("A").copy()
    glyph = chevron(height=int(ART * 0.24), stroke=int(ART * 0.065))
    dots = morse(dot=int(ART * 0.046))
    place(art, glyph, (int(ART * 0.15), int(ART * 0.15)), GLYPH_TOP, GLYPH_BOTTOM, ART // 70, 55, ART // 110, tile_mask)
    place(art, dots, (ART - int(ART * 0.13) - dots.width, int(ART * 0.63)), YELLOW_TOP, YELLOW_BOTTOM, ART // 160, 50, ART // 410, glow=(YELLOW_BOTTOM, ART // 50, 45), clip=tile_mask)

    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    canvas.paste(art, ((SIZE - ART) // 2, (SIZE - ART) // 2))
    return canvas


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    img = master()
    img.save(OUT / "icon.png")
    with tempfile.TemporaryDirectory() as tmp:
        vol = pathlib.Path(tmp) / "AppIcon.iconset"
        vol.mkdir()
        for points in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                name = f"icon_{points}x{points}{'@2x' if scale == 2 else ''}.png"
                img.resize((points * scale, points * scale), Image.LANCZOS).save(vol / name)
        subprocess.run(["iconutil", "-c", "icns", str(vol), "-o", str(OUT / "AppIcon.icns")], check=True)
    print(OUT / "AppIcon.icns")


if __name__ == "__main__":
    main()
