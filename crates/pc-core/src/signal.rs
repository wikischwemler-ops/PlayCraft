//! Measurements of the wave itself: phase, envelope and how two channels belong
//! together.

use crate::sound::RATE;
use crate::spectrum::fft;
use std::f32::consts::PI;

/// The signal and, as second part, the same turned by a quarter of a period. Both
/// together have the length of the envelope. The length must be a power of two; the
/// first and last few hundred values suffer from the cut ends. Only sound up to
/// `highest` Hz counts, half an octave above it there is nothing left.
pub fn analytic(samples: &[f32], highest: f32) -> Vec<[f32; 2]> {
    let n = samples.len();
    let mut re = samples.to_vec();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    for k in 1..n / 2 {
        let hz = k as f32 * RATE / n as f32;
        let over = ((hz / highest - 1.0) / 0.5).clamp(0.0, 1.0);
        let keep = 1.0 + (PI * over).cos();
        re[k] *= keep;
        im[k] *= keep;
        re[n - k] = 0.0;
        im[n - k] = 0.0;
    }
    if highest < RATE / 2.0 {
        re[n / 2] = 0.0;
        im[n / 2] = 0.0;
    }
    // backwards with the same transform
    im.iter_mut().for_each(|v| *v = -*v);
    fft(&mut re, &mut im);
    let k = 1.0 / n as f32;
    re.iter().zip(&im).map(|(a, b)| [a * k, -b * k]).collect()
}

/// 1 the same in both channels, 0 nothing in common, -1 opposite. None if one of them
/// is silent.
pub fn correlation(samples: &[[f32; 2]]) -> Option<f32> {
    let mut s = [0.0f64; 3];
    for [l, r] in samples {
        let (l, r) = (*l as f64, *r as f64);
        s[0] += l * l;
        s[1] += r * r;
        s[2] += l * r;
    }
    let quiet = samples.len() as f64 * 1e-10;
    (s[0] > quiet && s[1] > quiet).then(|| (s[2] / (s[0] * s[1]).sqrt()) as f32)
}

/// Delay in samples, at most `most`, after which the signal has nothing in common with
/// itself: the first zero of the autocorrelation. A quarter of a period for a tone.
pub fn delay(samples: &[f32], most: usize) -> Option<f32> {
    let n = samples.len().checked_sub(most)?;
    let at = |lag: usize| -> f32 {
        let late = &samples[lag..lag + n];
        samples[..n].iter().zip(late).map(|(a, b)| a * b).sum()
    };
    let mut before = at(0);
    if before <= n as f32 * 1e-10 {
        return None;
    }
    for lag in 1..=most {
        let v = at(lag);
        if v <= 0.0 {
            return Some(lag as f32 - 1.0 + before / (before - v));
        }
        before = v;
    }
    Some(most as f32)
}

/// Root mean square of both channels in dB, a sine at full scale has 0.
pub fn rms_db(samples: &[[f32; 2]]) -> [f32; 2] {
    let n = samples.len().max(1) as f32;
    [0, 1].map(|c| {
        let p = samples.iter().map(|s| s[c] * s[c]).sum::<f32>() / n;
        10.0 * (2.0 * p).max(1e-12).log10()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn tone(hz: f32, loud: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| loud * (TAU * hz * i as f32 / RATE).sin())
            .collect()
    }

    #[test]
    fn a_tone_has_a_level_envelope() {
        let s = tone(437.0, 0.3, 8192);
        let a = analytic(&s, RATE);
        for i in 1024..7168 {
            assert!((a[i][0] - s[i]).abs() < 1e-3);
            assert!(
                (a[i][0].hypot(a[i][1]) - 0.3).abs() < 0.006,
                "{i}: {:?}",
                a[i]
            );
            // a quarter of a period behind the sine
            let want = -0.3 * (TAU * 437.0 * i as f32 / RATE).cos();
            assert!((a[i][1] - want).abs() < 0.006, "{i}");
        }
    }

    #[test]
    fn high_sound_is_left_out() {
        let low = tone(200.0, 0.3, 8192);
        let high = tone(3000.0, 0.3, 8192);
        let both: Vec<f32> = low.iter().zip(&high).map(|(a, b)| a + b).collect();
        let a = analytic(&both, 500.0);
        for i in 1024..7168 {
            assert!((a[i][0] - low[i]).abs() < 0.003, "{i}");
            assert!((a[i][0].hypot(a[i][1]) - 0.3).abs() < 0.006, "{i}");
        }
    }

    #[test]
    fn channels_belong_together() {
        let s = tone(440.0, 0.3, 4800);
        let pair = |f: fn(f32) -> f32| s.iter().map(|v| [*v, f(*v)]).collect::<Vec<_>>();
        assert!((correlation(&pair(|v| v * 0.5)).unwrap() - 1.0).abs() < 1e-5);
        assert!((correlation(&pair(|v| -v)).unwrap() + 1.0).abs() < 1e-5);
        assert_eq!(correlation(&pair(|_| 0.0)), None);
        assert_eq!(correlation(&[]), None);
        let other: Vec<[f32; 2]> = s
            .iter()
            .zip(tone(660.0, 0.3, 4800))
            .map(|(a, b)| [*a, b])
            .collect();
        assert!(correlation(&other).unwrap().abs() < 1e-3);
        let [l, r] = rms_db(&pair(|v| v * 0.1));
        assert!(
            (l + 10.46).abs() < 0.02 && (r + 30.46).abs() < 0.02,
            "{l} {r}"
        );
    }

    #[test]
    fn delay_is_a_quarter_of_a_period() {
        for hz in [110.0, 440.0, 1000.0] {
            let d = delay(&tone(hz, 0.2, 4096), 800).unwrap();
            assert!((d - RATE / hz / 4.0).abs() < 0.03 * RATE / hz, "{hz}: {d}");
            // plotted against itself it is a circle then
            let s = tone(hz, 0.2, 4096);
            let d = d.round() as usize;
            for i in d..4096 {
                assert!((s[i].hypot(s[i - d]) - 0.2).abs() < 0.03, "{hz} {i}");
            }
        }
        assert_eq!(delay(&[0.0; 4096], 800), None);
    }
}
