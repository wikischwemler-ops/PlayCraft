"""Draws the animated "How PlayCraft works" page of the installer (own artwork).

Usage: python tools/make_howto_frames.py
Writes packaging/howto/frame-000.bmp ... and frames.iss for packaging/playcraft.iss.
"""
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT = Path(__file__).resolve().parent.parent / "packaging" / "howto"
W, H, VIEW = 480, 250, 205  # below VIEW is the caption
K = 2  # drawn larger, then reduced
TEAL, BAR, LINE = (95, 211, 188), (24, 32, 36), (70, 86, 92)
PIC = (0, 0, 480, 165)


def font(name, size):
    return ImageFont.truetype(f"C:/Windows/Fonts/{name}", size * K)


CAP, NUM, SMALL = font("segoeuib.ttf", 14), font("segoeuib.ttf", 13), font("segoeui.ttf", 11)


def ease(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)


class Pen:
    """Drawing in units of the finished picture."""

    def __init__(self):
        self.img = Image.new("RGB", (W * K, H * K), BAR)
        self.d = ImageDraw.Draw(self.img)

    def box(self, r, fill, radius=0):
        self.d.rounded_rectangle([v * K for v in r], radius=radius * K, fill=fill)

    def poly(self, pts, fill):
        self.d.polygon([(x * K, y * K) for x, y in pts], fill=fill)

    def dot(self, x, y, r, fill):
        self.d.ellipse([(x - r) * K, (y - r) * K, (x + r) * K, (y + r) * K], fill=fill)

    def text(self, x, y, t, f, fill, mid=False):
        if mid:
            x -= self.d.textlength(t, font=f) / 2 / K
        self.d.text((x * K, y * K), t, font=f, fill=fill)


def film(p, t, zoom=1.0, at=(300, 95), right=480):
    """A sail boat, `t` moves it; zoomed around `at`."""
    f = lambda x, y: (at[0] + (x - at[0]) * zoom, at[1] + (y - at[1]) * zoom)
    p.box((0, 0, right, 165), (242, 186, 134))
    p.box((0, 0, right, 60), (120, 130, 160))
    p.dot(*f(380, 70), 26 * zoom, (255, 230, 170))
    x = 90 + t * 260
    y = 112 + 3 * np.sin(t * 25)
    p.poly([f(x - 30, y), f(x + 30, y), f(x + 20, y + 16), f(x - 20, y + 16)], (150, 60, 48))
    p.poly([f(x + 2, y - 4), f(x + 2, y - 62), f(x + 28, y - 4)], (250, 244, 230))
    p.poly([f(x - 2, y - 4), f(x - 2, y - 50), f(x - 20, y - 4)], (230, 210, 186))
    p.box((0, min(164, f(0, 124)[1]), right, 165), (40, 84, 112))


def bar(p, t, playing, speed=0.5):
    p.box((0, 165, 480, VIEW), BAR)
    p.box((14, 172, 466, 175), LINE, 1)
    p.box((14, 172, 14 + 452 * t, 175), TEAL, 1)
    p.dot(14 + 452 * t, 173.5, 5, "white")
    p.box((228, 180, 252, 203), TEAL, 6)
    if playing:
        p.box((235, 186, 238, 197), BAR)
        p.box((242, 186, 245, 197), BAR)
    else:
        p.poly([(236, 185), (236, 198), (246, 191.5)], BAR)
    p.text(16, 184, "Speed", SMALL, (220, 228, 230))
    p.box((54, 191, 144, 193), LINE, 1)
    p.box((54, 191, 54 + 90 * speed, 193), TEAL, 1)
    p.dot(54 + 90 * speed, 192, 5, "white")


