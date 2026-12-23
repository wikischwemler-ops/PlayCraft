//! Measures sound: loudness after ITU-R BS.1770 / EBU R 128, peaks, level, and the
//! relation of the two channels.

/// Values of a biquad filter: b0, b1, b2, a1, a2.
type Biquad = [f64; 5];

/// The two filters of the K weighting. The recommendation lists them for 48 kHz;
/// this is the same curve for any rate.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    let shelf = {
        let k = (std::f64::consts::PI * 1_681.974_450_955_533 / rate).tan();
        let q = 0.707_175_236_955_419_6;
        let vh = 10f64.powf(3.999_843_853_973_347 / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / q + k * k) / a0,
        ]
    };
    let pass = {
        let k = (std::f64::consts::PI * 38.135_470_876_024_44 / rate).tan();
        let q = 0.500_327_037_323_877_3;
        let a0 = 1.0 + k / q + k * k;
        [
            1.0,
            -2.0,
            1.0,
            2.0 * (k * k - 1.0) / a0,
            (1.0 - k / q + k * k) / a0,
        ]
    };
    [shelf, pass]
}

/// Points per side of the filter that finds peaks between the samples.
const REACH: usize = 16;

/// Filters for the three points between two samples (four times the rate).
fn between() -> [[f32; 2 * REACH]; 3] {
    let mut out = [[0.0; 2 * REACH]; 3];
    for (p, f) in out.iter_mut().enumerate() {
        let shift = (p + 1) as f64 / 4.0;
        let mut sum = 0.0;
        let mut v = [0.0f64; 2 * REACH];
        for (i, v) in v.iter_mut().enumerate() {
            let x = i as f64 - (REACH as f64 - 1.0) - shift;
            let s = std::f64::consts::PI * x;
            let w = (std::f64::consts::PI * x / (2 * REACH) as f64)
                .cos()
                .powi(2);
            *v = s.sin() / s * w;
            sum += *v;
        }
        for (o, v) in f.iter_mut().zip(v) {
            *o = (v / sum) as f32;
        }
    }
    out
}

/// Weight of a channel in the loudness, in the order Windows delivers them.
fn weight(channel: usize, channels: usize) -> f64 {
    match (channels, channel) {
        // left, right, two behind
        (4, 2..) => 1.41,
        // left, right, centre, two behind
        (5, 3..) => 1.41,
        // the deep channel does not count
        (6.., 3) => 0.0,
        (6.., 4..) => 1.41,
        _ => 1.0,
    }
}

pub fn db(amplitude: f64) -> f64 {
    20.0 * amplitude.log10()
}

fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.log10()
}

#[derive(Default)]
struct Channel {
    state: [[f64; 2]; 2],
    /// The last samples, for the peaks between them.
    tail: Vec<f32>,
    sum: f64,
    squares: f64,
    /// Weighted power of the block being filled.
    block: f64,
    peak: f32,
    true_peak: f32,
    full: u64,
}

/// Results for a whole track. Levels in dB are relative to digital full scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loudness {
    pub seconds: f64,
    /// Integrated loudness in LUFS; None if everything is below -70 LUFS or the
    /// track is shorter than 0.4 s.
    pub integrated: Option<f64>,
    /// Loudness range in LU (EBU Tech 3342).
    pub range: Option<f64>,
    pub max_momentary: Option<f64>,
    pub max_short: Option<f64>,
    /// Highest sample and highest point between samples.
    pub sample_peak: f64,
    pub true_peak: f64,
    /// RMS over all channels; a full-scale sine has -3.01 dB.
    pub rms: f64,
    /// Mean of the samples per channel, 0 is right.
    pub offset: Vec<f64>,
    /// Samples at full scale or above.
    pub full: u64,
    /// -1 opposite, 0 unrelated, 1 same; only for two channels.
    pub correlation: Option<f64>,
}

impl Loudness {
    /// Peak above RMS.
    pub fn crest(&self) -> f64 {
        self.sample_peak - self.rms
    }
}

pub struct Meter {
    rate: u32,
    filter: [Biquad; 2],
    between: [[f32; 2 * REACH]; 3],
    channels: Vec<Channel>,
    cross: f64,
    frames: u64,
    in_block: u32,
    /// Weighted power of every 100 ms.
    blocks: Vec<f64>,
}

impl Meter {
    pub fn new(rate: u32, channels: usize) -> Meter {
        Meter {
            rate,
            filter: k_weighting(f64::from(rate)),
            between: between(),
            channels: (0..channels)
                .map(|_| Channel {
                    tail: vec![0.0; 2 * REACH - 1],
                    ..Default::default()
                })
                .collect(),
            cross: 0.0,
            frames: 0,
            in_block: 0,
            blocks: Vec::new(),
        }
    }

