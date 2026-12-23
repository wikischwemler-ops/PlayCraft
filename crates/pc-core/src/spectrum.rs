//! Loudness per pitch for the moving bars, from a fast Fourier transform.

use crate::sound::RATE;
use std::f32::consts::{PI, TAU};

/// Samples looked at together: 85 ms, enough to tell low notes apart.
pub const SIZE: usize = 4096;
/// Quietest level that still shows, in dB below full scale.
const FLOOR: f32 = -72.0;

/// In-place radix-2 transform. The length must be a power of two.
pub(crate) fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        for k in 0..half {
            let (s, c) = (-TAU * k as f32 / len as f32).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + half;
                let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

/// 0 to 1 for the power of a band around step `at` of the transform.
fn shown(power: f32, at: f32) -> f32 {
    // music gets quieter towards high notes: lift them by 3 dB per octave
    let tilt = 3.0 * (at / (1000.0 * SIZE as f32 / RATE)).log2();
    let db = 10.0 * power.max(1e-12).log10() + tilt;
    (1.0 - db / FLOOR).clamp(0.0, 1.0)
}

fn hann(i: usize) -> f32 {
    // so a note does not smear over all bars
    0.5 - 0.5 * (TAU * i as f32 / SIZE as f32).cos()
}

/// Where a range of pitches comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Source {
    /// 0 to 1, like the bars.
    pub level: f32,
    /// -1 only in the left channel, 1 only in the right one.
    pub side: f32,
    /// 1 the same in both channels, -1 the opposite. Together with `side` this is
    /// the direction a surround decoder finds: opposite sound comes from behind. Both
    /// near 0 means sound without a direction, like the echo of a hall.
    pub front: f32,
}

/// `bands` places for equal musical steps between `low` and `high` Hz, from pairs of
/// left and right samples.
pub fn sources(samples: &[[f32; 2]], bands: usize, low: f32, high: f32) -> Vec<Source> {
    let (mut re, mut im) = (vec![0.0; SIZE], vec![0.0; SIZE]);
    let s = &samples[samples.len().saturating_sub(SIZE)..];
    let from = SIZE - s.len();
    for (i, [l, r]) in s.iter().enumerate() {
        let w = hann(from + i);
        (re[from + i], im[from + i]) = (l * w, r * w);
    }
    fft(&mut re, &mut im);
    let scale = (2.0 / SIZE as f32).powi(2);
    // left, right and what both have in common, told apart by symmetry
    let part = |k: usize| {
        let m = SIZE - k;
        let (lr, li) = (re[k] + re[m], im[k] - im[m]);
        let (rr, ri) = (im[k] + im[m], re[m] - re[k]);
        [
            (lr * lr + li * li) * scale,
            (rr * rr + ri * ri) * scale,
            (lr * rr + li * ri) * scale,
        ]
    };
    let edge = |k: usize| low * (high / low).powf(k as f32 / bands as f32) * SIZE as f32 / RATE;
    (0..bands)
        .map(|b| {
            let (a, z) = (edge(b), edge(b + 1));
            let first = (a.round().max(1.0) as usize).min(SIZE / 2 - 1);
            let last = (z.round() as usize).clamp(first + 1, SIZE / 2);
            let (mut most, mut sum) = (0.0f32, [0.0f32; 3]);
            for k in first..last {
                let p = part(k);
                most = most.max((p[0] + p[1]) / 2.0);
                for (s, v) in sum.iter_mut().zip(p) {
                    *s += v;
                }
            }
            let all = sum[0] + sum[1];
            if all < 1e-12 {
                return Source::default();
            }
            Source {
                level: shown(most, (a + z) / 2.0),
                side: (sum[1] - sum[0]) / all,
                front: 2.0 * sum[2] / all,
            }
        })
        .collect()
}

