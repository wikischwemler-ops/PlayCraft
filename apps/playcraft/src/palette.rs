//! The six colour themes of all tools, each light and dark. Ids and colours are the same
//! in every tool (as in LabPower); change them everywhere or not at all. The
//! looks after them are extras to choose and never the default.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// Light is the default. To follow Windows by default, change only this line.
pub const DEFAULT_MODE: Mode = Mode::Light;
pub const DEFAULT_ID: &str = "petrol";
pub const FLOW_ID: &str = "flow";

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
pub const ALL: [Palette; 17] = [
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
    Palette {
        id: "arctic",
        name: "Arctic",
        dark: [0x1C1C1E, 0x242426, 0x2C2C2E, 0x3A3A3C, 0x1C1C1E, 0x48484A, 0xFFFFFF, 0xB4B4B9, 0x3F9EFF, 0x00152B, 0x30D158, 0xFF6961, 0x5CB8FF, 0xFFD60A],
        light: [0xF2F2F7, 0xE9E9EE, 0xFFFFFF, 0xE5E5EA, 0xFFFFFF, 0xD1D1D6, 0x000000, 0x5A5A5F, 0x0062CE, 0xFFFFFF, 0x007A2D, 0xD70F26, 0x0062CE, 0x8A5A00],
    },
    // Looks of well-known editors, as in ScreenCraft. Some tones are lighter or darker than
    // there, so that text stays readable. One Dark Pro has no light side of its own; the one
    // here is made to match.
    Palette {
        id: "onedarkpro",
        name: "One Dark Pro",
        dark: [0x282C34, 0x21252B, 0x2C313A, 0x363C47, 0x1D1F23, 0x3E4452, 0xD7DAE0, 0xABB2BF, 0x61AFEF, 0x0B1622, 0x8CC265, 0xEB7580, 0x61AFEF, 0xE5C07B],
        light: [0xFAFAFA, 0xEAEAEB, 0xFFFFFF, 0xE5E5E6, 0xFFFFFF, 0xD0D0D3, 0x383A42, 0x565963, 0x3568D8, 0xFFFFFF, 0x2F7A2E, 0xC23B2E, 0x3568D8, 0x8A6100],
    },
    Palette {
        id: "harbor",
        name: "Harbor",
        dark: [0x0D1117, 0x010409, 0x161B22, 0x21262D, 0x0D1117, 0x30363D, 0xE6EDF3, 0x9198A1, 0x4493F8, 0x03101F, 0x3FB950, 0xF85149, 0x4493F8, 0xD29922],
        light: [0xFFFFFF, 0xF6F8FA, 0xFFFFFF, 0xEFF2F5, 0xFFFFFF, 0xD0D7DE, 0x1F2328, 0x59636E, 0x0969DA, 0xFFFFFF, 0x1A7F37, 0xD1242F, 0x0969DA, 0x9A6700],
    },
    Palette {
        id: "islands",
        name: "Islands",
        dark: [0x191A1C, 0x26282C, 0x212326, 0x33353B, 0x191A1C, 0x40434A, 0xD1D3D9, 0xA6A9AF, 0x71A1FE, 0x0A1530, 0x5FC27E, 0xF47C7C, 0x71A1FE, 0xE0B050],
        light: [0xF7F8F9, 0xE9EAEE, 0xFFFFFF, 0xE8E8EB, 0xFFFFFF, 0xD1D3D9, 0x000000, 0x5A5D64, 0x2F5EB9, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x2F5EB9, 0x8A5F00],
    },
    // Cool grounds, and marks that glide; see motion.rs.
    Palette {
        id: "flow",
        name: "Flow",
        dark: [0x1B1D22, 0x202329, 0x282B32, 0x343840, 0x1B1D22, 0x434852, 0xF5F7FA, 0xB7BDC9, 0x4CC2FF, 0x00131F, 0x5FE07A, 0xF77F7F, 0x6CB4FF, 0xFFC53D],
        light: [0xF3F5F9, 0xE9EDF4, 0xFFFFFF, 0xE6EAF2, 0xFFFFFF, 0xCBD2DE, 0x1A1C20, 0x50586A, 0x0067C0, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    // The colours of GitCraft.
    Palette {
        id: "mint",
        name: "Mint",
        dark: [0x0D1417, 0x101A1D, 0x141D21, 0x1F2B30, 0x0D1417, 0x2C3B41, 0xE8F0F1, 0x9EB2B7, 0x5FD3BC, 0x0D1417, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF1F6F5, 0xE3EBEA, 0xFFFFFF, 0xE5EEED, 0xFFFFFF, 0xCDD9D8, 0x182326, 0x4C5F64, 0x0E7A69, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "blue",
        name: "Blue",
        dark: [0x161B26, 0x242C3E, 0x1E2533, 0x29324A, 0x161B26, 0x36415C, 0xEDF0F7, 0xB6BFD2, 0x8FB4FF, 0x101A33, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF3F6FB, 0xECF0F8, 0xFFFFFF, 0xEAECF0, 0xFFFFFF, 0xCFD8E6, 0x17213A, 0x535E75, 0x2653B0, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "gold",
        name: "Gold",
        dark: [0x1D2030, 0x2C3146, 0x282C40, 0x31364D, 0x1D2030, 0x4A5170, 0xF3F5F6, 0xC6CBDD, 0xF2CD60, 0x1D2030, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xE2E5EF, 0xDCE0EC, 0xF2F3F8, 0xDDDFE7, 0xF2F3F8, 0xA5ADC6, 0x1F2437, 0x4B5371, 0x7A4B00, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x815900],
    },
    Palette {
        id: "coral",
        name: "Coral",
        dark: [0x17181D, 0x282A31, 0x212329, 0x2E3139, 0x17181D, 0x454954, 0xF2F3F5, 0xB4B9C4, 0xFF8F80, 0x2B0C08, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xF1F3F5, 0xECEEF1, 0xFFFFFF, 0xE9EAEB, 0xFFFFFF, 0xC4CAD2, 0x15181D, 0x545C67, 0xB3261E, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
    },
    Palette {
        id: "plum",
        name: "Plum",
        dark: [0x221D2B, 0x322B40, 0x2C2638, 0x383047, 0x221D2B, 0x4D4360, 0xF1ECF7, 0xC9C0D7, 0xF0B46C, 0x2C1C06, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xEFEAF6, 0xE8E2F2, 0xFAF8FD, 0xE7E4ED, 0xFAF8FD, 0xCBBFDC, 0x2A2038, 0x5F5273, 0x7D3D92, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x875D00],
    },
    Palette {
        id: "nova",
        name: "Nova",
        dark: [0x080D1C, 0x141D3A, 0x0F1730, 0x182344, 0x080D1C, 0x2A3A66, 0xE6EFFF, 0xA3B5D8, 0x58D8FF, 0x03202C, 0x2EE59D, 0xF56565, 0x4D9DFF, 0xFFC53D],
        light: [0xEAF1FC, 0xE2ECFA, 0xF7FAFF, 0xE2E7F0, 0xF7FAFF, 0xB9CAE6, 0x0F1D3A, 0x4A5A7E, 0x00628F, 0xFFFFFF, 0x0A7546, 0xB3281E, 0x1262C4, 0x8A5F00],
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

/// The Flow look is chosen: things glide to their place, see motion.rs.
pub fn is_flow() -> bool {
    ALL[CHOSEN.load(Ordering::Relaxed) as usize % ALL.len()].id == FLOW_ID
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
    fn every_look_is_there_once() {
        assert_eq!(ALL[index(FLOW_ID)].id, FLOW_ID);
        let ids: std::collections::BTreeSet<_> = ALL.iter().map(|p| p.id).collect();
        assert_eq!((ids.len(), ALL.len()), (17, 17));
    }

    #[test]
    fn light_is_the_default() {
        assert_eq!(Mode::from_id("nonsense"), Mode::Light);
        assert_eq!(Mode::from_id("dark"), Mode::Dark);
        assert_eq!(ALL[index("nonsense")].id, "petrol");
        assert_eq!(ALL[CHOSEN.load(Ordering::Relaxed) as usize].id, "petrol");
    }
}