    /// Takes interleaved samples.
    pub fn push(&mut self, samples: &[f32]) {
        let n = self.channels.len();
        if n == 0 {
            return;
        }
        let step = (self.rate / 10).max(1);
        let mut rest = &samples[..samples.len() / n * n];
        while !rest.is_empty() {
            let now = (rest.len() / n).min((step - self.in_block) as usize);
            let (part, later) = rest.split_at(now * n);
            rest = later;
            for (c, ch) in self.channels.iter_mut().enumerate() {
                ch.take(
                    part.iter().skip(c).step_by(n),
                    &self.filter,
                    &self.between,
                    now,
                );
            }
            if n == 2 {
                self.cross += part
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| f64::from(p[0]) * f64::from(p[1]))
                    .sum::<f64>();
            }
            self.frames += now as u64;
            self.in_block += now as u32;
            if self.in_block == step {
                self.in_block = 0;
                let p = self
                    .channels
                    .iter_mut()
                    .enumerate()
                    .map(|(c, ch)| weight(c, n) * std::mem::take(&mut ch.block))
                    .sum::<f64>();
                self.blocks.push(p / f64::from(step));
            }
        }
    }

    /// Loudness of the 0.4 s (`blocks` 4) or 3 s (30) that end with each 100 ms.
    fn windows(&self, blocks: usize) -> impl Iterator<Item = f64> + '_ {
        self.blocks
            .windows(blocks)
            .map(move |w| w.iter().sum::<f64>() / blocks as f64)
    }

    /// Momentary loudness (0.4 s) in LUFS from window `from` on, one every 100 ms.
    /// The first ends at 0.4 s.
    pub fn momentary(&self, from: usize) -> Vec<f32> {
        self.windows(4).skip(from).map(|p| lufs(p) as f32).collect()
    }

    /// Short-term loudness (3 s) in LUFS, one every 100 ms; the first ends at 3 s.
    pub fn short_term(&self) -> Vec<f32> {
        self.windows(30).map(|p| lufs(p) as f32).collect()
    }

    pub fn finish(&self) -> Loudness {
        /// Mean power of the windows louder than -70 LUFS and a limit below their mean.
        fn gated(all: impl Iterator<Item = f64>, below: f64) -> (Option<f64>, Vec<f64>) {
            let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
            let loud: Vec<f64> = all.filter(|p| lufs(*p) > -70.0).collect();
            if loud.is_empty() {
                return (None, loud);
            }
            let limit = lufs(mean(&loud)) - below;
            let kept: Vec<f64> = loud.into_iter().filter(|p| lufs(*p) > limit).collect();
            (Some(mean(&kept)), kept)
        }
        let top = |n: usize| {
            self.windows(n)
                .max_by(f64::total_cmp)
                .filter(|p| *p > 0.0)
                .map(lufs)
        };
        let mut short: Vec<f64> = gated(self.windows(30), 20.0)
            .1
            .into_iter()
            .map(lufs)
            .collect();
        short.sort_by(f64::total_cmp);
        let at = |q: f64| short[((short.len() - 1) as f64 * q).round() as usize];
        let frames = self.frames.max(1) as f64;
        let n = self.channels.len().max(1) as f64;
        let peak =
            |f: fn(&Channel) -> f32| db(f64::from(self.channels.iter().map(f).fold(0.0, f32::max)));
        let squares: f64 = self.channels.iter().map(|c| c.squares).sum();
        Loudness {
            seconds: self.frames as f64 / f64::from(self.rate),
            integrated: gated(self.windows(4), 10.0).0.map(lufs),
            range: (!short.is_empty()).then(|| at(0.95) - at(0.1)),
            max_momentary: top(4),
            max_short: top(30),
            sample_peak: peak(|c| c.peak),
            true_peak: peak(|c| c.true_peak.max(c.peak)),
            rms: db((squares / frames / n).sqrt()),
            offset: self.channels.iter().map(|c| c.sum / frames).collect(),
            full: self.channels.iter().map(|c| c.full).sum(),
            correlation: match &self.channels[..] {
                [a, b] if a.squares > 0.0 && b.squares > 0.0 => {
                    Some(self.cross / (a.squares * b.squares).sqrt())
                }
                _ => None,
            },
        }
    }
}

