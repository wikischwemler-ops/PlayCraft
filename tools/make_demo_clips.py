"""Draws our own demo videos for screenshots and trying out (needs numpy, Pillow and FFmpeg).

Usage: python tools/make_demo_clips.py   -> .local/demo
"""
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / ".local/demo"
W, H, FPS, SECS = 1280, 720, 30, 12


def sky(top, bottom):
    t = np.linspace(0, 1, H)[:, None, None]
    a = np.array(top) * (1 - t) + np.array(bottom) * t
    return Image.fromarray(np.broadcast_to(a, (H, W, 3)).astype(np.uint8))


def wave(d, y, amp, length, phase, col):
    x = np.arange(0, W + 9, 8)
    ys = y + amp * np.sin(x / length + phase) + amp * 0.4 * np.sin(x / length * 2.3 + phase * 1.7)
    d.polygon([(0, H), *zip(x.tolist(), ys.tolist()), (W, H)], fill=col)


BAY, NIGHT, DAY = sky((38, 62, 110), (250, 170, 110)), sky((8, 14, 34), (30, 60, 90)), sky((110, 180, 220), (225, 240, 235))


def boat(t):
    im = BAY.copy()
    d = ImageDraw.Draw(im)
    d.ellipse([800, 250 + t * 5, 960, 410 + t * 5], fill=(255, 226, 160))
    wave(d, 440, 10, 90, t * 0.8, (52, 98, 130))
    x, y = 180 + t * 55, 462 + 9 * np.sin(t * 1.6)
    lean = 14 * np.sin(t * 1.3)
    d.polygon([(x - 95, y), (x + 95, y), (x + 60, y + 50), (x - 60, y + 50)], fill=(150, 60, 48))
    d.line([(x, y), (x + lean, y - 170)], fill=(70, 40, 34), width=7)
    d.polygon([(x + 6, y - 14), (x + lean + 5, y - 165), (x + 88, y - 14)], fill=(250, 244, 230))
    d.polygon([(x - 6, y - 14), (x + lean - 3, y - 140), (x - 62, y - 14)], fill=(232, 212, 186))
    wave(d, 500, 13, 70, -t * 1.2, (34, 74, 104))
    wave(d, 590, 16, 110, t * 1.0, (22, 52, 80))
    return im


STARS = np.random.default_rng(4).integers(0, [W, 430], (140, 2))


def lighthouse(t):
    im = NIGHT.copy()
    d = ImageDraw.Draw(im, "RGBA")
    for i, (x, y) in enumerate(STARS):
        r = 1 + (np.sin(t * 2 + i) > 0.6)
        d.ellipse([x - r, y - r, x + r, y + r], fill=(230, 236, 255))
    a = t * 0.9
    for k in (0, np.pi):
        c = np.cos(a + k)
        d.polygon([(900, 236), (900 + 1200 * c, 60 - 90 * c), (900 + 1200 * c, 330 + 90 * c)], fill=(255, 236, 170, 70))
    d.polygon([(866, 560), (882, 262), (918, 262), (934, 560)], fill=(236, 232, 224))
    for i in range(3):
        d.polygon([(870 + i * 4, 510 - i * 90), (930 - i * 4, 510 - i * 90), (927 - i * 4, 465 - i * 90), (873 + i * 4, 465 - i * 90)],
                  fill=(190, 66, 56))
    d.rectangle([878, 214, 922, 262], fill=(255, 240, 180))
    d.polygon([(870, 214), (930, 214), (900, 184)], fill=(150, 50, 44))
    d.polygon([(700, 600), (800, 550), (1000, 545), (1130, 600)], fill=(24, 34, 44))
    wave(d, 590, 9, 80, t, (14, 32, 56))
    wave(d, 640, 12, 100, -t * 1.1, (10, 24, 44))
    return im


def ball(t):
    im = DAY.copy()
    d = ImageDraw.Draw(im)
    d.rectangle([0, 590, W, H], fill=(120, 168, 116))
    for i in range(9):
        d.rectangle([i * 160 + 40, 520, i * 160 + 60, 590], fill=(246, 246, 240))
    d.rectangle([0, 536, W, 550], fill=(246, 246, 240))
    p = t * 1.1
    x = 90 + (t * 95) % (W - 100)
    h = abs(np.sin(p * np.pi / 1.0))
    y = 560 - 360 * h
    flat = 10 * max(0, 0.12 - h) / 0.12
    s = 60 * (1 - (560 - y) / 900)
    d.ellipse([x - s, 588, x + s, 604], fill=(86, 128, 84))
    d.ellipse([x - 44 - flat, y - 44 + flat, x + 44 + flat, y + 44], fill=(232, 98, 60))
    for k in range(3):
        a = t * 4 + k * 2.1
        cx, cy = x + 22 * np.cos(a), y + 22 * np.sin(a)
        d.ellipse([cx - 9, cy - 9, cx + 9, cy + 9], fill=(255, 226, 190))
    return im


def gears(t):
    im = Image.new("RGB", (W, H), (28, 40, 46))
    d = ImageDraw.Draw(im)

    def gear(x, y, r, n, a, col):
        pts = []
        for i in range(n * 4):
            q = a + i * 2 * np.pi / (n * 4)
            rr = r + (16 if i % 4 < 2 else -12)
            pts.append((x + rr * np.cos(q), y + rr * np.sin(q)))
        d.polygon(pts, fill=col)
        d.ellipse([x - r * 0.62, y - r * 0.62, x + r * 0.62, y + r * 0.62], fill=(28, 40, 46))
        for k in range(5):
            q = a + k * 2 * np.pi / 5
            d.line([(x, y), (x + r * 0.7 * np.cos(q), y + r * 0.7 * np.sin(q))], fill=col, width=20)
        d.ellipse([x - 28, y - 28, x + 28, y + 28], fill=col)

    a = t * 0.7
    gear(440, 370, 200, 24, a, (214, 164, 84))
    gear(764, 370, 120, 14, -a * 24 / 14 + 0.11, (120, 190, 180))
    gear(935, 220, 100, 12, a * 24 / 12 + 0.3, (206, 108, 84))
    return im


def make(job):
    name, draw, hz = job
    f = OUT / name
    cmd = ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
           "-f", "lavfi", "-t", str(SECS), "-i", f"sine=frequency={hz}:sample_rate=48000,tremolo=f=0.5:d=0.6,volume=0.2",
           "-vf", "scale=out_color_matrix=bt709", "-colorspace", "bt709", "-c:v", "libx264", "-preset", "fast", "-crf", "18",
           "-pix_fmt", "yuv420p", "-c:a", "aac", str(f)]
    p = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for n in range(FPS * SECS):
        p.stdin.write(draw(n / FPS).tobytes())
    p.stdin.close()
    assert p.wait() == 0
    print(name, f.stat().st_size // 1024, "KB")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    with ThreadPoolExecutor(3) as ex:
        list(ex.map(make, [("Clip 1 - Boat in the bay.mp4", boat, 220), ("Clip 2 - Lighthouse.mp4", lighthouse, 165),
                           ("Clip 3 - Bouncing ball.mp4", ball, 330), ("Clip 10 - Gears.mp4", gears, 262)]))
    (OUT / "Clip 1 - Boat in the bay.en.srt").write_text(
        "1\n00:00:01,000 --> 00:00:06,000\nA small boat crosses the bay.\n\n"
        "2\n00:00:06,500 --> 00:00:11,500\nThe sun is about to set.\n", encoding="utf-8")
