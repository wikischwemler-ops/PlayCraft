//! Prints times as the reader sees them: `probe <gpu|cpu> <file>...`.

use pc_media::reader::{audio_tracks, AudioReader, VideoReader, TICKS};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let hw = std::env::args().nth(1).as_deref() == Some("gpu");
    for f in std::env::args().skip(2) {
        let p = std::path::Path::new(&f);
        let t = Instant::now();
        let mut v = VideoReader::open(p, hw)?;
        println!(
            "{f}: open {:?}, length {:.3} s, {:?}",
            t.elapsed(),
            v.duration as f64 / TICKS,
            v.format()
        );
        for to in [0, v.duration / 2] {
            let t = Instant::now();
            v.seek(to)?;
            let mut times = Vec::new();
            for _ in 0..5 {
                match v.next_sample()? {
                    Some(s) => times.push(s.time as f64 / TICKS),
                    None => break,
                }
            }
            println!(
                "  video from {:.3}: {times:.4?} in {:?}",
                to as f64 / TICKS,
                t.elapsed()
            );
        }
        for (i, name) in audio_tracks(p) {
            let a = AudioReader::open(p, i)?;
            if let Some((t, s)) = a.next()? {
                let lead = s.iter().position(|v| v.abs() > 0.01).unwrap_or(s.len()) / 2;
                println!(
                    "  {name}: first block {:.4}, {} samples, loud after {lead}",
                    t as f64 / TICKS,
                    s.len() / 2
                );
            }
        }
    }
    Ok(())
}