/// `bars` levels from 0 to 1 for equal musical steps between `low` and `high` Hz.
/// `samples` is one channel; shorter input counts as silence before it.
pub fn levels(samples: &[f32], bars: usize, low: f32, high: f32) -> Vec<f32> {
    let mut re = vec![0.0; SIZE];
    let s = &samples[samples.len().saturating_sub(SIZE)..];
    let from = SIZE - s.len();
    for (i, v) in s.iter().enumerate() {
        re[from + i] = v * hann(from + i);
    }
    let mut im = vec![0.0; SIZE];
    fft(&mut re, &mut im);
    let power: Vec<f32> = (0..SIZE / 2)
        // a full-scale tone gives 1
        .map(|i| (re[i] * re[i] + im[i] * im[i]) * (4.0 / SIZE as f32).powi(2))
        .collect();
    let bin = |hz: f32| hz * SIZE as f32 / RATE;
    (0..bars)
        .map(|b| {
            let edge = |k: usize| low * (high / low).powf(k as f32 / bars as f32);
            let (a, z) = (bin(edge(b)), bin(edge(b + 1)));
            let first = a.round().max(1.0) as usize;
            let last = (z.round() as usize).min(SIZE / 2);
            let p = if last > first {
                power[first..last].iter().fold(0.0f32, |m, v| m.max(*v))
            } else {
                // low bars are narrower than one step of the transform
                let x = ((a + z) / 2.0).clamp(1.0, (SIZE / 2 - 2) as f32);
                let f = 0.5 - 0.5 * (x.fract() * PI).cos();
                power[x as usize] * (1.0 - f) + power[x as usize + 1] * f
            };
            shown(p, (a + z) / 2.0)
        })
        .collect()
}

/// Exact levels, without the smoothing and lifting of the bars: Hann window, a sine
/// at full scale has 0 dB.
pub struct Analyser {
    window: Vec<f32>,
}

impl Analyser {
    /// `size` must be a power of two.
    pub fn new(size: usize) -> Analyser {
        let step = std::f64::consts::TAU / size as f64;
        Analyser {
            window: (0..size)
                .map(|i| (0.5 - 0.5 * (step * i as f64).cos()) as f32)
                .collect(),
        }
    }

    pub fn size(&self) -> usize {
        self.window.len()
    }

    /// Mean power of the channels for every step of `rate / size` Hz. `samples` are
    /// interleaved and hold at least `size` per channel.
    pub fn power(&self, samples: &[f32], channels: usize) -> Vec<f32> {
        let n = self.size();
        let mut out = vec![0.0f32; n / 2 + 1];
        // the window halves a sine and the transform splits it into two halves
        let scale = (4.0 / n as f32).powi(2) / channels as f32;
        for c in (0..channels).step_by(2) {
            // two channels in one transform, told apart by symmetry
            let pick = |c: usize| -> Vec<f32> {
                if c >= channels {
                    return vec![0.0; n];
                }
                let s = samples.iter().skip(c).step_by(channels);
                s.zip(&self.window).map(|(v, w)| v * w).collect()
            };
            let (mut re, mut im) = (pick(c), pick(c + 1));
            fft(&mut re, &mut im);
            for (k, o) in out.iter_mut().enumerate() {
                let m = (n - k) % n;
                let p = re[k] * re[k] + im[k] * im[k] + re[m] * re[m] + im[m] * im[m];
                *o += p / 2.0 * scale;
            }
        }
        out
    }

    /// Power of the left and the right channel for every step of `RATE / size` Hz, in
    /// each a sine at full scale has 1. Shorter input counts as silence before it.
    pub fn both(&self, samples: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let n = self.size();
        let s = &samples[samples.len().saturating_sub(n)..];
        let from = n - s.len();
        let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
        for (i, [l, r]) in s.iter().enumerate() {
            let w = self.window[from + i];
            (re[from + i], im[from + i]) = (l * w, r * w);
        }
        fft(&mut re, &mut im);
        let scale = (2.0 / n as f32).powi(2);
        (0..=n / 2)
            .map(|k| {
                let m = (n - k) % n;
                let (lr, li) = (re[k] + re[m], im[k] - im[m]);
                let (rr, ri) = (im[k] + im[m], re[m] - re[k]);
                [(lr * lr + li * li) * scale, (rr * rr + ri * ri) * scale]
            })
            .collect()
    }
}

