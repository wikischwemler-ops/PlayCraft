# PlayCraft

A fast video player for Windows 11, written in Rust.

![A folder playing, with the playlist on the right](docs/images/playing.png)
*A whole folder as a playlist: click a name to switch.*

![A paused video, zoomed in](docs/images/zoom.png)
*Paused and zoomed in: the wheel moves the video picture by picture.*

![Slow motion set with the speed slider](docs/images/slow-motion.png)
*The speed slider is always in view, from 0.1x to 4x.*

## What it does

- **Picture by picture.** While paused, every notch of the mouse wheel is exactly one picture, forward or back. Over the timeline this works while playing too, and pulling with the wheel button held moves the video just as finely.
- **Zoom.** Ctrl + wheel zooms in where the mouse is. Drag to move the picture, double-click to reset.
- **Folders.** Play all videos of a folder in order (1, 2, 10), switch with a click, reorder and remove entries. Folders you played stay in the list, also after a restart, until you remove them.
- **Speed slider** from 0.1x to 4x; voices keep their pitch.
- Subtitles (.srt, .vtt), sound tracks, equalizer, shuffle, repeat, full screen, mini player, rotate, media keys.
- Looks for new versions on GitHub and installs them after a click.

The full list, with everything that is still missing: [docs/features.md](docs/features.md).

## Mouse and keyboard

| Input | Effect |
| --- | --- |
| Wheel while paused, or `,` and `.` | one picture back or forward |
| Wheel over the timeline | one picture back or forward, also while playing (the video stops) |
| Hold the wheel button and pull sideways | move the video finely, one picture every 8 points |
| Wheel while playing, or Up / Down | volume |
| Ctrl + wheel | zoom at the mouse |
| Double-click | reset the zoom, otherwise full screen |
| Click, Space | play or pause |
| Left / Right | 10 seconds back / 30 seconds forward |
| Page Up / Page Down | previous / next video |
| `-` / `+` / Backspace | slower / faster / normal speed |
| F / Ctrl+M / Ctrl+L | full screen / mini player / playlist |

All of them are in the player under *Keyboard and mouse* (F1).

## Install

Run `PlayCraft-Setup-<version>.exe` from the releases page. It installs for the current user, without administrator rights. The installer is not signed, so Windows may warn about an unknown publisher.

PlayCraft decodes with the codecs of Windows. MP4 with H.264 works everywhere; HEVC, AV1, VP9 and MPEG-2 can need a free or paid extension from the Microsoft Store. Details: [docs/formats-and-performance.md](docs/formats-and-performance.md).

## Privacy

PlayCraft sends no data about you or your videos. At start it asks GitHub for the newest release; this can be switched off under *More options*. Settings and the list of recent videos are kept in `%APPDATA%\PlayCraft\config.json`.

## Build

Needs Rust with the `x86_64-pc-windows-gnu` toolchain (see `rust-toolchain.toml`).

```
cargo run --release -p playcraft
cargo test --workspace
```

If linking fails with `unable to find library -lgcc_eh`, another `gcc` (for example llvm-mingw) is on the PATH; take it out for the build.

The installer needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) and Python 3 with Pillow and NumPy:

```
powershell -ExecutionPolicy Bypass -File tools\build_installer.ps1
```

A release consists of `PlayCraft-Setup-<version>.exe` and `SHA256SUMS.txt` from `target\installer`, under the tag `v<version>`. The updater installs only a file whose checksum matches.

`tools/make_demo_clips.py` draws the videos on the pictures above, `tools/make_test_clips.py` the numbered ones for tests (both need FFmpeg, which is not part of PlayCraft).

## Branch names

New branches must use two levels: `<prefix>/<name>`, for example `fix/seek-end` or `feat/playlist`. Flat names such as `fix-seek-end` are rejected by the local pre-push hook.

- Rules: `.githooks/branch-rules.json`
- Enable the check once per clone: `tools\setup_git_hooks.bat`
- Check a name: `py .githooks/branch_check.py --name fix/seek-end`

## License

MIT, see [LICENSE](LICENSE). Parts by others: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
