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

## Measurements in 3D while the music plays

Right click on the moving picture under a song and choose one. These six show the sound that is heard, **after** the equalizer and before the volume. While paused they stand still and can be turned, zoomed and read.

They move calmly, so they can be watched, and this is what is done for it:

- Notes and summits (pitch helix, stereo field) rise with a time constant of 0.12 s and fall by 30 dB per second, like a level meter. A tone that lasts reads its real level; a very short one reads lower.
- Phase space, analytic signal and stereo trace show a piece of the wave in slow motion, 125 times slower than the sound. Every 2.5 seconds the next piece fades in, so the picture can be up to 3.3 seconds behind. Their curves contain only sound up to 500 Hz (nothing is left above 750 Hz).
- The numbers beside the name change twice a second; under the mouse they follow at once.

0 dB is a sine at full scale. Levels of both channels together are the mean of their powers, so a tone in only one channel reads 3 dB lower. Seconds are seconds of listening, also at another speed. The sample rate is 48 kHz.

| Look | What is measured |
| --- | --- |
| Waterfall spectrum | Hann window of 4096 samples (85 ms), a new row every 64 ms, 4.2 s in view, not smoothed; highest level in each of 120 equal musical steps from 20 Hz to 20 kHz. Peaks are corrected between the steps of the transform. Tones closer than about 40 Hz run into each other |
| Pitch helix | One turn is one octave, C2 to B8, A4 = 440 Hz; the strongest tone of every semitone with its distance in cents, down to -60 dB. Window 0.68 s below C5, 0.17 s from there on, which tells neighbouring semitones apart down to C2; short notes read lower for that reason |
| Stereo field | Same window as the waterfall; level over pitch and side in 60 x 41 places. The side comes from the levels of both channels alone, so opposite sound of equal level lies in the middle. Height and place of a summit are measured, its slopes are only drawn so that it can be seen |
| Phase space | 40 ms of both channels mixed, each value against the values one and two delays earlier. The delay is the first zero of the autocorrelation, at most 16.7 ms, found anew for every piece; a pure tone gives a ring |
| Analytic signal | 25 ms of both channels mixed: real part, imaginary part (Hilbert transform over 16384 samples) and envelope (orange), the wave as a shadow on the wall |
| Stereo trace | 60 ms of left against right like on a vector scope: equal sound up and down, opposite sound sideways. Correlation and level (RMS, a sine at full scale is 0 dB) are those of the whole sound of the last 0.3 s, not only up to 500 Hz |

Checked with a file of three tones, 220 Hz only left, 1 kHz in the middle and 5 kHz only right: pitch, side, levels (-23.0 dB), correlation (+0.20) and envelope (-26.0 dB, the 220 Hz alone) were those of the file.

## Values in the futuristic looks

These looks are made for watching; two of them also show values. They stand still while the music is paused.

- **Cockpit rings**: level (RMS of the last 0.3 s, mean power of both channels, a sine at full scale is 0 dB) and correlation, renewed twice a second. The rings around them show the spectrum from 22 Hz to 22.6 kHz, left channel on the left, low notes above. The spectrum is lifted by 3 dB per octave and smoothed, so it shows the shape and not exact levels.
- **Harmony net**: the strongest tone of every semitone from C2 to B8 (window 0.68 s). Partial tones that every instrument brings with it are taken away first. The brighter a note, the stronger it is; notes stand in the circle of fifths. The chord is the best fit of major, minor, 7, m7, maj7, dim and sus4 to the notes of about the last second, so the name comes up to 1.5 seconds late. "–" means that nothing fits. Inversions get the name of their root.

In a test song with held chords, bass and drums every chord was named right. With broken chords, whose notes come one after the other, the name can be late or that of a related chord.