/// Exact place and level in dB of the tone around step `k`, which must be higher than
/// the steps beside it.
pub fn peak(power: &[f32], k: usize) -> (f32, f32) {
    // with this window the two highest steps tell the exact place and height
    let (left, right) = (power[k - 1], power[k + 1]);
    let r = (left.max(right) / power[k]).sqrt();
    let d = ((2.0 * r - 1.0) / (r + 1.0)).clamp(0.0, 0.5);
    let lost = if d > 0.0 {
        PI * d * (1.0 - d * d) / (PI * d).sin()
    } else {
        1.0
    };
    let d = if left > right { -d } else { d };
    (k as f32 + d, power_db(power[k]) + 20.0 * lost.log10())
}

fn is_peak(power: &[f32], k: usize) -> bool {
    k > 0 && k + 1 < power.len() && power[k] > power[k - 1] && power[k] >= power[k + 1]
}

/// Highest level in dB and its exact frequency for each of `n` equal musical steps
/// between `low` and `high` Hz, from powers up to half of `RATE`.
pub fn bands(power: &[f32], n: usize, low: f32, high: f32) -> Vec<(f32, f32)> {
    let bin = (power.len() - 1) as f32 * 2.0 / RATE;
    let edge = |k: f32| low * (high / low).powf(k / n as f32) * bin;
    (0..n)
        .map(|b| {
            let first = edge(b as f32).ceil().max(1.0) as usize;
            let last = (edge(b as f32 + 1.0).ceil() as usize).min(power.len());
            match (first..last).max_by(|a, b| power[*a].total_cmp(&power[*b])) {
                Some(k) if is_peak(power, k) => {
                    let (at, db) = peak(power, k);
                    (db, at / bin)
                }
                Some(k) => (power_db(power[k]), k as f32 / bin),
                None => {
                    // narrower than one step of the transform
                    let x = edge(b as f32 + 0.5).clamp(0.0, (power.len() - 2) as f32);
                    let (a, z) = (power[x as usize], power[x as usize + 1]);
                    let db = power_db(a) * (1.0 - x.fract()) + power_db(z) * x.fract();
                    (db, x / bin)
                }
            }
        })
        .collect()
}

/// A note that sounds: level in dB, hundredths of a semitone beside its exact pitch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub db: f32,
    pub cents: f32,
}

/// Strongest tone of every semitone from MIDI note `first` on.
pub fn tones(power: &[f32], first: i32, count: usize) -> Vec<Option<Tone>> {
    let hz = RATE / 2.0 / (power.len() - 1) as f32;
    let mut out: Vec<Option<Tone>> = vec![None; count];
    let place = |f: f32| 69.0 + 12.0 * (f / 440.0).log2();
    let step = |note: f32| (440.0 * 2f32.powf((note - 69.0) / 12.0) / hz) as usize;
    let last = step((first + count as i32) as f32).min(power.len() - 2);
    for k in step(first as f32 - 0.5).max(1)..=last {
        if power[k] < 1e-10 || !is_peak(power, k) {
            continue;
        }
        // The window leaves small waves beside every tone, 31 dB below it and
        // falling by 18 dB per octave. They are no notes.
        let wave = (2..=48usize).any(|d| {
            let near = power[k.saturating_sub(d)].max(*power.get(k + d).unwrap_or(&0.0));
            power[k] < near * 0.0016 * (2.4 / d as f32).powi(6).min(1.0)
        });
        if wave {
            continue;
        }
        let (at, db) = peak(power, k);
        let note = place(at * hz);
        let i = note.round() as i32 - first;
        if let Some(slot) = usize::try_from(i).ok().and_then(|i| out.get_mut(i)) {
            if slot.is_none_or(|t| t.db < db) {
                let cents = (note - note.round()) * 100.0;
                *slot = Some(Tone { db, cents });
            }
        }
    }
    out
}

