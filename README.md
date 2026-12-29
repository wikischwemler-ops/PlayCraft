# PlayCraft

A fast player for videos and music on Windows 11, written in Rust.

![A folder playing, with the playlist on the right](docs/images/playing.png)
*A whole folder as a playlist: click a name to switch.*

![A paused video, zoomed in](docs/images/zoom.png)
*Paused and zoomed in: the wheel moves the video picture by picture.*

![A video going on where it was left](docs/images/goes-on.png)
*Opened again days later, a video goes on where you stopped.*

![Slow motion set with the speed slider](docs/images/slow-motion.png)
*The speed slider is always in view, from 0.1x to 4x.*

![A song with its cover and the live spectrum](docs/images/music.png)
*Music with a small round cover in the corner and the sound as mountains in 3D, which turn with the mouse.*

![Eight looks of the music: light lines, mountains, 3D mountains, LED dots, net around the head, circle of directions, sound stage, bars](docs/images/looks.png)
*Eight looks of the same song. A right click on the moving picture shows them all.*

![Six measurements in 3D: waterfall spectrum, pitch helix, stereo field, phase space, analytic signal, stereo trace](docs/images/science.png)
*Six measurements in 3D with axes and units.*

![Six futuristic looks: hologram, cockpit rings, plasma field, particle stream, sound tunnel, harmony net](docs/images/futuristic.png)
*Six futuristic looks. The harmony net names the chord that sounds.*

![The equalizer with the spectrum above its sliders](docs/images/equalizer.png)
*The equalizer: ten bands, each under the part of the sound it changes.*

![A paused video with its measured values, histogram, waveform and vectorscope](docs/images/analysis-picture.png)
*Analysis of a picture: code values, histogram, waveform, vectorscope and the pixel under the mouse.*

![A song with spectrogram and loudness over time](docs/images/analysis-sound.png)
*Analysis of a song: spectrogram, loudness and peaks of the whole track.*

![Four seconds of the song, zoomed in to single notes](docs/images/analysis-zoom.png)
*The wheel zooms in, and the part in view is measured again: single notes appear.*

![The window Appearance with light, dark, like Windows and six colour themes](docs/images/appearance.png)
*Light, dark or like Windows, in six colour themes.*

![The same player in the dark mode](docs/images/music-dark.png)
*The dark mode.*

## What it does

