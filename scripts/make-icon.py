#!/usr/bin/env python3
"""Draws the app icon master and builds resources/AppIcon.icns from it."""
import pathlib, subprocess, tempfile
from PIL import Image, ImageDraw
ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "apps/tars" / "resources"
SIZE = 1024
# macOS draws the artwork inside an 824 px box of the 1024 canvas.
ART = 824
SOURCE = OUT / "icon-source.png"


def cut_background(img: Image.Image) -> Image.Image:
    """The source comes from an image model on a near-white sheet; make that sheet transparent."""
    img = img.convert("RGBA")
    px = img.load()
    w, h = img.size
    for y in range(h):
        for x in range(w):
            r, g, b, _ = px[x, y]
            dark = min(r, g, b)
            alpha = 0 if dark >= 235 else 255 if dark <= 150 else int(255 * (235 - dark) / 85)
            px[x, y] = (r, g, b, alpha)
    solid = img.getchannel("A").point(lambda a: 255 if a > 200 else 0).getbbox()
    d = ImageDraw.Draw(img)
    pad = 12
    d.rectangle((0, 0, w, solid[1] - pad), fill=(0, 0, 0, 0))
    d.rectangle((0, solid[3] + pad, w, h), fill=(0, 0, 0, 0))
    d.rectangle((0, 0, solid[0] - pad, h), fill=(0, 0, 0, 0))
    d.rectangle((solid[2] + pad, 0, w, h), fill=(0, 0, 0, 0))
    return img.crop(img.getchannel("A").getbbox())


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