/// Level in dB and its exact frequency over pitch and side: `rows` equal musical steps between `low` and `high`
/// Hz, each with `columns` places from only left to only right. The side comes from
/// the levels alone, so opposite sound of equal level lies in the middle. Places
/// without sound have -120 dB.
pub fn field(
    power: &[[f32; 2]],
    rows: usize,
    columns: usize,
    low: f32,
    high: f32,
) -> Vec<Vec<(f32, f32)>> {
    let bin = (power.len() - 1) as f32 * 2.0 / RATE;
    let mean: Vec<f32> = power.iter().map(|[l, r]| (l + r) / 2.0).collect();
    let mut out = vec![vec![(-120.0, 0.0); columns]; rows];
    for (k, [l, r]) in power.iter().enumerate().skip(1) {
        let row = (k as f32 / bin / low).ln() / (high / low).ln() * rows as f32;
        if row < 0.0 || row >= rows as f32 || mean[k] < 1e-12 {
            continue;
        }
        let side = ((r - l) / (r + l)).clamp(-1.0, 1.0).asin() / PI + 0.5;
        let column = (side * (columns - 1) as f32).round() as usize;
        let (at, db) = if is_peak(&mean, k) {
            peak(&mean, k)
        } else {
            (k as f32, power_db(mean[k]))
        };
        let cell: &mut (f32, f32) = &mut out[row as usize][column];
        if db > cell.0 {
            *cell = (db, at / bin);
        }
    }
    out
}

pub fn power_db(p: f32) -> f32 {
    10.0 * p.max(1e-20).log10()
}

/// Frequency and level of the strongest tone from 10 Hz on, more exact than the
/// steps of the transform.
pub fn strongest(power: &[f32], hz_per_step: f32) -> Option<(f32, f32)> {
    let first = ((10.0 / hz_per_step).ceil() as usize).max(1);
    let k =
        (first..power.len().saturating_sub(1)).max_by(|a, b| power[*a].total_cmp(&power[*b]))?;
    let level = power_db(power[k]);
    if level < -100.0 {
        return None;
    }
    let (at, level) = peak(power, k);
    Some((at * hz_per_step, level))
}

