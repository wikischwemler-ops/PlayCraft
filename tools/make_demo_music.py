"""Creates our own demo songs with invented names and drawn covers for the README
pictures (needs Python 3 with numpy and Pillow, and FFmpeg on PATH).

Usage: python tools/make_demo_music.py   -> .local/demo-music/<artist>/<album>
"""
import subprocess
import wave
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / ".local/demo-music"
RATE = 44100
BEAT = 0.5
CHORDS = {"warm": [(45, 0, 4, 7), (41, 0, 4, 7), (48, 0, 4, 7), (43, 0, 4, 7)],
          "calm": [(45, 0, 3, 7), (43, 0, 4, 7), (41, 0, 4, 7), (40, 0, 3, 7)]}


def hz(note):
    return 440 * 2 ** ((note - 69) / 12)


def pluck(freq, secs, bright):
    t = np.arange(int(secs * RATE)) / RATE
    y = sum(np.sin(2 * np.pi * freq * k * t) / k ** bright * np.exp(-t * (2 + k)) for k in range(1, 9))
    return y * np.minimum(1, t * 200)


def song(mood, seed, secs):
    rng = np.random.default_rng(seed)
    out = np.zeros((int((secs + 2) * RATE), 2))

    def put(at, y, left, right):
        i = int(at * RATE)
        y = y[: max(0, len(out) - i)]
        out[i:i + len(y)] += np.stack([y * left, y * right], 1)

    for b in range(int(secs / BEAT)):
        root, *steps = CHORDS[mood][b // 4 % 4]
        at = b * BEAT
        if b % 2 == 0:
            put(at, pluck(hz(root), 1.2, 1.6), 0.30, 0.30)
        for h in range(2):
            note = root + 12 * rng.integers(1, 4) + steps[rng.integers(0, 3)]
            pan = rng.uniform(0.3, 0.7)
            put(at + h * BEAT / 2, pluck(hz(note), 1.0, 1.1), 0.22 * pan, 0.22 * (1 - pan))
        n = rng.normal(size=RATE // 12) * np.exp(-np.arange(RATE // 12) / (RATE / 60))
        put(at + BEAT / 2, n, 0.035, 0.035)
    out = out[: int(secs * RATE)]
    fade = np.minimum(1, np.arange(len(out))[::-1] / RATE)
    return out * fade[:, None] / np.abs(out).max() * 0.7


def harbor(d):
    d.rectangle([0, 0, 600, 600], fill=(38, 44, 84))
    d.ellipse([350, 90, 480, 220], fill=(255, 214, 140))
    for i in range(9):
        d.rectangle([30 + i * 64, 330 - (i * 53 % 120), 80 + i * 64, 420], fill=(24, 28, 56))
        d.rectangle([48 + i * 64, 360, 60 + i * 64, 376], fill=(255, 200, 110))
    d.rectangle([0, 420, 600, 600], fill=(30, 74, 104))
    for i in range(12):
        d.line([20 + i * 47 % 560, 445 + i * 12, 100 + i * 47 % 560, 445 + i * 12], fill=(255, 200, 110), width=4)


def rivers(d):
    d.rectangle([0, 0, 600, 600], fill=(232, 178, 120))
    for i, c in enumerate([(198, 110, 84), (150, 78, 82), (92, 56, 78)]):
        y = 220 + i * 90
        d.polygon([(0, 600), (0, y + 60), (150, y - 40 + i * 30), (330, y + 70), (470, y - 10), (600, y + 50), (600, 600)], fill=c)
    d.ellipse([230, 80, 370, 220], fill=(255, 240, 210))


ALBUMS = [("Paper Lanterns", "Harbor Lights", harbor, "warm", ["First Ferry", "Windows at Night", "Low Tide"]),
          ("North Meadow", "Slow Rivers", rivers, "calm", ["Upstream", "Stones"])]

for a, (artist, album, draw, mood, titles) in enumerate(ALBUMS):
    folder = OUT / artist / album
    folder.mkdir(parents=True, exist_ok=True)
    im = Image.new("RGB", (600, 600))
    draw(ImageDraw.Draw(im))
    cover = OUT / f"cover{a}.png"
    im.save(cover)
    for n, title in enumerate(titles):
        y = song(mood, a * 10 + n, 24 + 7 * n)
        raw = OUT / "raw.wav"
        with wave.open(str(raw), "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(RATE)
            w.writeframes((y * 32767).astype("<i2").tobytes())
        name = folder / f"{n + 1:02} {title}.mp3"
        subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", str(raw), "-i", str(cover), "-map", "0", "-map", "1",
                        "-c:a", "libmp3lame", "-q:a", "2", "-c:v", "mjpeg", "-q:v", "2", "-disposition:v", "attached_pic",
                        "-metadata", f"title={title}", "-metadata", f"artist={artist}", "-metadata", f"album={album}",
                        "-metadata", f"track={n + 1}", str(name)], check=True)
        print(name.relative_to(OUT))
    cover.unlink()
(OUT / "raw.wav").unlink()
