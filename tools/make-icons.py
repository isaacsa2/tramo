#!/usr/bin/env python3
"""Draws Tramo's icon, a junction in the shape of a T, in the colours of openOMSI's V2 look.

Writes into assets/icons/app: tramo.svg, tramo-*.png, tramo.ico (Windows), tramo.icns (macOS) and
the pictures of the Windows installer and of the macOS disk image.
Needs Python 3 with Pillow:  pip install pillow
"""
import os

from PIL import Image, ImageDraw, ImageFont

OUT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "icons", "app"))
TOP, BOTTOM, ROAD, LINE = "#2b2d31", "#101113", "#f78034", "#fff4ea"
# (all on a tile of 1024: the road's edges, the fillets where it turns, the dashes)
TILE = 232
BAR = (168, 262, 856, 470)
STEM = (408, 470, 616, 858)
FILLET = 92
DASHES = [(212, 354, 312, 378), (362, 354, 462, 378), (562, 354, 662, 378), (712, 354, 812, 378), (500, 548, 524, 640), (500, 700, 524, 792)]


def svg():
    b, s, f = BAR, STEM, FILLET
    road = (f"M{b[0]} {b[1]}H{b[2]}V{b[3]}H{s[2] + f}A{f} {f} 0 0 0 {s[2]} {b[3] + f}V{s[3]}H{s[0]}V{b[3] + f}"
            f"A{f} {f} 0 0 0 {s[0] - f} {b[3]}H{b[0]}Z")
    dashes = "".join(f'<rect x="{a}" y="{t}" width="{c - a}" height="{d - t}" rx="10"/>' for a, t, c, d in DASHES)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><defs><linearGradient id="g" x2="0" y2="1">'
            f'<stop stop-color="{TOP}"/><stop offset="1" stop-color="{BOTTOM}"/></linearGradient></defs>'
            f'<rect width="1024" height="1024" rx="{TILE}" fill="url(#g)"/><path d="{road}" fill="{ROAD}"/><g fill="{LINE}">{dashes}</g></svg>\n')


def picture(k=4):
    n = 1024 * k
    rgb = lambda h: tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))
    t, b = rgb(TOP), rgb(BOTTOM)
    column = Image.new("RGB", (1, n))
    column.putdata([tuple(round(p + (q - p) * y / n) for p, q in zip(t, b)) for y in range(n)])
    tile = column.resize((n, n)).convert("RGBA")
    d = ImageDraw.Draw(tile)
    box = lambda r: (r[0] * k, r[1] * k, r[2] * k - 1, r[3] * k - 1)
    d.rectangle(box(BAR), fill=ROAD)
    d.rectangle(box(STEM), fill=ROAD)
    y, f = BAR[3], FILLET
    for x, side in ((STEM[0], -1), (STEM[2], 1)):
        corner = Image.new("L", (f * k, f * k), 255)
        ImageDraw.Draw(corner).ellipse((-f * k if side < 0 else 0, 0, f * k if side < 0 else 2 * f * k, 2 * f * k), fill=0)
        tile.paste(rgb(ROAD), ((x - f if side < 0 else x) * k, y * k), corner)
    for r in DASHES:
        d.rounded_rectangle(box(r), radius=10 * k, fill=LINE)
    mask = Image.new("L", (n, n), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, n - 1, n - 1), radius=TILE * k, fill=255)
    tile.putalpha(mask)
    return tile.resize((1024, 1024), Image.LANCZOS)


if __name__ == "__main__":
    with open(os.path.join(OUT, "tramo.svg"), "w") as f:
        f.write(svg())
    big = picture()
    for size in (32, 64, 128, 256, 512):
        big.resize((size, size), Image.LANCZOS).save(os.path.join(OUT, f"tramo-{size}.png"))
    big.save(os.path.join(OUT, "tramo.ico"), sizes=[(s, s) for s in (16, 24, 32, 48, 64, 128, 256)])
    big.save(os.path.join(OUT, "tramo.icns"))
    for name, size, at, side in (("header", (300, 114), (202, 16), 82), ("sidebar", (328, 628), (52, 88), 224)):
        art = Image.new("RGB", size, BOTTOM)
        icon = big.resize((side, side), Image.LANCZOS)
        art.paste(icon, at, icon)
        art.quantize(256).save(os.path.join(OUT, f"installer-{name}.bmp"))
    for k, name in ((1, "dmg-background.png"), (2, "dmg-background@2x.png")):
        art = Image.new("RGB", (540 * k, 400 * k), BOTTOM)
        d = ImageDraw.Draw(art)
        font = ImageFont.truetype(os.path.join(OUT, "..", "..", "fonts", "InterVariable.ttf"), 15 * k)
        d.text((270 * k, 52 * k), "Drag Tramo onto the Applications folder", font=font, fill="#d6d6d8", anchor="mm")
        for x in range(3):
            d.rounded_rectangle(((244 + x * 20) * k, 177 * k, (256 + x * 20) * k, 183 * k), radius=3 * k, fill=ROAD)
        art.save(os.path.join(OUT, name))
