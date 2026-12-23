//! Steps through videos picture by picture. Every test picture carries its
//! number as black and white blocks (see tools/make_test_clips.py).

use pc_media::engine::{Engine, Status};
use pc_media::reader::Frame;
use std::path::Path;
use std::time::{Duration, Instant};

fn number(f: &Frame) -> i64 {
    let w = f.format.width as usize;
    let row = f.format.height as usize / 12 * w;
    (0..16)
        .filter(|i| f.luma()[row + (2 * i + 1) * w / 32] > 128)
        .map(|i| 1 << i)
        .sum()
}

/// An engine whose threads have ended before the test program does.
struct Open(Option<Engine>);

impl std::ops::Deref for Open {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        self.0.as_ref().unwrap()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Some(e) = self.0.take() {
            e.close(Duration::from_secs(5));
        }
    }
}

fn open(name: &str) -> Open {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    let e = Engine::open(&p, true, || {});
    settle(&e);
    assert!(
        matches!(e.status(), Status::Ready(_)),
        "{name}: {:?}",
        e.status()
    );
    Open(Some(e))
}

fn settle(e: &Engine) {
    let t = Instant::now();
    while !e.is_settled() {
        assert!(
            t.elapsed() < Duration::from_secs(8),
            "engine hangs: {}",
            e.describe()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn shown(e: &Engine) -> i64 {
    settle(e);
    number(&e.frame().expect("a picture"))
}

/// Plays and waits until pictures move: the sound device may need a moment.
fn play(e: &Engine) {
    let before = shown(e);
    e.play();
    let t = Instant::now();
    while number(&e.frame().unwrap()) == before {
        assert!(
            t.elapsed() < Duration::from_secs(5),
            "does not start: {}",
            e.describe()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Forward to the end and back to the start, one by one.
fn walk(name: &str, count: i64) {
    let e = open(name);
    assert_eq!(shown(&e), 0, "{name}");
    for n in 1..count {
        e.step(1);
        assert_eq!(shown(&e), n, "{name} forward");
    }
    e.step(1);
    assert_eq!(shown(&e), count - 1, "{name}: stays on the last picture");
    for n in (0..count - 1).rev() {
        e.step(-1);
        assert_eq!(shown(&e), n, "{name} back");
    }
    e.step(-1);
    assert_eq!(shown(&e), 0, "{name}: stays on the first picture");
}

#[test]
fn b_frames() {
    walk("bframes.mp4", 150);
}

#[test]
fn open_gop() {
    walk("open_gop.mp4", 100);
}

#[test]
fn variable_frame_rate() {
    walk("vfr.mp4", 90);
}

/// Only one key frame and more pictures than the cache holds at once.
#[test]
fn single_key_frame() {
    walk("one_key.mp4", 300);
}

#[test]
fn jumps_then_steps() {
    let e = open("bframes.mp4");
    for n in [149i64, 50, 49, 51, 100, 3, 120, 0] {
        e.seek(n as f64 / 30.0 + 0.01);
        assert_eq!(shown(&e), n, "jump");
        e.step(-1);
        assert_eq!(shown(&e), (n - 1).max(0), "back after a jump to {n}");
        e.step(2);
        assert_eq!(
            shown(&e),
            ((n - 1).max(0) + 2).min(149),
            "forward after a jump to {n}"
        );
    }
}

#[test]
fn many_steps_at_once() {
    let e = open("bframes.mp4");
    e.seek(4.0);
    for _ in 0..70 {
        e.step(-1);
    }
    assert_eq!(shown(&e), 50);
    for _ in 0..25 {
        e.step(1);
    }
    assert_eq!(shown(&e), 75);
    e.step(-1000);
    assert_eq!(shown(&e), 0);
    e.step(1000);
    assert_eq!(shown(&e), 149);
}

#[test]
fn plays_to_the_end_in_time() {
    let e = open("bframes.mp4");
    e.set_volume(0.0);
    e.seek(3.0);
    play(&e);
    let t = Instant::now();
    let mut last = 0;
    while !e.take_ended() {
        let n = number(&e.frame().unwrap());
        assert!(n >= last, "goes back from {last} to {n}");
        last = n;
        assert!(t.elapsed() < Duration::from_secs(6), "never ends");
        std::thread::sleep(Duration::from_millis(4));
    }
    let s = t.elapsed().as_secs_f64();
    assert_eq!(last, 149);
    assert!((1.8..3.2).contains(&s), "2 s of video took {s} s");
}

#[test]
fn pause_keeps_the_shown_picture() {
    let e = open("bframes.mp4");
    e.set_volume(0.0);
    play(&e);
    // a busy computer may need longer than the video does
    let t = Instant::now();
    while number(&e.frame().unwrap()) <= 5 {
        assert!(t.elapsed() < Duration::from_secs(5), "{}", e.describe());
        std::thread::sleep(Duration::from_millis(5));
    }
    e.pause();
    let n = shown(&e);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(shown(&e), n);
    e.step(-1);
    assert_eq!(shown(&e), n - 1);
    e.step(1);
    assert_eq!(shown(&e), n);
}

#[test]
fn missing_file_reports_an_error() {
    let e = Engine::open(Path::new("does-not-exist.mp4"), true, || {});
    let t = Instant::now();
    while matches!(e.status(), Status::Loading) {
        assert!(t.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(e.status(), Status::Failed(_)));
}
