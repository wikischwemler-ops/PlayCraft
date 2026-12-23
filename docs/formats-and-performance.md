# Formats, library choice and measurements

## Which library decodes

| | Media Foundation (chosen) | FFmpeg |
| --- | --- | --- |
| Formats | What Windows brings: MP4, MOV, MKV, WebM, AVI, WMV, TS with H.264, VC-1, MPEG-4 and others; more through Store extensions | Nearly everything |
| Licence | Part of Windows, nothing to ship | LGPL, or GPL with some parts; its terms apply to the shipped files |
| Patents (H.264, HEVC) | Covered by Windows and its extensions | Left to whoever ships it |
| Installer | +0 MB | Tens of MB (a full `ffmpeg.exe` as one file: 227 MB) |
| Hardware decoding | Yes, Direct3D 11 | Yes, Direct3D 11 |

Media Foundation keeps the installer small and free of foreign licence terms. FFmpeg would be the way to more formats, should they be missed.

## Formats

Opened and played here: H.264, HEVC (8 and 10 bit), AV1 (8 and 10 bit), VP9 (8 and 10 bit), MPEG-2, MPEG-4 and WMV in MP4, MKV, WebM, AVI, TS and WMV.

Music played here: MP3, AAC (also in M4A and MP4), Apple Lossless, FLAC, WAV, WMA, Vorbis (OGG) and Opus. Vorbis and Opus need the Web Media Extensions, which Windows 11 usually brings along.

The test computer has the Store extensions for HEVC, AV1, VP9 and MPEG-2. **Without them these formats may not play on another computer**; PlayCraft then shows the message of Windows. HDR videos are mapped to normal brightness; this has been calculated, not compared on a screen. In TS files jumps are less exact.

## Measurements

Release build, Intel Core i5-8365U with UHD Graphics 620, display 1920x1080 at 59 Hz, own test videos.

Decoding without display, pictures per second:

| Video | Processor | Graphics card |
| --- | --- | --- |
| H.264 1080p | 126 | 1033 |
| H.264 1080p, 60/s | 156 | 1118 |
| HEVC 4K, 10 bit | 60 | 268 |
| AV1 1080p | 662 | 394 |

With the copy needed for display the graphics card still reaches 256 (H.264 1080p) and 58 (HEVC 4K 10 bit) per second; the last is no faster than the processor (61) but leaves it free. So decoding on the graphics card is the default and can be switched off under *More options*.

Playing in the running player, about 7 seconds each:

| Video | Time between screen updates p50 / p95 / p99 | Pictures left out | Work of the UI p95 |
| --- | --- | --- | --- |
| H.264 1080p, 60/s | 16.7 / 17.1 / 17.5 ms | 0 | 0.17 ms |
| HEVC 4K, 30/s | 16.7 / 17.7 / 18.3 ms | 0 | 0.19 ms |
| H.264 1080p, 30/s, processor only | 16.7 / 17.4 / 17.8 ms | 0 | 0.22 ms |

Music with the moving spectrum in view takes 0.6 ms (typical) per update. The player then sleeps until shortly before the display changes, which lowered the load from 103 to 35 % of one processor core; most of the rest is the graphics driver waiting. Videos do without this, because some of their pictures came one step late. Minimised, music took 15 % of one core in a test with a new song every three seconds.

The longest single update was 88 to 110 ms and falls into the opening of the video.

Stepping with the wheel, time until the new picture is ready:

| Video | Typical | Longest |
| --- | --- | --- |
| H.264 1080p, 60/s | under 0.1 ms | under 0.1 ms |
| H.264 1080p, 30/s, one key picture every 250 | under 0.1 ms | 321 ms, once at the start of scrolling back |
| HEVC 4K, 30/s | under 0.1 ms | 567 ms when scrolling faster than it decodes |

Pictures around the shown one are kept ready, so a step only shows the next one; it is on the screen with the next update of the display. A jump on the timeline takes 48 to 148 ms (typical), at most 358 ms.

`cargo run --release -p pc-media --example decode_bench` and `scroll_bench` repeat the first and third table; `PLAYCRAFT_STATS=<file>` makes the player write its own numbers when it closes.

Checked in the running player with numbered pictures: 40 notches forward and 40 back end on the same picture. The tests do the same with B pictures, a single key picture, open groups and changing frame rates.

With the analysis open, videos still played without leaving out a picture (1080p60 and 4K30), also while all pictures of the same video were measured in the background; drawing an update took 1 ms at most in 95 of 100 cases. Measuring a whole file needs about 0.4 s for a song of half a minute. For a video it is roughly 8 ms per 1080p picture and 25 ms per 4K picture, most of it for fetching the picture from the graphics card.

Windows reports a wrong time after a jump in a FLAC file, in the test files 0.06 to 0.36 s off. PlayCraft reads the number of the block from the file instead, so the time, the graphs and jumps are exact to the sample. The sound of TS files, which do not count from 0, is placed right as well.

Now and then Windows never comes back from reading after a jump in MP3, AAC, WMA and TS files (in the test 2 of about 3300 jumps, more with several files at once). PlayCraft opens the sound of such files again for every jump, which takes 5 to 12 ms. A test with many jumps at the same time guards this.
