# Analysis: what is measured and how

Press **A** or the graph button. Everything is read from the file a second time, apart from the playback, so volume, equalizer, speed and zoom do not change a value. *Save as CSV* writes the open page with its settings; numbers use a decimal point, columns are separated by commas.

## Picture

Luma (Y) and chroma (Cb, Cr) are the code values of the decoder: 0 to 255 for 8 bit, 0 to 1023 for 10 bit, before any conversion for the screen. Every pixel counts, nothing is scaled down.

| Value | Meaning |
| --- | --- |
| Mean, deviation, min, median, max | of the luma; the deviation is the standard deviation |
| At black, at white | share of pixels at or beyond the limits (16 and 235, 64 and 940, or the full range) |
| Change | mean absolute difference of the luma to the picture before |
| Sharpness | variance of the Laplacian (4 neighbours); compare it only between pictures of the same scene, noise raises it too |
| Entropy | of the luma histogram in bits per pixel |
| R, G, B | signal values from the matrix of the video; 0 % is black, 100 % white, HDR is not converted |

The waveform shows which luma values each part of the picture has from left to right. The vectorscope shows Cb to the right and Cr upwards; the circles mark colour bars with 75 %. Both are brighter where more pixels are, on a logarithmic scale.

While a video plays, up to ten pictures a second are measured. Paused, it is always the picture in view.

**Video over time** decodes all pictures once. Picture rate and the time between pictures come from the times in the file, not from the rate it claims.

## Sound

Rate and channels stay as in the file.

| Value | Meaning |
| --- | --- |
| Spectrum | Hann window, 2048 to 32768 samples around the current moment; a sine at full scale has 0 dBFS; mean power of the channels |
| Strongest tone | place and level interpolated between the steps, exact to about 0.05 Hz for a steady tone and 8192 samples |
| Spectrogram | 4096 samples per transform, half overlapping, 20 Hz to 20 kHz |
| Loudness | integrated, momentary (0.4 s) and short-term (3 s) after ITU-R BS.1770, gated at -70 LUFS and 10 LU below the mean |
| Loudness range | after EBU Tech 3342 |
| True peak | at four times the rate |
| RMS | over all channels; a sine at full scale has -3.0 dBFS |
| Correlation | of left and right, 1 same, 0 unrelated, -1 opposite |

### Zoom

In *Sound over time* and *Video over time* the wheel zooms at the mouse, dragging moves the view and a double-click shows everything again; + and - do the same. Shift and the wheel zoom into the frequencies of the spectrogram. While playing, the view goes on when the playback leaves it.

For the whole track, the spectrogram has up to 1200 columns. A zoomed part of up to 400 seconds is measured again from the file, with one column for every pixel. Columns wider than half a transform are the mean of overlapping transforms, narrower ones have one transform each around their middle. More samples per transform tell closer tones apart, fewer show faster changes: 4096 samples at 48 kHz are 85 ms and steps of 11.7 Hz, so closer than that the picture gets smoother but shows nothing new.

The colours go from -100 to -10 dBFS and get lighter all the way, so they also work without telling hues apart. The number under the mouse is the measured level.

## How it was checked

Against FFmpeg (`ebur128`, `astats`, `signalstats`), with songs and test clips made for this project:

- Loudness, loudness range, sample peak and true peak agree within the one decimal FFmpeg prints; RMS within 0.06 dB. Tracks shorter than 3 seconds have no loudness range here.
- Min, max, mean and change of the luma agree for 400 pictures of H.264, 150 of HEVC with 10 bit, 300 of VP9 and 92 of a rotated clip, apart from rounding (0.0005). For an old AVI file (MPEG-4) the decoders of Windows and FFmpeg differ by one code value.
- The 5.1 test (FLAC and AAC) agrees as well, with the deep channel left out of the loudness.
- Single pixels were compared in a normal and in a rotated clip and were equal.
- Tones of known frequency and level, and pictures of known content, are part of the automatic tests.

Not compared: HDR, and sound with other channel layouts than mono, stereo and 5.1.

The time of a sound counts from the first sample Windows delivers. AAC files begin with about 20 ms that the encoder added.
