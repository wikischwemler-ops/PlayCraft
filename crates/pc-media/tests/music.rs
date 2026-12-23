//! Plays short tones without volume, as nobody wants to hear the tests.

use pc_media::engine::{Engine, Status};
use pc_media::tags;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SONGS: [&str; 5] = [
    "tone.mp3",
    "tone.m4a",
    "tone.flac",
    "tone.wav",
    "sound_only.mp4",
];

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn until(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(secs), "{what}");
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn open(path: &Path) -> Engine {
    let e = Engine::open(path, true, || {});
    e.set_volume(0.0);
    until("opening", 10, || !matches!(e.status(), Status::Loading));
    e
}

fn with(name: &str, f: impl FnOnce(&Engine)) {
    let e = open(&data(name));
    f(&e);
    e.close(Duration::from_secs(5));
}

#[test]
fn opens_as_music() {
    for name in SONGS {
        with(name, |e| {
            let Status::Ready(i) = e.status() else {
                panic!("{name}: {:?}", e.status())
            };
            assert!(i.music, "{name}");
            assert!((i.duration - 3.0).abs() < 0.2, "{name}: {}", i.duration);
            assert!(e.is_settled() && e.frame().is_none(), "{name}");
            println!("{name}: {}", i.codec);
        });
    }
}

#[test]
fn pause_and_jumps_keep_the_place() {
    with("tone.mp3", |e| {
        e.play();
        until("playing", 5, || e.position() > 0.5);
        e.pause();
        let p = e.position();
        assert!(p > 0.45 && p < 1.5, "{p}");
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(e.position(), p);
        // steps by pictures do nothing and leave nothing open
        e.step(3);
        assert!(e.is_settled() && e.position() == p);
        e.seek(1.0);
        assert!(e.is_settled() && (e.position() - 1.0).abs() < 1e-6);
        e.play();
        until("going on", 5, || e.position() > 1.2);
        e.seek(0.2);
        let p = e.position();
        assert!((0.19..0.5).contains(&p) && e.is_playing(), "{p}");
        until("playing after the jump", 5, || e.position() > 0.5);
        assert!(!e.take_ended());
    });
}

#[test]
fn ends_once_and_starts_again() {
    for name in SONGS {
        with(name, |e| {
            e.seek(2.2);
            let t = Instant::now();
            e.play();
            until(name, 6, || !e.is_playing());
            assert!(
                t.elapsed() > Duration::from_millis(600),
                "{name}: too early"
            );
            assert!(
                (e.position() - 3.0).abs() < 0.25,
                "{name}: {}",
                e.position()
            );
            assert!(e.take_ended() && !e.take_ended(), "{name}");
            e.play();
            until("again", 5, || (0.05..1.0).contains(&e.position()));
        });
    }
}

#[test]
fn speed_counts_in_song_time() {
    with("tone.flac", |e| {
        e.set_speed(2.0);
        let t = Instant::now();
        e.play();
        until("the end", 6, || e.take_ended());
        let s = t.elapsed().as_secs_f64();
        assert!((1.2..3.0).contains(&s), "{s}");
        assert!((e.position() - 3.0).abs() < 0.25, "{}", e.position());
    });
}

#[test]
fn spectrum_shows_the_tone() {
    with("tone.wav", |e| {
        assert!(e.heard(4096).is_empty());
        e.play();
        until("playing", 5, || e.position() > 0.6);
        let v = pc_core::spectrum::levels(&e.heard(4096), 10, 22.1, 22.1 * 1024.0);
        let top = (0..10).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap();
        // 440 Hz lies in the octave around 500 Hz
        assert_eq!(top, 4, "{v:?}");
        e.pause();
        assert!(e.heard(4096).is_empty());
    });
}

#[test]
fn heard_sound_is_kept() {
    with("tone.wav", |e| {
        assert!(e.history(100).2.is_empty());
        e.play();
        until("playing", 5, || e.position() > 0.6);
        let (id, a, s) = e.history(4096);
        assert_eq!(s.len(), 4096);
        e.pause();
        std::thread::sleep(Duration::from_millis(150));
        // the same while paused, however often it is asked
        let (_, b, s) = e.history(4096);
        assert!(b >= a && b - a < 9600, "{a} {b}");
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(e.history(4096), (id, b, s));
        // and it goes on after the pause and after a jump
        e.play();
        until("on", 5, || e.history(1).1 > b + 9600);
        e.seek(0.2);
        let (_, c, _) = e.history(1);
        until("again", 5, || e.history(1).1 > c + 9600);
        let (same, _, s) = e.history(4096);
        assert_eq!((same, s.len()), (id, 4096));
    });
}

#[test]
fn broken_files_fail() {
    let p = std::env::temp_dir().join(format!("playcraft-broken-{}.mp3", std::process::id()));
    std::fs::write(&p, "this is not music").unwrap();
    let e = open(&p);
    assert!(matches!(e.status(), Status::Failed(_)), "{:?}", e.status());
    e.close(Duration::from_secs(5));
    std::fs::remove_file(&p).unwrap();
}

#[test]
fn tags_and_cover() {
    tags::init_thread();
    for name in ["tone.mp3", "tone.m4a", "tone.flac"] {
        let t = tags::read(&data(name)).unwrap();
        assert_eq!(
            (&*t.title, &*t.artist, &*t.album),
            ("Tone", "Tester", "Tones"),
            "{name}"
        );
        assert!((t.seconds - 3.0).abs() < 0.2, "{name}: {}", t.seconds);
    }
    for name in ["tone.mp3", "tone.m4a"] {
        let c = tags::cover(&data(name), 256).unwrap();
        let mid = (c.height / 2 * c.width + c.width / 2) * 4;
        let (r, b) = (c.rgba[mid], c.rgba[mid + 2]);
        assert!(
            r > 150 && b < 90,
            "{name}: {}x{} {r} {b}",
            c.width,
            c.height
        );
    }
    assert!(tags::cover(&data("tone.wav"), 256).is_err());
}