def mouse(p, x, y, wheel=None):
    """A mouse with a turning wheel."""
    p.box((x - 17, y - 25, x + 17, y + 27), (248, 250, 250), 16)
    p.box((x - 4, y - 17, x + 4, y - 1), (60, 74, 80), 4)
    if wheel is not None:
        for i in range(-1, 3):
            yy = y - 17 + (i * 6 + wheel * 6 % 6)
            if y - 16 < yy < y - 3:
                p.box((x - 4, yy, x + 4, yy + 2), TEAL)


def cursor(p, x, y):
    pts = [(0, 0), (0, 15), (4, 11), (7, 17), (9, 16), (6, 10), (11, 10)]
    p.poly([(x + a * 1.15 - 0.6, y + b * 1.15 - 1) for a, b in pts], (20, 26, 30))
    p.poly([(x + a, y + b) for a, b in pts], "white")


def caption(p, n, text):
    p.box((0, VIEW, W, H), "white")
    p.dot(24, VIEW + 23, 12, TEAL)
    p.text(24, VIEW + 13, str(n), NUM, (20, 50, 59), mid=True)
    p.text(46, VIEW + 12, text, CAP, (24, 32, 36))


def folder(i):
    p = Pen()
    film(p, 0.1 + i * 0.05, right=320)
    bar(p, 0.1 + i * 0.1, True)
    p.box((320, 0, 480, 165), (30, 40, 45))
    p.text(332, 8, "Playlist", CAP, "white")
    now = min(3, int(i * 4))
    for n in range(4):
        y = 36 + n * 28
        if n == now:
            p.box((326, y, 474, y + 24), (20, 62, 70), 5)
        p.text(350, y + 3, f"Clip {n + 1}.mp4", SMALL, TEAL if n == now else (220, 228, 230))
        if n == now:
            p.poly([(334, y + 7), (334, y + 17), (342, y + 12)], TEAL)
    caption(p, 1, "Play a whole folder and switch with a click")
    return p


def step(i):
    p = Pen()
    n = int(i * 12)
    film(p, 0.2 + n * 0.025)
    bar(p, 0.2 + n * 0.025, False)
    mouse(p, 440, 45, i * 12)
    p.box((14, 10, 96, 32), (24, 32, 36), 5)
    p.text(55, 13, f"Picture {60 + n}", SMALL, "white", mid=True)
    caption(p, 2, "Paused: every wheel notch is one picture")
    return p


def zoom(i):
    p = Pen()
    z = 1 + 2 * ease(i * 1.3)
    film(p, 0.62, z, at=(255, 80))
    bar(p, 0.62, False)
    cursor(p, 255, 80)
    mouse(p, 440, 45, -i * 10)
    p.box((368, 34, 414, 58), (248, 250, 250), 5)
    p.text(391, 38, "Ctrl", SMALL, (24, 32, 36), mid=True)
    p.box((14, 10, 72, 32), (24, 32, 36), 5)
    p.text(43, 13, f"{z * 100:.0f} %", SMALL, "white", mid=True)
    caption(p, 3, "Ctrl + wheel zooms in where the mouse is")
    return p


def speed(i):
    p = Pen()
    v = 0.5 - 0.35 * ease(i * 2.4) if i < 0.5 else 0.15 + 0.75 * ease((i - 0.5) * 2.4)
    speed.t += 0.004 + 0.05 * v * v
    film(p, speed.t)
    bar(p, speed.t, True, v)
    cursor(p, 54 + 90 * v, 192)
    caption(p, 4, "The speed slider: slow motion or fast")
    return p


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("frame-*.bmp"):
        old.unlink()
    speed.t = 0.1
    n, ends = 0, []
    for scene in (folder, step, zoom, speed):
        for i in range(30):
            scene(i / 29).img.resize((W, H), Image.LANCZOS).save(OUT / f"frame-{n:03d}.bmp")
            n += 1
        ends.append(n - 1)
    (OUT / "frames.iss").write_text(
        f'#define FrameCount {n}\n#define StepEnds "{",".join(map(str, ends))}"\n', encoding="ascii")
    print(n, "frames, steps end at", ends)
