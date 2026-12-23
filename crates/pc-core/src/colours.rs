//! Colour scales for levels. They grow evenly from dark to light, so they can be read
//! without telling the hues apart.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Colours {
    #[default]
    Fire,
    Viridis,
    Green,
}

type Rgb = [u8; 3];

/// Samples of the public domain (CC0) scale "inferno", equal steps.
const FIRE: [Rgb; 10] = [
    [0, 0, 4],
    [27, 12, 65],
    [74, 12, 107],
    [120, 28, 109],
    [165, 44, 96],
    [207, 68, 70],
    [237, 105, 37],
    [251, 155, 6],
    [247, 209, 61],
    [252, 255, 164],
];
/// The same of "viridis".
const VIRIDIS: [Rgb; 10] = [
    [68, 1, 84],
    [72, 40, 120],
    [62, 73, 137],
    [49, 104, 142],
    [38, 130, 142],
    [31, 158, 137],
    [53, 183, 121],
    [110, 206, 88],
    [181, 222, 43],
    [253, 231, 37],
];
/// The colour of the program.
const GREEN: [Rgb; 4] = [[9, 14, 16], [52, 113, 102], [95, 211, 188], [240, 255, 251]];

impl Colours {
    pub const ALL: [Colours; 3] = [Colours::Fire, Colours::Viridis, Colours::Green];

    pub fn name(self) -> &'static str {
        match self {
            Colours::Fire => "Fire",
            Colours::Viridis => "Viridis",
            Colours::Green => "Green",
        }
    }

    /// Colour of an amount from 0 to 1.
    pub fn at(self, t: f32) -> Rgb {
        let stops: &[Rgb] = match self {
            Colours::Fire => &FIRE,
            Colours::Viridis => &VIRIDIS,
            Colours::Green => &GREEN,
        };
        let x = t.clamp(0.0, 1.0) * (stops.len() - 1) as f32;
        let i = (x as usize).min(stops.len() - 2);
        let f = x - i as f32;
        std::array::from_fn(|k| {
            let (a, b) = (f32::from(stops[i][k]), f32::from(stops[i + 1][k]));
            (a + (b - a) * f).round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn louder_is_always_lighter() {
        let light = |c: Rgb| {
            let l = |v: u8| (f32::from(v) / 255.0).powf(2.2);
            0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
        };
        for c in Colours::ALL {
            let v: Vec<f32> = (0..=32).map(|i| light(c.at(i as f32 / 32.0))).collect();
            assert!(v.windows(2).all(|w| w[1] > w[0]), "{c:?}: {v:?}");
        }
        assert_eq!(Colours::Fire.at(1.0), [252, 255, 164]);
        assert_eq!(Colours::Fire.at(-1.0), [0, 0, 4]);
    }
}
