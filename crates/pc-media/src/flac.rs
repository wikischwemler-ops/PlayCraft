//! Finds the true place of a FLAC frame. After a jump Windows counts on from the
//! requested time, but the sound starts at some frame nearby. Every frame has its
//! number in its header, so the real time can be read from there.

/// The values of the file header that are needed to read frame headers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    block: u64,
    rate: u32,
    bits: u32,
}

impl Info {
    /// From the first bytes of a FLAC file.
    pub fn read(d: &[u8]) -> Option<Info> {
        if d.len() < 22 || !d.starts_with(b"fLaC") || d[4] & 0x7f != 0 {
            return None;
        }
        let rate = u32::from_be_bytes([0, d[18], d[19], d[20]]) >> 4;
        if rate == 0 {
            return None;
        }
        Some(Info {
            block: u64::from(u16::from_be_bytes([d[8], d[9]])),
            rate,
            bits: (u32::from(d[20] & 1) << 4 | u32::from(d[21] >> 4)) + 1,
        })
    }

    /// Time in seconds of the first frame that starts within `d`.
    pub fn first_frame(&self, d: &[u8]) -> Option<f64> {
        (0..d.len()).find_map(|i| self.frame(&d[i..]))
    }

    fn frame(&self, d: &[u8]) -> Option<f64> {
        if d.len() < 16 || d[0] != 0xff || d[1] & 0xfe != 0xf8 || d[3] & 1 != 0 {
            return None;
        }
        let (size, rate) = (d[2] >> 4, d[2] & 15);
        let known = match rate {
            1 => 88200,
            2 => 176400,
            3 => 192000,
            4 => 8000,
            5 => 16000,
            6 => 22050,
            7 => 24000,
            8 => 32000,
            9 => 44100,
            10 => 48000,
            11 => 96000,
            15 => return None,
            _ => self.rate,
        };
        let bits = match d[3] >> 1 & 7 {
            1 => 8,
            2 => 12,
            3 => return None,
            4 => 16,
            5 => 20,
            6 => 24,
            7 => 32,
            _ => self.bits,
        };
        if size == 0 || d[3] >> 4 > 10 || known != self.rate || bits != self.bits {
            return None;
        }
        // the number is written like a character in UTF-8, with up to 7 bytes
        let more = match d[4].leading_ones() as usize {
            0 => 0,
            1 | 8 => return None,
            n => n - 1,
        };
        let mut number = u64::from(d[4]) & (0x7f >> if more > 0 { more + 1 } else { 0 });
        for b in &d[5..5 + more] {
            if b & 0xc0 != 0x80 {
                return None;
            }
            number = number << 6 | u64::from(b & 0x3f);
        }
        let end = 5
            + more
            + match size {
                6 => 1,
                7 => 2,
                _ => 0,
            }
            + match rate {
                12 => 1,
                13 | 14 => 2,
                _ => 0,
            };
        if crc8(&d[..end]) != *d.get(end)? {
            return None;
        }
        // blocks of changing size count samples, others count blocks
        let sample = match d[1] & 1 {
            1 => number,
            _ => number * self.block,
        };
        Some(sample as f64 / f64::from(self.rate))
    }
}

fn crc8(d: &[u8]) -> u8 {
    d.iter().fold(0, |c, b| {
        (0..8).fold(c ^ b, |c, _| c << 1 ^ if c & 0x80 != 0 { 7 } else { 0 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_of_a_file() {
        let d = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/numbers.flac"
        ))
        .unwrap();
        let info = Info::read(&d).unwrap();
        assert_eq!((info.rate, info.bits), (44100, 16));
        // every frame once, in order, nothing else taken for a frame
        let all: Vec<f64> = (0..d.len()).filter_map(|i| info.frame(&d[i..])).collect();
        for (i, t) in all.iter().enumerate() {
            assert!((t - i as f64 * info.block as f64 / 44100.0).abs() < 1e-9);
        }
        assert_eq!(all.len(), (5 * 44100usize).div_ceil(info.block as usize));
        assert_eq!(info.first_frame(&d), Some(0.0));
        assert!(Info::read(&d[1..]).is_none() && info.first_frame(&[0xff; 99]).is_none());
    }
}
