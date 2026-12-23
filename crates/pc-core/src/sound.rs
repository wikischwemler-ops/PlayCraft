//! Sound processing: equalizer and speed change without changing the pitch.
//! All samples are interleaved stereo at 48 kHz.

pub const RATE: f32 = 48_000.0;

pub const BANDS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// Largest boost or cut of a band in dB.
pub const MAX_GAIN: f32 = 12.0;

pub const PRESETS: &[(&str, [f32; 10])] = &[
    ("Flat", [0.0; 10]),
    (
        "More bass",
        [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        "Less bass",
        [-8.0, -6.0, -4.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ),
    (
        "More treble",
        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 5.0, 6.0],
    ),
    (
        "Clear voices",
        [-6.0, -4.0, -2.0, 0.0, 2.0, 4.0, 4.0, 3.0, 0.0, -2.0],
    ),
    (
        "Small speakers",
        [-10.0, -6.0, 3.0, 4.0, 2.0, 0.0, 1.0, 2.0, 3.0, 2.0],
    ),
    (
        "Night",
        [-8.0, -6.0, -3.0, 0.0, 2.0, 3.0, 2.0, 0.0, -2.0, -4.0],
    ),
];

#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    z: [[f32; 2]; 2],
}

/// Ten peaking filters in a row.
#[derive(Default)]
pub struct Equalizer {
    filters: Vec<Biquad>,
    gains: [f32; 10],
}

impl Equalizer {
    pub fn set(&mut self, gains: [f32; 10]) {
        if gains == self.gains {
            return;
        }
        self.gains = gains;
        let old = std::mem::take(&mut self.filters);
        for (i, g) in gains.iter().enumerate() {
            let a = 10f32.powf(g.clamp(-MAX_GAIN, MAX_GAIN) / 40.0);
            let w = std::f32::consts::TAU * BANDS[i] / RATE;
            let alpha = w.sin() / (2.0 * 1.41);
            let a0 = 1.0 + alpha / a;
            self.filters.push(Biquad {
                b: [
                    (1.0 + alpha * a) / a0,
                    -2.0 * w.cos() / a0,
                    (1.0 - alpha * a) / a0,
                ],
                a: [-2.0 * w.cos() / a0, (1.0 - alpha / a) / a0],
                // keeping the state avoids a click when a slider moves
                z: old.get(i).map_or([[0.0; 2]; 2], |f| f.z),
            });
        }
    }

    pub fn process(&mut self, s: &mut [f32]) {
        if self.gains == [0.0; 10] {
            return;
        }
        for f in &mut self.filters {
            for (i, x) in s.iter_mut().enumerate() {
                let z = &mut f.z[i & 1];
                let y = f.b[0] * *x + z[0];
                z[0] = f.b[1] * *x - f.a[0] * y + z[1];
                z[1] = f.b[2] * *x - f.a[1] * y;
                *x = y;
            }
        }
    }
}

const SEQ: usize = 1920; // 40 ms
const OVERLAP: usize = 384; // 8 ms
const SEARCH: usize = 720; // 15 ms

/// Plays faster or slower by leaving out or repeating short pieces that fit
/// together (overlap-add with a search for the best match).
pub struct Stretch {
    speed: f64,
    input: Vec<f32>,
    /// Read position in frames; may lie past the end of `input`.
    pos: f64,
    tail: Vec<f32>,
}

impl Stretch {
    pub fn new(speed: f64) -> Stretch {
        Stretch {
            speed,
            input: Vec::new(),
            pos: 0.0,
            tail: Vec::new(),
        }
    }

    pub fn process(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        if (self.speed - 1.0).abs() < 1e-3 {
            out.extend_from_slice(samples);
            return;
        }
        self.input.extend_from_slice(samples);
        loop {
            let p = self.pos as usize;
            if (p + SEARCH + SEQ) * 2 > self.input.len() {
                break;
            }
            let src = &self.input[p * 2..];
            let off = if self.tail.is_empty() {
                0
            } else {
                best_offset(&self.tail, src)
            };
            let seg = &src[off * 2..(off + SEQ) * 2];
            if self.tail.is_empty() {
                out.extend_from_slice(&seg[..OVERLAP * 2]);
            } else {
                for i in 0..OVERLAP * 2 {
                    let k = (i / 2) as f32 / OVERLAP as f32;
                    out.push(self.tail[i] * (1.0 - k) + seg[i] * k);
                }
            }
            out.extend_from_slice(&seg[OVERLAP * 2..(SEQ - OVERLAP) * 2]);
            self.tail.clear();
            self.tail.extend_from_slice(&seg[(SEQ - OVERLAP) * 2..]);
            self.pos += (SEQ - OVERLAP) as f64 * self.speed;
        }
        let drop = (self.pos as usize * 2).min(self.input.len());
        self.input.drain(..drop);
        self.pos -= (drop / 2) as f64;
    }
}

fn best_offset(tail: &[f32], src: &[f32]) -> usize {
    let (mut best, mut at) = (f32::MIN, 0);
    for off in (0..SEARCH).step_by(2) {
        let (mut dot, mut energy) = (0.0, 1e-6);
        for i in (0..OVERLAP * 2).step_by(8) {
            let s = src[off * 2 + i];
            dot += tail[i] * s;
            energy += s * s;
        }
        let score = dot / energy.sqrt();
        if score > best {
            (best, at) = (score, off);
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, secs: f32) -> Vec<f32> {
        (0..(RATE * secs) as usize)
            .flat_map(|i| {
                let v = (i as f32 * hz * std::f32::consts::TAU / RATE).sin() * 0.5;
                [v, v]
            })
            .collect()
    }
    fn crossings(s: &[f32]) -> usize {
        let l: Vec<f32> = s.iter().step_by(2).copied().collect();
        l.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count()
    }
    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn speed_keeps_the_pitch() {
        for speed in [0.25, 0.5, 1.5, 2.0] {
            let src = tone(440.0, 2.0);
            let mut s = Stretch::new(speed);
            let mut out = Vec::new();
            for c in src.chunks(2048) {
                s.process(c, &mut out);
            }
            let secs = out.len() as f64 / 2.0 / RATE as f64;
            assert!(
                (secs - 2.0 / speed).abs() < 0.12 / speed,
                "{speed}: {secs} s"
            );
            let hz = crossings(&out) as f64 / secs;
            assert!((hz - 440.0).abs() < 8.0, "{speed}: {hz} Hz");
        }
    }

    #[test]
    fn equalizer_changes_its_band_only() {
        let mut g = [0.0; 10];
        g[5] = 12.0;
        for (hz, want) in [(1000.0, 3.98), (62.0, 1.0)] {
            let mut e = Equalizer::default();
            e.set(g);
            let mut s = tone(hz, 0.5);
            let before = rms(&s);
            e.process(&mut s);
            let k = rms(&s) / before;
            assert!((k / want - 1.0).abs() < 0.06, "{hz} Hz: {k}");
        }
    }
}
