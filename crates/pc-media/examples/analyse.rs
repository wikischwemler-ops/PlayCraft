//! Prints the measured values of files, to compare them with other tools:
//! `cargo run --release -p pc-media --example analyse -- <file>...`

use pc_media::analysis::{scan_sound, scan_video, SoundMeter};
use pc_media::reader::{has_video, TICKS};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    let nap = || std::thread::sleep(Duration::from_millis(5));
    for a in std::env::args().skip(1) {
        let p = Path::new(&a);
        let t = Instant::now();
        let s = scan_sound(p, None, Arc::new(|| {}));
        while !s.lock().done {
            nap();
        }
        let s = s.lock();
        println!(
            "{a}\n  sound in {:.2} s, error {:?}",
            t.elapsed().as_secs_f64(),
            s.error
        );
        println!("  {} Hz, {} channels, {}", s.rate, s.channels, s.codec);
        if let Some(r) = &s.result {
            println!("  {r:?}");
            let m = SoundMeter::new(p, None, Arc::new(|| {}));
            m.ask(r.seconds / 2.0, 8192);
            while m.answer().is_none() {
                nap();
            }
            if let Some(m) = m.answer() {
                let top = pc_core::spectrum::strongest(&m.power, m.step());
                println!("  strongest tone at {:.2} s: {top:?}", m.time);
            }
        }
        if !has_video(p).unwrap_or(false) {
            continue;
        }
        let t = Instant::now();
        let v = scan_video(p, true, Arc::new(|| {}));
        while !v.lock().done {
            nap();
        }
        let v = v.lock();
        println!(
            "  {} pictures in {:.2} s, rate {:?}, error {:?}",
            v.points.len(),
            t.elapsed().as_secs_f64(),
            v.rate(),
            v.error
        );
        for p in v.points.iter().take(400) {
            println!(
                "  P {:.4} {} {} {:.4} {:.4}",
                p.time as f64 / TICKS,
                p.min,
                p.max,
                p.mean,
                p.change.unwrap_or(0.0)
            );
        }
    }
}
