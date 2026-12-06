#!/usr/bin/env python3
"""Cuts the generated artwork out of its sheet and builds resources/AppIcon.icns."""
import pathlib, subprocess, tempfile
from PIL import Image, ImageDraw, ImageFilter
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "apps/tars" / "resources"
SIZE = 1024
# macOS draws the artwork inside an 824 px box of the 1024 canvas.
ART = 824
SOURCE = OUT / "icon-source.png"


def cut_background(img: Image.Image) -> Image.Image:
    """The source comes from an image model on a near-white sheet: keep the tile, drop the sheet."""
    img = img.convert("RGBA")
    px = img.load()
    w, h = img.size
    for y in range(h):
        for x in range(w):
            r, g, b, _ = px[x, y]
            dark = min(r, g, b)
            alpha = 0 if dark >= 235 else 255 if dark <= 150 else int(255 * (235 - dark) / 85)
            px[x, y] = (r, g, b, alpha)
    alpha = img.getchannel("A")

    # Keep only the blob under the center: stray specks on the sheet are not artwork.
    cell = 8
    coarse = alpha.resize((w // cell, h // cell), Image.BOX).point(lambda a: 1 if a > 128 else 0)
    ImageDraw.floodfill(coarse, (w // cell // 2, h // cell // 2), 2)
    keep = coarse.point(lambda v: 255 if v == 2 else 0).resize((w, h), Image.BILINEAR)
    alpha = Image.composite(alpha, Image.new("L", img.size, 0), keep)

    # Shave the light fringe the sheet leaves on the edge, then soften by one pixel.
    alpha = alpha.filter(ImageFilter.MinFilter(3)).filter(ImageFilter.GaussianBlur(0.7))
    img.putalpha(alpha)
    return img.crop(alpha.getbbox())


def master() -> Image.Image:
    src = cut_background(Image.open(SOURCE))
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    art = src.resize((ART, ART), Image.LANCZOS)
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
        subprocess.run(
            ["iconutil", "-c", "icns", str(vol), "-o", str(OUT / "AppIcon.icns")],
            check=True,
        )
    print(OUT / "AppIcon.icns")


if __name__ == "__main__":
    main()
