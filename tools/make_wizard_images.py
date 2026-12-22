"""Draws the installer wizard images (own artwork in the style of the program icon).

Usage: python tools/make_wizard_images.py
Writes packaging/wizard-large-100.bmp, -200.bmp and wizard-small-100.bmp, -200.bmp.
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

OUT = Path(__file__).resolve().parent.parent / "packaging"
FONTS = Path("C:/Windows/Fonts")
DARK, TEAL, BACK = (20, 50, 59), (95, 211, 188), (20, 27, 31)


def icon(size, plate=True):
    """Same motif as the program icon: picture frame corners around a play triangle."""
    k = 4
    s = size * k
    u = s / 120
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    if plate:
        d.rounded_rectangle([0, 0, s - 1, s - 1], radius=27 * u, fill=DARK)

    def line(a, b):
        d.line([(a[0] * u, a[1] * u), (b[0] * u, b[1] * u)], fill=TEAL, width=round(8 * u))
        for x, y in (a, b):
            d.ellipse([(x - 4) * u, (y - 4) * u, (x + 4) * u, (y + 4) * u], fill=TEAL)

    for sx in (0, 1):
        for sy in (0, 1):
            f = lambda x, y: (120 - x if sx else x, 120 - y if sy else y)
            line(f(26, 26), f(26, 46))
            line(f(26, 26), f(46, 26))
    d.polygon([(50 * u, 42 * u), (80 * u, 60 * u), (50 * u, 78 * u)], fill="white")
    return img.resize((size, size), Image.LANCZOS)


def large(k):
    w, h = 164 * k, 314 * k
    img = Image.new("RGB", (w, h), BACK)
    d = ImageDraw.Draw(img)
    # a film strip crossing the picture, its middle picture in the frame
    top, tall = 158 * k, 62 * k
    d.rectangle([0, top, w, top + tall], fill=(34, 46, 52))
    for i in range(-1, 14):
        for y in (top + 4 * k, top + tall - 9 * k):
            d.rounded_rectangle([(i * 13 + 3) * k, y, (i * 13 + 10) * k, y + 5 * k], radius=k, fill=BACK)
    for i, col in enumerate([(52, 74, 82), (72, 128, 122), (52, 74, 82)]):
        x = (-13 + i * 66) * k
        d.rectangle([x, top + 13 * k, x + 58 * k, top + tall - 13 * k], fill=col)
    x0, y0, x1, y1 = 48 * k, top + 7 * k, 116 * k, top + tall - 7 * k
    for sx, x in ((1, x0), (-1, x1)):
        for sy, y in ((1, y0), (-1, y1)):
            d.line([(x + sx * 14 * k, y), (x, y), (x, y + sy * 14 * k)], fill=TEAL, width=4 * k, joint="curve")
    ic = icon(76 * k)
    img.paste(ic, ((w - ic.width) // 2, 40 * k), ic)
    for text, name, size, y, col in [("PlayCraft", "segoeuib.ttf", 21, 244, "white"),
                                     ("Picture by picture", "segoeui.ttf", 11, 274, (170, 188, 192))]:
        f = ImageFont.truetype(str(FONTS / name), size * k)
        d.text(((w - d.textlength(text, font=f)) / 2, y * k), text, font=f, fill=col)
    img.save(OUT / f"wizard-large-{k * 100}.bmp")


def small(k):
    s = 55 * k
    img = Image.new("RGB", (s, s), "white")
    ic = icon(47 * k)
    img.paste(ic, ((s - ic.width) // 2, (s - ic.height) // 2), ic)
    img.save(OUT / f"wizard-small-{k * 100}.bmp")


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    for k in (1, 2):
        large(k)
        small(k)
