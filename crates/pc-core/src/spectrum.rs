//! Loudness per pitch for the moving bars, from a fast Fourier transform.

use crate::sound::RATE;
use std::f32::consts::{PI, TAU};

/// Samples looked at together: 85 ms, enough to tell low notes apart.
pub const SIZE: usize = 4096;
/// Quietest level that still shows, in dB below full scale.
const FLOOR: f32 = -72.0;

/// In-place radix-2 transform. The length must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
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

/// `bars` levels from 0 to 1 for equal musical steps between `low` and `high` Hz.
/// `samples` is one channel; shorter input counts as silence before it.
pub fn levels(samples: &[f32], bars: usize, low: f32, high: f32) -> Vec<f32> {
    let mut re = vec![0.0; SIZE];
    let s = &samples[samples.len().saturating_sub(SIZE)..];
    let from = SIZE - s.len();
    for (i, v) in s.iter().enumerate() {
        // Hann window, so a note does not smear over all bars
        let w = 0.5 - 0.5 * (TAU * (from + i) as f32 / SIZE as f32).cos();
        re[from + i] = v * w;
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
            // music gets quieter towards high notes: lift them by 3 dB per octave
            let tilt = 3.0 * ((a + z) / 2.0 / bin(1000.0)).log2();
            let db = 10.0 * p.max(1e-12).log10() + tilt;
            (1.0 - db / FLOOR).clamp(0.0, 1.0)
        })
        .collect()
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
    fn silence_and_short_input() {
        assert!(levels(&[], 48, 40.0, 16000.0).iter().all(|v| *v == 0.0));
        assert!(levels(&[0.0; 100], 48, 40.0, 16000.0)
            .iter()
            .all(|v| *v == 0.0));
    }
}