- **Picture by picture.** While paused, every notch of the mouse wheel is exactly one picture, forward or back. Pulling with the wheel button held is just as fine. The video stays paused.
- **Moving while it plays.** The wheel moves a running video by 2 seconds, pulling with the wheel button by any time, and it goes on from there at the same speed.
- **Zoom.** Ctrl + wheel zooms in where the mouse is. Drag to move the picture, double-click to reset.
- **Folders.** Play all files of a folder in order (1, 2, 10), switch with a click, reorder and remove entries, copy a file name with the button in front of it. Music and video folders have a list each: add several at once with +, play one or all of them. They stay, also after a restart, until you remove them.
- **Goes on where you stopped.** A video opened again, even days later, starts at the place where you left it; one click goes to the start instead.
- **Speed slider** from 0.1x to 4x, also finely with the wheel, like the volume; voices keep their pitch. One small button sets everything back to normal.
- **Music** (MP3, M4A, AAC, FLAC, WAV, WMA, OGG, Opus) with title, artist and cover, whole folders with their subfolders, and it goes on while the window is minimised.
- **Eight moving looks of the music**: light lines, mountains, mountains in 3D, LED dots and bars show the pitches; a net around the head, a circle of directions and a sound stage show where the sound comes from. They fill the window, with a small round cover in the corner. Right click to choose, pull to turn the ones in 3D.
- **Six futuristic looks**: a hologram that bulges with the pitches, cockpit rings with level, correlation and the spectrum of both sides, a plasma field between left and right, a particle stream, a flight through a tunnel of spectra, and a harmony net that ties notes sounding together and names the chord.
- **Six measurements of the music in 3D**: waterfall spectrum, pitch helix, stereo field, phase space, analytic signal and stereo trace, with axes in Hz, dB and seconds. The mouse reads values, Ctrl + wheel zooms, and while paused the picture stands still. What each value means: [docs/analysis.md](docs/analysis.md#measurements-in-3d-while-the-music-plays).
- **Live spectrum (FFT) and equalizer** with ten bands and presets. The spectrum shows the sound after the equalizer, so you see what a slider does.
- **Analysis** of videos and music with calibrated values, graphs and export as CSV: histogram, waveform, vectorscope, sharpness, change between pictures, real picture rate; frequencies in dBFS, spectrogram, loudness after ITU-R BS.1770 / EBU R 128, true peak, correlation. Graphs over time can be zoomed down to a fifth of a second. See [docs/analysis.md](docs/analysis.md).
- **Light and dark in six colour themes**: Graphite, Instrument, Steel blue, Windows 11, Monochrome and Petrol, under ... > Appearance. PlayCraft starts light. The picture, the looks of the music and the graphs always stay on a dark ground.
- Subtitles (.srt, .vtt), sound tracks, shuffle, repeat, full screen, mini player, rotate, media keys.
- The window opens completely visible on displays from 13 to 27 inch, its content scales in proportion, and it comes back into view after a display change.
- Looks for new versions on GitHub and installs them after a click.

The full list, with everything that is still missing: [docs/features.md](docs/features.md).

## Mouse and keyboard

| Input | Effect |
| --- | --- |
| Wheel while paused, or `,` and `.` | one picture back or forward |
| Wheel over the timeline | the same as over the video; music: one second |
| Hold the wheel button and pull sideways | every 8 points one picture while paused, one second while playing |
| The same with music | one second instead of one picture, and it goes on playing |
| Wheel over a running video | 2 seconds back or forward, in short videos less; the video goes on |
| Wheel over the volume slider or a cover, or Up / Down | volume |
| Wheel over the speed or volume slider | finely by 0.01x or 1 %, with Shift by 0.1x or 10 % |
| Round arrow beside the speed | everything back to normal: speed, volume, equalizer off, zoom, rotation |
| Ctrl + wheel | zoom at the mouse |
| Double-click | video: reset the zoom, otherwise full screen |
| Click, Space | play or pause |
| Left / Right | 10 seconds back / 30 seconds forward |
| Page Up / Page Down | previous / next |
| `-` / `+` / Backspace | slower / faster / normal speed |
| Right click on the moving picture | music: choose one of its looks |
| Shift+V | music: large cover above the moving picture, or back |
| Pull, Ctrl + wheel, 0 on a look in 3D | turn, zoom at the mouse, as at the start |
| A | analysis: measured values and graphs |
| Wheel over a graph of time | zoom in time; with Shift in the frequencies of the spectrogram |
| Drag, double-click on it | move, whole length again |
| F / Ctrl+M / Ctrl+L / Ctrl+E | full screen / mini player / playlist / equalizer |

All of them are in the player under *Keyboard and mouse* (F1).

## Install

Run `PlayCraft-Setup-<version>.exe` from the releases page. It installs for the current user, without administrator rights. The installer is not signed, so Windows may warn about an unknown publisher.

PlayCraft decodes with the codecs of Windows. MP4 with H.264 works everywhere; HEVC, AV1, VP9 and MPEG-2 can need a free or paid extension from the Microsoft Store. Details: [docs/formats-and-performance.md](docs/formats-and-performance.md).

## AI assistants (MCP)

`playcraft-mcp.exe` lets AI assistants look into your videos and songs through the [Model Context Protocol](https://modelcontextprotocol.io). It is a single file and works without the installed player; only `play` needs it.

Download it from the [releases](https://github.com/wikischwemler-ops/PlayCraft/releases/latest), put it into a folder of your choice and add it once.

The server works with every AI program that supports MCP over stdio. Most take this entry in their MCP configuration:

```json
{"mcpServers": {"playcraft": {"command": "C:\\Tools\\playcraft-mcp.exe"}}}
```

| Program | Where to add it |
|---|---|
| Claude Desktop | Settings, Developer, Edit Config |
| Gemini CLI | `%USERPROFILE%\.gemini\settings.json` |
| GitHub Copilot | `%USERPROFILE%\.copilot\mcp-config.json`, the entry also needs `"type": "stdio", "tools": ["*"]` |
| ChatGPT, Codex | `codex mcp add playcraft -- "C:\Tools\playcraft-mcp.exe"` |
| Claude Code | `claude mcp add --scope user playcraft -- "C:\Tools\playcraft-mcp.exe"` |

Other programs: add an MCP server of type "stdio" with the same command.

| Tool | What it does |
|---|---|
| `library`, `list_media` | Your folders and recent files; videos and songs in a folder |
| `media_info` | Length, title, artist, picture size and rate, codecs, sound tracks |
| `video_picture`, `song_cover` | A picture of a video at any time, the cover of a song |
| `measure_sound` | Loudness (LUFS), true peak, clipping, stereo correlation |
| `measure_video` | True picture rate, irregular times, black parts |
| `play` | Opens files or folders in the player |

No tool changes a file. What the assistant looks at goes to the provider of the AI.

## Privacy

PlayCraft sends no data about you or your files. At start it asks GitHub for the newest release; this can be switched off under *More options*. Settings and the lists of recent files and folders are kept in `%APPDATA%\PlayCraft\config.json`, the places where you stopped watching videos in `config.places.json` beside it. Switching off *Go on where a video was left* deletes that file.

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

`tools/make_demo_clips.py` draws the videos on the pictures above, `tools/make_demo_music.py` makes the songs, `tools/make_test_clips.py` the numbered clips and tones for tests (all need FFmpeg, which is not part of PlayCraft).

## Branch names

New branches must use two levels: `<prefix>/<name>`, for example `fix/seek-end` or `feat/playlist`. Flat names such as `fix-seek-end` are rejected by the local pre-push hook.

- Rules: `.githooks/branch-rules.json`
- Enable the check once per clone: `tools\setup_git_hooks.bat`
- Check a name: `py .githooks/branch_check.py --name fix/seek-end`

## License

MIT, see [LICENSE](LICENSE). Parts by others: [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
