//! Measures how fast pictures appear when scrolling, as the player does it:
//! `scroll_bench <file> [software]`. Takes about 20 seconds.

use pc_media::engine::{Engine, Status};
use std::time::{Duration, Instant};

fn settle(e: &Engine) {
    while !e.is_settled() {
        std::thread::sleep(Duration::from_micros(200));
    }
}

fn report(what: &str, mut ms: Vec<f64>) {
    ms.sort_by(f64::total_cmp);
    let p = |q: f64| ms[((ms.len() - 1) as f64 * q) as usize];
    println!(
        "  {what}: p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms ({} values)",
        p(0.5),
        p(0.95),
        p(1.0),
        ms.len()
    );
}

fn main() {
    let f = std::env::args().nth(1).expect("file");
    let hw = std::env::args().nth(2).is_none();
    let t = Instant::now();
    let e = Engine::open(std::path::Path::new(&f), hw, || {});
    settle(&e);
    let Status::Ready(info) = e.status() else {
        panic!("{:?}", e.status());
    };
    println!(
        "{f}: {} {:?} gpu={} first picture after {:.0} ms",
        info.codec,
        info.size,
        info.hardware,
        t.elapsed().as_secs_f64() * 1e3
    );
    e.seek(info.duration * 0.7);
    settle(&e);
    std::thread::sleep(Duration::from_millis(500));
    // 30 wheel notches per second is fast turning by hand
    for (what, dir, rate) in [
        ("back, 30 per s", -1, 30.0),
        ("forward, 30 per s", 1, 30.0),
        ("back, 100 per s", -1, 100.0),
    ] {
        let mut ms = Vec::new();
        let start = Instant::now();
        for i in 0..120 {
            let due = Duration::from_secs_f64(i as f64 / rate);
            if let Some(d) = due.checked_sub(start.elapsed()) {
                std::thread::sleep(d);
            }
            let t = Instant::now();
            e.step(dir);
            settle(&e);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        report(what, ms);
    }
    let mut ms = Vec::new();
    for k in 0..10 {
        let t = Instant::now();
        e.seek(info.duration * ((k * 7) % 10) as f64 / 10.0);
        settle(&e);
        ms.push(t.elapsed().as_secs_f64() * 1e3);
    }
    report("jump", ms);
    e.set_volume(0.0);
    e.seek(0.0);
    e.play();
    let t = Instant::now();
    let first = e.frame().map(|f| f.time);
    while e.frame().map(|f| f.time) == first && t.elapsed().as_secs() < 3 {
        std::thread::sleep(Duration::from_micros(500));
    }
    println!(
        "  play: second picture after {:.0} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    std::thread::sleep(Duration::from_secs(4));
    println!(
        "  left out in 4 s of playing: {}, cached {:?}",
        e.dropped(),
        e.cached()
    );
}
