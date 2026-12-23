"""Creates our own test and demo videos (needs Python 3 with numpy and Pillow, and FFmpeg on PATH).

Every test picture carries its number as a row of 16 black or white blocks at the
top, so tests can read back which picture is on screen.

Usage: python tools/make_test_clips.py small   -> crates/pc-media/tests/data (in the repository)
       python tools/make_test_clips.py tones   -> the same place
       python tools/make_test_clips.py big     -> .local/clips (only for measurements)
"""
import subprocess
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
SMALL = ROOT / "crates/pc-media/tests/data"
BIG = ROOT / ".local/clips"


def picture(n, w, h):
    """Grey ramp with a moving bar; block i at the top is white if bit i of n is set."""
    y = np.linspace(40, 200, w, dtype=np.uint8)[None, :].repeat(h, 0).copy()
    bar = (n * 6) % w
    y[h // 4:, bar:bar + w // 20] = 235
    bw = w // 16
    for i in range(16):
        y[: h // 6, i * bw:(i + 1) * bw] = 235 if n >> i & 1 else 16
    return y


def encode(out, w, h, fps, frames, args, inp=(), sound=True):
    out.parent.mkdir(parents=True, exist_ok=True)
    cmd = ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", f"{w}x{h}",
           "-r", str(fps), "-i", "-"]
    if sound:
        cmd += ["-f", "lavfi", "-t", str(frames / fps), "-i", "sine=frequency=440:sample_rate=48000", "-c:a", "aac",
                "-b:a", "64k"]
    cmd += [*inp, *args, str(out)]
    p = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for n in range(frames):
        p.stdin.write(picture(n, w, h).tobytes())
    p.stdin.close()
    if p.wait():
        sys.exit(f"ffmpeg failed for {out}")
    print(out.name, out.stat().st_size // 1024, "KB")


X264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p"]


def small():
    s = (320, 180)
    encode(SMALL / "bframes.mp4", *s, 30, 150, [*X264, "-g", "50", "-bf", "3"])
    encode(SMALL / "one_key.mp4", *s, 30, 300, [*X264, "-g", "9999", "-keyint_min", "9999", "-sc_threshold", "0"],
           sound=False)
    encode(SMALL / "open_gop.mp4", *s, 25, 100, [*X264, "-g", "24", "-bf", "3", "-x264-params", "open-gop=1"], sound=False)
    # variable frame rate: every third picture stays three times as long
    encode(SMALL / "vfr.mp4", *s, 30, 90, [*X264, "-g", "30", "-bf", "2", "-vf",
           "setpts='(N+2*floor(N/3))/30/TB'", "-fps_mode", "vfr", "-video_track_timescale", "30000"], sound=False)


def tone(name, *args, cover=False):
    """Three seconds of 440 Hz, with a red cover if wanted."""
    cmd = ["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-t", "3", "-i", "sine=frequency=440:sample_rate=44100"]
    tags = ["-metadata", "title=Tone", "-metadata", "artist=Tester", "-metadata", "album=Tones"]
    if cover:
        cmd += ["-f", "lavfi", "-i", "color=c=0xc83c28:s=300x300:d=0.04", "-map", "0", "-map", "1",
                "-c:v", "mjpeg", "-disposition:v", "attached_pic"]
    subprocess.run([*cmd, *args, *tags, str(SMALL / name)], check=True)


def tones():
    tone("tone.mp3", "-c:a", "libmp3lame", "-q:a", "9", cover=True)
    tone("tone.m4a", "-c:a", "aac", "-b:a", "48k", cover=True)
    tone("tone.flac", "-ar", "16000", "-c:a", "flac")
    tone("tone.wav", "-ar", "8000", "-c:a", "pcm_s16le")
    tone("sound_only.mp4", "-c:a", "aac", "-b:a", "48k")


def big():
    a = ["-preset", "veryfast", "-b:v", "12M", "-maxrate", "16M", "-bufsize", "24M"]
    noise = ["-vf", "noise=alls=12:allf=t"]
    encode(BIG / "h264_1080p30_g250.mp4", 1920, 1080, 30, 900, [*X264, *a, *noise, "-g", "250", "-bf", "3"])
    encode(BIG / "h264_1080p60_g120.mp4", 1920, 1080, 60, 900, [*X264, *a, *noise, "-g", "120", "-bf", "3"])
    encode(BIG / "h264_portrait_1080x1920.mp4", 1080, 1920, 30, 300, [*X264, *a, *noise, "-g", "60"])
    encode(BIG / "hevc_4k30_g60.mp4", 3840, 2160, 30, 300, ["-c:v", "libx265", "-preset", "ultrafast", "-crf", "24",
           "-pix_fmt", "yuv420p", "-tag:v", "hvc1", "-g", "60", *noise, "-x265-params", "log-level=error"])
    encode(BIG / "hevc_4k30_10bit.mp4", 3840, 2160, 30, 150, ["-c:v", "libx265", "-preset", "ultrafast", "-crf", "24",
           "-pix_fmt", "yuv420p10le", "-tag:v", "hvc1", "-g", "60", "-x265-params", "log-level=error"])
    encode(BIG / "vp9_1080p30.webm", 1920, 1080, 30, 300, ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used",
           "8", "-row-mt", "1", "-b:v", "4M", "-g", "120", "-pix_fmt", "yuv420p"], sound=False)
    encode(BIG / "av1_1080p30.mp4", 1920, 1080, 30, 300, ["-c:v", "libsvtav1", "-preset", "10", "-g", "120",
           "-pix_fmt", "yuv420p"], sound=False)


if __name__ == "__main__":
    {"small": small, "tones": tones, "big": big}[sys.argv[1]]()
