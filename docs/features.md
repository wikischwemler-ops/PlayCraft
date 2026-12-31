# Features and their status

Compared with the video part of the reference player, whose functions were taken only from its visible behaviour and public guides. PlayCraft has its own code, icons, layout and texts.

**Yes**: built and checked in the running player. **Built**: there, but not checked by hand. **No**: missing.

## Asked for on top

| Function | Status |
| --- | --- |
| Paused: one wheel notch is one picture, both ways | Yes |
| Wheel over the video or the timeline: paused one picture, and it stays paused; playing 2 seconds (in videos under 200 seconds a hundredth of the length, at least half a second), and it goes on | Yes |
| Pulling with the wheel button held: every 8 points one picture while paused, one second while playing | Yes |
| Ctrl + wheel zooms at the mouse, drag moves, double-click resets | Yes |
| Play a folder, sorted by name (1, 2, 10), next one opened in advance, unplayable files skipped | Yes |
| Switch between videos in a list | Yes |
| Played folders stay in the list, also after a restart, until removed by hand | Yes |
| Separate lists for music and video folders, several added at once, all played together | Yes, the folder dialog itself was not checked by hand |
| Speed slider always in view, 0.1x to 4x; the wheel over it moves it by 0.01, with Shift by 0.1; the same for the volume by 1 % and 10 % | Yes |
| One button for everything back to normal: speed 1.00x, volume 80 %, not muted, equalizer off (its bands stay), no zoom, not rotated | Yes |
| Music player with equalizer and FFT spectrum | Yes, see below |

## Music

| Function | Status |
| --- | --- |
| MP3, M4A (AAC, Apple Lossless), AAC, FLAC, WAV, WMA, OGG, Opus; MP4 without pictures | Yes |
| Title, artist, album, length; cover from the song | Yes |
| Cover from `cover`, `folder` or `front` (.jpg, .png) beside the song | Built |
| Folder with subfolders (artist, album), videos and music mixed | Yes |
| Next song by itself, also while the window is minimised; broken songs are skipped | Yes |
| Live spectrum: 4096 point FFT of the sound after the equalizer, before the volume | Yes, tested with tones of every band |
| Eight looks of the music, kept for the next start: light lines, mountains, 3D mountains, LED dots, net around the head, circle of directions, sound stage, bars | Yes |
| Six futuristic looks: hologram, cockpit rings, plasma field, particle stream, sound tunnel, harmony net | Yes |
| Name of the chord in the harmony net: major, minor, 7, m7, maj7, dim, sus4 | Yes, tested with chords of known notes, also with bass and drums; not measured with real recordings |
| Six measurements in 3D: waterfall spectrum, pitch helix, stereo field, phase space, analytic signal, stereo trace | Yes, compared with tones of known pitch, level and side |
| Reading values with the mouse, zoom, standing still while paused | Yes |
| Direction of the sound for 30 ranges of pitch, from the levels of both channels and what they have in common; opposite sound counts as coming from behind. In the net, height stands for pitch | Yes, tested with tones of known direction |
| Equalizer with the spectrum above its sliders | Yes, the effect was checked in the spectrum, not by ear |
| Wheel over the timeline or pulling with the wheel button: one second | Yes |
| Media display of Windows with title, artist and cover, "next" from there | Yes |
| The display may go off while music plays, the computer stays on | Built |
| Two songs without any gap between them | No |
| Lyrics, ratings, a library sorted by artist | No |

## Analysis

| Function | Status |
| --- | --- |
| Values, histogram, waveform and vectorscope of the picture in view | Yes, compared with FFmpeg |
| Code values and colour of the pixel under the mouse, also zoomed and rotated | Yes, compared with FFmpeg |
| Every picture of a video measured: brightness, change, picture rate; a click goes there | Yes |
| Spectrum at the current moment, 2048 to 32768 samples, strongest tone and note | Yes, tested with tones |
| Spectrogram, loudness and peaks of a whole track; a click goes there | Yes, compared with FFmpeg |
| Zoom in the graphs over time, in time and frequency; the view follows the playback | Yes |
| Zoomed spectrogram measured again as fine as the screen, with 2048 to 32768 samples | Yes, tested with tones |
| Three colour scales for the spectrogram, with a scale in dBFS | Yes |
| Export of each page as CSV | Yes, the save dialog itself was not checked by hand |
| HDR videos | Built, stored values only, not compared |
| Sound with six channels (5.1) | Yes, compared with FFmpeg |

## Playback

| Function | Status |
| --- | --- |
| A video goes on where it was left, also after days: videos from one minute on, not within the first 10 seconds or the credits; can be switched off | Yes |
| Play, pause, stop at the end, timeline with live preview while dragging | Yes |
| Previous, next | Yes |
| Back 10 s, forward 30 s | Built |
| Shuffle; repeat off, all, one | Built |
| Time always shown with thousandths of a second | Yes |
| Volume, mute | Yes |
| Speed with unchanged pitch | Yes (timing; the sound was not judged by ear) |
| Equalizer: 10 bands, presets, on/off | Yes (effect measured, sound not judged by ear) |
| Several sound tracks | Built |
| Subtitles from .srt and .vtt, found next to the video or chosen, text size | Yes (.srt next to the video), otherwise built |
| Subtitles inside the video file | No |
| Media keys and the media display of Windows | Yes from the media display, physical keys not tried |
| Display stays on while playing | Built |

## Window

| Function | Status |
| --- | --- |
| Full screen, controls hide by themselves | Yes |
| Mini player, always on top | Yes |
| Opens completely inside the display (13 to 27 inch), content in proportion, back into view after a display change | Yes, a second display not tried |
| Fill the window without black bars | Built |
| Rotate; videos of phones are turned upright by themselves | Yes for phone videos, button built |
| Properties of the file | Yes |
| Updates: check at start and on request, download, checksum, start of the installer | Yes, tested with release 0.1.0 and by updating an installed 0.1.0 to 0.2.0 |
| Start page with recent files and folders | Yes |
| Light (default), dark or like Windows, seventeen colour themes | Yes |

## Files and lists

| Function | Status |
| --- | --- |
| Open files and folders, drag and drop | Yes from Explorer or a command, dialogs and dropping built |
| Playlist: add, reorder, remove | Built |
| Copy a file name with one click | Yes, the clipboard itself was not checked |
| Save a playlist | No |
| Open a web address | No |
| Library that watches folders | No (played folders are remembered) |
| Cast to a device | No |
| Protected (DRM) videos | No |
| Interlaced video is smoothed | No |
| Music library | No, folders and playlist only |

A second start opens a second window.