/// Nearest note and how far off it is, in hundredths of a semitone (A4 = 440 Hz).
pub fn note(hz: f32) -> (String, i32) {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let n = 69.0 + 12.0 * (hz / 440.0).log2();
    let near = n.round() as i32;
    let name = NAMES[near.rem_euclid(12) as usize];
    (
        format!("{name}{}", near.div_euclid(12) - 1),
        ((n - near as f32) * 100.0).round() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, loud: f32) -> Vec<f32> {
        (0..SIZE)
            .map(|i| loud * (TAU * hz * i as f32 / RATE).sin())
            .collect()
    }

    fn top(v: &[f32]) -> usize {
        (0..v.len()).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap()
    }

    #[test]
    fn transform_matches_the_slow_sum() {
        let x: Vec<f32> = (0..64)
            .map(|i| ((i * 37 % 19) as f32) / 19.0 - 0.4)
            .collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; 64]);
        fft(&mut re, &mut im);
        for k in 0..64 {
            let (mut a, mut b) = (0.0f64, 0.0f64);
            for (i, v) in x.iter().enumerate() {
                let w = -std::f64::consts::TAU * (k * i) as f64 / 64.0;
                a += *v as f64 * w.cos();
                b += *v as f64 * w.sin();
            }
            assert!((re[k] as f64 - a).abs() < 1e-4 && (im[k] as f64 - b).abs() < 1e-4);
        }
    }

    #[test]
    fn a_tone_lights_its_own_bar() {
        // ten bars, one octave each, around the bands of the equalizer
        let (low, high) = (22.1, 22.1 * 1024.0);
        for (i, hz) in [
            31.25f32, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
        ]
        .iter()
        .enumerate()
        {
            assert_eq!(top(&levels(&tone(*hz, 0.5), 10, low, high)), i, "{hz} Hz");
        }
        let v = levels(&tone(1000.0, 1.0), 10, low, high);
        assert!(v[5] > 0.97 && v[1] < 0.2, "{v:?}");
        // 36 dB less is half of the height
        let v = levels(&tone(1000.0, 0.0158), 10, low, high);
        assert!((v[5] - 0.5).abs() < 0.03, "{v:?}");
    }

    #[test]
    fn sound_is_found_where_it_comes_from() {
        let (low, high) = (22.1, 22.1 * 1024.0);
        // gain left and right, then the angle in degrees: 0 in front, 90 right
        for (l, r, angle) in [
            (1.0f32, 1.0f32, 0.0f32),
            (1.0, 0.0, -90.0),
            (0.0, 1.0, 90.0),
            (0.924, 0.383, -45.0),
            (1.0, -1.0, 180.0),
        ] {
            let s: Vec<[f32; 2]> = tone(1000.0, 0.5).iter().map(|v| [v * l, v * r]).collect();
            let v = sources(&s, 10, low, high)[5];
            let found = v.side.atan2(v.front).to_degrees();
            let off = (found - angle + 540.0).rem_euclid(360.0) - 180.0;
            assert!(off.abs() < 1.0 && v.level > 0.85, "{l} {r}: {found} {v:?}");
        }
        // two different tones of one band: heard on both sides, no common direction
        let s: Vec<[f32; 2]> = tone(900.0, 0.5)
            .into_iter()
            .zip(tone(1150.0, 0.5))
            .map(|(a, b)| [a, b])
            .collect();
        let v = sources(&s, 10, low, high)[5];
        assert!(v.side.abs() < 0.05 && v.front.abs() < 0.05, "{v:?}");
        // the levels are those of the bars
        let one = tone(300.0, 0.1);
        let both: Vec<[f32; 2]> = one.iter().map(|v| [*v, *v]).collect();
        let (a, b) = (sources(&both, 10, low, high), levels(&one, 10, low, high));
        assert!((a[3].level - b[3]).abs() < 0.01, "{a:?} {b:?}");
        assert_eq!(sources(&[], 10, low, high), [Source::default(); 10]);
    }

    #[test]
    fn silence_and_short_input() {
        assert!(levels(&[], 48, 40.0, 16000.0).iter().all(|v| *v == 0.0));
        assert!(levels(&[0.0; 100], 48, 40.0, 16000.0)
            .iter()
            .all(|v| *v == 0.0));
    }

    #[test]
    fn exact_levels() {
        let a = Analyser::new(8192);
        let step = 44_100.0 / 8192.0;
        for (hz, loud, level) in [
            (1000.0f32, 0.1f32, -20.0f32),
            (440.0, 1.0, 0.0),
            (61.3, 0.5, -6.02),
        ] {
            let s: Vec<f32> = (0..8192)
                .flat_map(|i| {
                    let v = loud
                        * (std::f64::consts::TAU * hz as f64 * i as f64 / 44_100.0).sin() as f32;
                    [v, v]
                })
                .collect();
            let (f, l) = strongest(&a.power(&s, 2), step).unwrap();
            assert!(
                (f - hz).abs() < 0.05 && (l - level).abs() < 0.02,
                "{hz}: {f} {l}"
            );
            // the same tone in one of two channels has half the mean power
            let one: Vec<f32> = s
                .iter()
                .enumerate()
                .map(|(i, v)| if i % 2 == 0 { *v } else { 0.0 })
                .collect();
            let (_, l) = strongest(&a.power(&one, 2), step).unwrap();
            assert!((l - level + 3.01).abs() < 0.02, "{hz}: {l}");
        }
        assert_eq!(strongest(&a.power(&[0.0; 8192], 1), step), None);
    }

    fn pairs(n: usize, parts: &[(f32, f32, f32)]) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                parts.iter().fold([0.0, 0.0], |[l, r], (hz, a, b)| {
                    let t = std::f64::consts::TAU * *hz as f64 * i as f64 / RATE as f64;
                    let v = t.sin() as f32;
                    [l + a * v, r + b * v]
                })
            })
            .collect()
    }

    fn mean(p: &[[f32; 2]]) -> Vec<f32> {
        p.iter().map(|[l, r]| (l + r) / 2.0).collect()
    }

    #[test]
    fn bands_show_real_levels() {
        let a = Analyser::new(SIZE);
        for (hz, l, r, want) in [
            (1000.0f32, 0.1f32, 0.1f32, -20.0f32),
            (100.0, 1.0, 1.0, 0.0),
            (7003.0, 0.5, 0.5, -6.02),
            // only one channel: half of the power
            (1000.0, 0.1, 0.0, -23.01),
            // opposite sound does not vanish
            (1000.0, 0.1, -0.1, -20.0),
        ] {
            let v = bands(&mean(&a.both(&pairs(SIZE, &[(hz, l, r)]))), 120, 20.0, 20e3);
            let at = (hz / 20.0).ln() / 1000f32.ln() * 120.0;
            let hz_found: Vec<f32> = v.iter().map(|b| b.1).collect();
            let v: Vec<f32> = v.iter().map(|b| b.0).collect();
            let top = top(&v);
            assert!((hz_found[top] - hz).abs() < 0.5, "{hz}: {}", hz_found[top]);
            assert!((top as f32 + 0.5 - at).abs() < 1.6, "{hz}: {top} {at}");
            assert!((v[top] - want).abs() < 0.3, "{hz}: {}", v[top]);
        }
    }

    #[test]
    fn neighbours_on_the_piano_stay_apart() {
        // C2 and C#2, the lowest pair of the helix
        let (c, d) = (65.406, 69.296);
        let s = pairs(32768, &[(c, 0.3, 0.3), (d, 0.1, 0.1), (441.27, 0.1, 0.1)]);
        let t = tones(&mean(&Analyser::new(32768).both(&s)), 36, 72);
        let (a, b) = (t[0].unwrap(), t[1].unwrap());
        assert!((a.db + 10.46).abs() < 0.8 && a.cents.abs() < 12.0, "{a:?}");
        assert!((b.db + 20.0).abs() < 1.5 && b.cents.abs() < 25.0, "{b:?}");
        let a4 = t[33].unwrap();
        assert!(
            (a4.db + 20.0).abs() < 0.1 && (a4.cents - 5.0).abs() < 0.3,
            "{a4:?}"
        );
        // and nothing else sounds
        let loud = t.iter().flatten().filter(|t| t.db > -70.0).count();
        assert_eq!(loud, 3, "{t:?}");
    }

    #[test]
    fn field_finds_side_and_level() {
        let half = 0.1 * std::f32::consts::FRAC_1_SQRT_2;
        let s = pairs(
            SIZE,
            &[(200.0, 0.1, 0.0), (1000.0, half, half), (5000.0, 0.0, 0.1)],
        );
        let f = field(&Analyser::new(SIZE).both(&s), 60, 41, 40.0, 16e3);
        for (hz, column) in [(200.0f32, 0usize), (1000.0, 20), (5000.0, 40)] {
            let row = ((hz / 40.0).ln() / 400f32.ln() * 60.0) as usize;
            let near = &f[row - 1..=row + 1];
            let best = near
                .iter()
                .max_by(|a, b| a[column].0.total_cmp(&b[column].0));
            let best = best.unwrap();
            assert!(
                (best[column].1 - hz).abs() < 0.5,
                "{hz}: {:?}",
                best[column]
            );
            let best: Vec<f32> = best.iter().map(|c| c.0).collect();
            assert_eq!(top(&best), column, "{hz}");
            // the same power, whatever the side
            assert!((best[column] + 23.01).abs() < 0.3, "{hz}: {}", best[column]);
        }
    }

    #[test]
    fn notes() {
        assert_eq!(note(440.0), ("A4".into(), 0));
        assert_eq!(note(261.63), ("C4".into(), 0));
        assert_eq!(note(27.5), ("A0".into(), 0));
        assert_eq!(note(445.0), ("A4".into(), 20));
    }
}