impl Channel {
    fn take<'a>(
        &mut self,
        samples: impl Iterator<Item = &'a f32>,
        filter: &[Biquad; 2],
        between: &[[f32; 2 * REACH]; 3],
        n: usize,
    ) {
        let start = self.tail.len();
        self.tail.reserve(n);
        for &v in samples {
            self.tail.push(v);
            let mut x = f64::from(v);
            self.sum += x;
            self.squares += x * x;
            self.peak = self.peak.max(v.abs());
            // the largest 16 bit value counts as full scale
            self.full += u64::from(v.abs() >= 32_767.0 / 32_768.0);
            for (f, s) in filter.iter().zip(&mut self.state) {
                let y = f[0] * x + s[0];
                s[0] = f[1] * x - f[3] * y + s[1];
                s[1] = f[2] * x - f[4] * y;
                x = y;
            }
            self.block += x * x;
        }
        for w in self.tail.windows(2 * REACH) {
            for f in between {
                let mut sums = [0f32; 8];
                for (a, b) in w.as_chunks::<8>().0.iter().zip(f.as_chunks::<8>().0) {
                    for i in 0..8 {
                        sums[i] += a[i] * b[i];
                    }
                }
                self.true_peak = self.true_peak.max(sums.iter().sum::<f32>().abs());
            }
        }
        self.tail.drain(..self.tail.len() - start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, loud: f64, seconds: f64, phase: f64) -> Vec<f32> {
        (0..(seconds * f64::from(rate)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(rate);
                (loud * (std::f64::consts::TAU * hz * t + phase).sin()) as f32
            })
            .collect()
    }

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by, "{a} instead of {b}");
    }

    #[test]
    fn filters_match_the_recommendation() {
        let f = k_weighting(48_000.0);
        let table = [
            [
                1.535_124_859_586_97,
                -2.691_696_189_406_38,
                1.198_392_810_852_85,
                -1.690_659_293_182_41,
                0.732_480_774_215_85,
            ],
            [1.0, -2.0, 1.0, -1.990_047_454_833_98, 0.990_072_250_366_21],
        ];
        for (a, b) in f.iter().flatten().zip(table.iter().flatten()) {
            near(*a, *b, 1e-7);
        }
    }

    #[test]
    fn a_tone_has_the_loudness_of_the_recommendation() {
        // 997 Hz at full scale in one channel gives -3.01, at every rate
        for rate in [44_100, 48_000, 96_000] {
            let mut m = Meter::new(rate, 1);
            // blocks of odd length must not matter
            for c in tone(rate, 997.0, 1.0, 5.0, 0.0).chunks(777) {
                m.push(c);
            }
            let l = m.finish();
            near(l.integrated.unwrap(), -3.01, 0.03);
            near(l.rms, -3.01, 0.01);
            near(l.crest(), 3.01, 0.01);
            near(l.range.unwrap(), 0.0, 0.05);
            near(l.seconds, 5.0, 1e-9);
        }
    }

    #[test]
    fn quiet_parts_are_left_out() {
        // the second half is 30 dB quieter and must not pull the value down
        let mut m = Meter::new(48_000, 1);
        m.push(&tone(48_000, 997.0, 0.1, 10.0, 0.0));
        m.push(&tone(48_000, 997.0, 0.1 / 31.62, 10.0, 0.0));
        near(m.finish().integrated.unwrap(), -23.01, 0.1);
        let mut m = Meter::new(48_000, 1);
        m.push(&vec![0.0; 48_000]);
        let l = m.finish();
        assert_eq!((l.integrated, l.range, l.max_momentary), (None, None, None));
        assert_eq!(l.sample_peak, f64::NEG_INFINITY);
        assert_eq!(Meter::new(48_000, 2).finish().integrated, None);
    }

    #[test]
    fn peaks_between_the_samples() {
        // a quarter of the rate, 45 degrees off: samples reach 0.707, the wave 1
        let mut m = Meter::new(48_000, 1);
        m.push(&tone(
            48_000,
            12_000.0,
            1.0,
            1.0,
            std::f64::consts::FRAC_PI_4,
        ));
        let l = m.finish();
        near(l.sample_peak, -3.01, 0.01);
        near(l.true_peak, 0.0, 0.1);
        assert_eq!(l.full, 0);
    }

    #[test]
    fn channels_and_offset() {
        let t = tone(48_000, 997.0, 0.5, 2.0, 0.0);
        let stereo = |f: fn(f32) -> f32| {
            let mut m = Meter::new(48_000, 2);
            m.push(&t.iter().flat_map(|v| [*v, f(*v)]).collect::<Vec<_>>());
            m.finish()
        };
        near(stereo(|v| v).correlation.unwrap(), 1.0, 1e-6);
        near(stereo(|v| -v).correlation.unwrap(), -1.0, 1e-6);
        assert_eq!(stereo(|_| 0.0).correlation, None);
        // both channels are 3 dB louder than one
        near(stereo(|v| v).integrated.unwrap(), -6.02, 0.03);
        let l = stereo(|v| v + 0.25);
        near(l.offset[0], 0.0, 1e-4);
        near(l.offset[1], 0.25, 1e-4);
    }
}
