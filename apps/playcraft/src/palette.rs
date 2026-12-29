//! The six colour themes of all tools, each light and dark. Ids and colours are the same
//! in every tool (as in LabPower); change them everywhere or not at all.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// Light is the default. To follow Windows by default, change only this line.
pub const DEFAULT_MODE: Mode = Mode::Light;
pub const DEFAULT_ID: &str = "petrol";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Light,
    Dark,
    System,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Light, Mode::Dark, Mode::System];

    pub fn id(self) -> &'static str {
        match self {
            Mode::Light => "light",
            Mode::Dark => "dark",
            Mode::System => "system",
        }
    }

    /// Unknown or missing: the default.
    pub fn from_id(id: &str) -> Mode {
        Mode::ALL
            .into_iter()
            .find(|m| m.id() == id)
            .unwrap_or(DEFAULT_MODE)
    }
}

/// Colours as 0xRRGGBB in the order of the functions below.
pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    dark: [u32; 14],
    light: [u32; 14],
}

#[rustfmt::skip]
pub const ALL: [Palette; 6] = [
    Palette {
        id: "graphit",
        name: "Graphite",
        dark: [0x0E1013, 0x13161A, 0x171A1F, 0x20242A, 0x0E1013, 0x2C3138, 0xEEF1F4, 0xA6AFBA, 0x4D9DFF, 0x06121F, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF0F3F6, 0xE4E8EE, 0xFFFFFF, 0xE8EAEC, 0xFFFFFF, 0xC5CFDB, 0x13181F, 0x3D4F65, 0x1D62B5, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "messgeraet",
        name: "Instrument",
        dark: [0x08090A, 0x0D0E0F, 0x101113, 0x191A1D, 0x08090A, 0x26282C, 0xEEF1F4, 0xA6AFBA, 0xFFB000, 0x1A1200, 0x39E37A, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF4F3F0, 0xE9E8E3, 0xFFFFFF, 0xEAEAE8, 0xFFFFFF, 0xD1CDC4, 0x1A1712, 0x534C3C, 0x805500, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "stahlblau",
        name: "Steel blue",
        dark: [0x0D1118, 0x111620, 0x151B26, 0x1D2531, 0x0D1118, 0x29323F, 0xEEF1F4, 0xA6B0BE, 0x5AB0FF, 0x04101F, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF0F3F5, 0xE3E8ED, 0xFFFFFF, 0xE8EAEB, 0xFFFFFF, 0xC4CFD8, 0x12181E, 0x3B4F60, 0x14619E, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "windows11",
        name: "Windows 11",
        dark: [0x1A1A1A, 0x202020, 0x262626, 0x323232, 0x1A1A1A, 0x3A3A3A, 0xFFFFFF, 0xB4B4B4, 0x4CC2FF, 0x000000, 0x5FE07A, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF4F4F4, 0xE9EAEA, 0xFFFFFF, 0xEAEAEB, 0xFFFFFF, 0xD1D2D3, 0x1A1A1B, 0x535457, 0x005FB8, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "monochrom",
        name: "Monochrome",
        dark: [0x0E1013, 0x13161A, 0x171A1F, 0x20242A, 0x0E1013, 0x2C3138, 0xEEF1F4, 0xA6AFBA, 0xF2F4F6, 0x0E1013, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF4F4F4, 0xE9EAEA, 0xFFFFFF, 0xEAEAEB, 0xFFFFFF, 0xD1D2D3, 0x1A1A1B, 0x535457, 0x30363E, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "petrol",
        name: "Petrol",
        dark: [0x0B1214, 0x0F171A, 0x131D21, 0x1B282D, 0x0B1214, 0x26363C, 0xEEF1F4, 0xA3B1B7, 0x1FD6C6, 0x04201D, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF0F4F4, 0xE2EAEA, 0xFFFFFF, 0xE8EAEA, 0xFFFFFF, 0xC1D2D3, 0x111A1A, 0x365456, 0x007A71, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
];

static CHOSEN: AtomicU8 = AtomicU8::new(5);
static DARK: AtomicBool = AtomicBool::new(false);

/// Position of a theme in `ALL`; unknown: the default.
pub fn index(id: &str) -> usize {
    let at = |id: &str| ALL.iter().position(|p| p.id == id);
    at(id).or_else(|| at(DEFAULT_ID)).unwrap_or(0)
}

/// From now on the functions below return the colours of this theme.
pub fn choose(id: &str, dark: bool) {
    CHOSEN.store(index(id) as u8, Ordering::Relaxed);
    DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

fn get(i: usize) -> u32 {
    pick(i, is_dark())
}

fn pick(i: usize, dark: bool) -> u32 {
    let p = &ALL[CHOSEN.load(Ordering::Relaxed) as usize % ALL.len()];
    if dark {
        p.dark[i]
    } else {
        p.light[i]
    }
}

macro_rules! colours {
    ($($(#[$doc:meta])* $name:ident: $i:expr;)*) => {
        $($(#[$doc])* #[allow(dead_code)] pub fn $name() -> u32 { get($i) })*
        /// The dark version of the chosen theme, in the light mode too.
        pub mod dark {
            $(#[allow(dead_code)] pub fn $name() -> u32 { super::pick($i, true) })*
        }
    };
}

colours! {
    /// Behind everything.
    bg: 0;
    /// Bars and side rails.
    header: 1;
    /// Cards.
    surface: 2;
    /// Buttons and hovered rows on a card.
    surface2: 3;
    /// Text fields.
    input: 4;
    line: 5;
    text: 6;
    muted: 7;
    accent: 8;
    /// Text on the accent.
    on_accent: 9;
    ok: 10;
    danger: 11;
    blue: 12;
    amber: 13;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: u32) -> f64 {
        let f = |shift: u32| {
            let v = f64::from((c >> shift) & 0xFF) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0)
    }

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Text and accent must be readable on every surface (WCAG AA).
    #[test]
    fn everything_is_readable() {
        for p in &ALL {
            for c in [p.dark, p.light] {
                for on in &c[0..5] {
                    for (i, least) in [(6, 4.5), (7, 4.5), (8, 4.0)] {
                        let k = contrast(c[i], *on);
                        assert!(k >= least, "{}: {:06X} on {on:06X}: {k:.1}", p.id, c[i]);
                    }
                }
                for i in 10..14 {
                    let k = contrast(c[i], c[2]);
                    assert!(k >= 4.5, "{}: {:06X} on a card: {k:.1}", p.id, c[i]);
                }
                assert!(contrast(c[9], c[8]) >= 4.5, "{}: text on the accent", p.id);
            }
        }
    }

    #[test]
    fn light_is_the_default() {
        assert_eq!(Mode::from_id("nonsense"), Mode::Light);
        assert_eq!(Mode::from_id("dark"), Mode::Dark);
        assert_eq!(ALL[index("nonsense")].id, "petrol");
        assert_eq!(ALL[CHOSEN.load(Ordering::Relaxed) as usize].id, "petrol");
    }
}
