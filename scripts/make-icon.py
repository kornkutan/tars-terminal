#!/usr/bin/env python3
"""Draws the app icon master and builds resources/AppIcon.icns from it."""
import pathlib, subprocess, tempfile
from PIL import Image, ImageDraw
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "apps/tars" / "resources"
SIZE = 1024
INSET = 100
BEZEL = (205, 208, 214, 255)
BEZEL_EDGE = (150, 154, 163, 255)
SCREEN_TOP = (27, 31, 40, 255)
SCREEN_BOTTOM = (14, 16, 21, 255)
BODY = (60, 64, 76, 255)
LIGHT = (246, 237, 215, 255)
GLOW = (255, 214, 150, 255)


def master() -> Image.Image:
    from PIL import ImageFilter

    img = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((INSET, INSET, SIZE - INSET, SIZE - INSET), radius=196, fill=BEZEL)
    d.rounded_rectangle((INSET, INSET, SIZE - INSET, SIZE - INSET), radius=196, outline=BEZEL_EDGE, width=5)

    sx0, sy0, sx1, sy1 = INSET + 62, INSET + 62, SIZE - INSET - 62, SIZE - INSET - 62
    screen = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ds = ImageDraw.Draw(screen)
    for y in range(sy0, sy1):
        t = (y - sy0) / (sy1 - sy0)
        ds.line(
            (sx0, y, sx1, y),
            fill=tuple(int(SCREEN_TOP[i] + (SCREEN_BOTTOM[i] - SCREEN_TOP[i]) * t) for i in range(4)),
        )
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((sx0, sy0, sx1, sy1), radius=140, fill=255)
    img.paste(screen, (0, 0), mask)
    d = ImageDraw.Draw(img)

    # TARS as a small mascot in the corner: one block, a light bar for a face.
    bx0, by0, bx1, by1 = 192, 196, 512, 556
    halo = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ImageDraw.Draw(halo).rounded_rectangle(
        (bx0 - 16, by0 - 16, bx1 + 16, by1 + 16), radius=70, fill=GLOW
    )
    img.alpha_composite(halo.filter(ImageFilter.GaussianBlur(30)))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((bx0, by0, bx1, by1), radius=54, fill=BODY)

    fx, fy = bx0 + 92, by0 + 150
    d.line((fx, fy - 62, fx + 78, fy, fx, fy + 62), fill=LIGHT, width=46, joint="curve")
    for px, py in ((fx, fy - 62), (fx + 78, fy), (fx, fy + 62)):
        d.ellipse((px - 20, py - 20, px + 20, py + 20), fill=LIGHT)
    d.rounded_rectangle((bx0 + 186, by0 + 226, bx0 + 300, by0 + 268), radius=13, fill=LIGHT)

    return img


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
        subprocess.run(
            ["iconutil", "-c", "icns", str(vol), "-o", str(OUT / "AppIcon.icns")],
            check=True,
        )
    print(OUT / "AppIcon.icns")


if __name__ == "__main__":
    main()
