//! Which of the twelve notes sound together, and the name of their chord.

use crate::spectrum::Tone;

pub const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Quieter tones do not count, in dB.
const QUIET: f32 = -60.0;

/// How strong each of the twelve notes is, from C on, the strongest has 1. `tones` are
/// semitones from the MIDI note `first` on. Every tone of an instrument brings higher
/// ones with it (octave, fifth, third); they are taken away before.
pub fn notes(tones: &[Option<Tone>], first: i32) -> [f32; 12] {
    let mut left: Vec<f32> = tones
        .iter()
        .map(|t| match t {
            Some(t) if t.db > QUIET => 10f32.powf(t.db / 20.0),
            _ => 0.0,
        })
        .collect();
    for i in 0..left.len() {
        let v = left[i];
        for (up, share) in [
            (12, 0.6),
            (19, 0.45),
            (24, 0.35),
            (28, 0.3),
            (31, 0.25),
            (34, 0.2),
            (36, 0.2),
        ] {
            if let Some(o) = left.get_mut(i + up) {
                *o = (*o - v * share).max(0.0);
            }
        }
    }
    let mut out = [0.0f32; 12];
    for (i, v) in left.iter().enumerate() {
        let n = (first + i as i32).rem_euclid(12) as usize;
        out[n] = out[n].max(*v);
    }
    let top = out.iter().fold(0.0f32, |a, b| a.max(*b));
    if top > 0.0 {
        // the ear hears a tone of a tenth of the size clearly
        out.iter_mut().for_each(|v| *v = (*v / top).sqrt());
    }
    out
}

/// The chord that fits these notes best, such as "Am" or "G7". None if none fits well.
pub fn chord(notes: &[f32; 12]) -> Option<String> {
    // simple ones first: a richer one must fit clearly better
    const KINDS: [(&str, &[usize], f32); 7] = [
        ("", &[0, 4, 7], 0.0),
        ("m", &[0, 3, 7], 0.0),
        ("7", &[0, 4, 7, 10], 0.02),
        ("m7", &[0, 3, 7, 10], 0.02),
        ("maj7", &[0, 4, 7, 11], 0.02),
        ("dim", &[0, 3, 6], 0.02),
        ("sus4", &[0, 5, 7], 0.02),
    ];
    let size = notes.iter().map(|v| v * v).sum::<f32>().sqrt();
    if size <= 0.0 {
        return None;
    }
    let mut best = (0.78, None);
    for root in 0..12 {
        for (kind, steps, less) in KINDS {
            // a fifth alone or two neighbours are no chord
            if steps.iter().any(|s| notes[(root + s) % 12] < 0.35) {
                continue;
            }
            let sum: f32 = steps.iter().map(|s| notes[(root + s) % 12]).sum();
            // the root of a chord is seldom its weakest note
            let fit = sum / size / (steps.len() as f32).sqrt() - less + 0.01 * notes[root];
            if fit > best.0 {
                best = (fit, Some(format!("{}{kind}", NAMES[root])));
            }
        }
    }
    best.1
}

/// Follows the chords of a song. Notes that are played one after the other count
/// together, and a name stays for a moment, so it can be read.
#[derive(Clone, Debug, Default)]
pub struct Chords {
    memory: [f32; 12],
    maybe: Option<String>,
    since: f32,
    pub name: Option<String>,
}

impl Chords {
    /// Seconds until a note is nearly forgotten, and that a name stays without a new one.
    const MEMORY: f32 = 0.8;
    const STAY: f32 = 1.5;

    /// `notes` are heard `dt` seconds after the last ones.
    pub fn hear(&mut self, notes: &[f32; 12], dt: f32) {
        let left = (-dt / Self::MEMORY).exp();
        for (m, n) in self.memory.iter_mut().zip(notes) {
            *m = (*m * left).max(*n);
        }
        let new = chord(&self.memory);
        self.since += dt;
        // a name must be found twice
        if new.is_some() && (new == self.maybe || self.name.is_none()) {
            self.name.clone_from(&new);
            self.since = 0.0;
        } else if self.since > Self::STAY {
            self.name = None;
        }
        self.maybe = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::RATE;
    use crate::spectrum::{tones, Analyser};
    use std::f32::consts::TAU;

    /// Notes as an instrument plays them, with six partial tones each.
    fn heard(midi: &[i32]) -> [f32; 12] {
        const N: usize = 32768;
        let s: Vec<[f32; 2]> = (0..N)
            .map(|i| {
                let v = midi.iter().map(|m| {
                    let hz = 440.0 * 2f32.powf((m - 69) as f32 / 12.0);
                    (1..=6)
                        .map(|h| {
                            let turn = (hz * h as f32 * i as f32 / RATE).fract();
                            0.1 / h as f32 * (TAU * turn).sin()
                        })
                        .sum::<f32>()
                });
                [v.sum(); 2]
            })
            .collect();
        let power: Vec<f32> = Analyser::new(N).both(&s).iter().map(|p| p[0]).collect();
        notes(&tones(&power, 36, 84), 36)
    }

    #[test]
    fn chords_get_their_names() {
        for (midi, name) in [
            (&[48, 52, 55][..], "C"),
            (&[52, 55, 60], "C"),
            (&[45, 57, 60, 64], "Am"),
            (&[43, 50, 55, 59], "G"),
            (&[43, 55, 59, 62, 65], "G7"),
            (&[50, 57, 60, 65], "Dm7"),
            (&[41, 57, 60, 64], "Fmaj7"),
            (&[59, 62, 65], "Bdim"),
            (&[57, 62, 64], "Asus4"),
            (&[54, 58, 61], "F#"),
        ] {
            let n = heard(midi);
            assert_eq!(chord(&n).as_deref(), Some(name), "{midi:?} {n:.2?}");
        }
    }

    #[test]
    fn notes_one_after_the_other_make_a_chord() {
        let mut c = Chords::default();
        let play = |midi: &[i32], c: &mut Chords| {
            for m in midi {
                c.hear(&heard(&[*m]), 0.25);
            }
            c.name.clone()
        };
        assert_eq!(play(&[48, 52, 55, 48], &mut c).as_deref(), Some("C"));
        // silence keeps the name for a moment only
        c.hear(&[0.0; 12], 0.25);
        assert_eq!(c.name.as_deref(), Some("C"));
        for _ in 0..40 {
            c.hear(&[0.0; 12], 0.25);
        }
        assert_eq!(c.name, None);
    }

    #[test]
    fn other_sounds_have_no_chord() {
        assert_eq!(chord(&[0.0; 12]), None);
        assert_eq!(chord(&[1.0; 12]), None);
        for midi in [&[57][..], &[48, 55], &[60, 61, 62]] {
            let n = heard(midi);
            assert_eq!(chord(&n), None, "{midi:?} {n:.2?}");
        }
        assert_eq!(notes(&[None; 84], 36), [0.0; 12]);
    }

    #[test]
    fn a_melody_beside_the_chord_does_not_hide_it() {
        // G major with a quiet F# and C from other instruments
        let mut n = heard(&[43, 55, 59, 62]);
        n[0] = n[0].max(0.45);
        n[6] = n[6].max(0.4);
        assert_eq!(chord(&n).as_deref(), Some("G"), "{n:.2?}");
    }
}
