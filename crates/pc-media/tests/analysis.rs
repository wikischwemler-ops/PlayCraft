//! Measures small files with known content.

use pc_core::spectrum::strongest;
use pc_media::analysis::{scan_sound, Cut, DetailMeter, Job, Moment, SoundMeter, SoundScan, ROWS};
use pc_media::reader::AudioReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "no {what}");
        std::thread::sleep(Duration::from_millis(3));
    }
}

fn scan(name: &str) -> Job<SoundScan> {
    let job = scan_sound(&data(name), None, Arc::new(|| {}));
    until("end", || job.lock().done.then_some(()));
    job
}

/// The files hold 3 seconds of 440 Hz with an amplitude of 1/8 (-18.06 dB).
#[test]
fn whole_track() {
    for (name, rate) in [
        ("tone.wav", 8000),
        ("tone.flac", 16_000),
        ("tone.m4a", 44_100),
    ] {
        let job = scan(name);
        let s = job.lock();
        assert_eq!(
            (s.error.as_deref(), s.rate, s.channels),
            (None, rate, 1),
            "{name}"
        );
        let r = s.result.as_ref().unwrap();
        assert!((r.seconds - 3.0).abs() < 0.1, "{name}: {r:?}");
        assert!((r.rms + 21.07).abs() < 0.15, "{name}: {r:?}");
        assert!((r.integrated.unwrap() + 21.7).abs() < 0.25, "{name}: {r:?}");
        assert_eq!(s.momentary.len(), (r.seconds * 10.0) as usize - 3);
        // the brightest row of a column in the middle is the one of 440 Hz
        let column = s
            .columns
            .chunks(ROWS)
            .nth(s.columns.len() / ROWS / 2)
            .unwrap();
        let top = (0..ROWS).max_by_key(|i| column[*i]).unwrap();
        let hz = 20.0 * 1000f32.powf((top as f32 + 0.5) / ROWS as f32);
        assert!((hz / 440.0 - 1.0).abs() < 0.03, "{name}: {hz}");
    }
}

#[test]
fn moments_in_any_order() {
    let m = SoundMeter::new(&data("tone.m4a"), None, Arc::new(|| {}));
    let ask = |t: f64, size: usize| -> Arc<Moment> {
        m.ask(t, size);
        until("moment", || {
            m.answer().filter(|a| a.time == t && a.size == size)
        })
    };
    // forward, back, far, and with other sizes
    for (t, size) in [
        (0.5, 8192),
        (0.6, 8192),
        (2.0, 4096),
        (1.0, 16_384),
        (0.4, 2048),
    ] {
        let a = ask(t, size);
        let (hz, level) = strongest(&a.power, a.step()).unwrap();
        assert!((hz - 440.0).abs() < 1.0, "{t}: {hz}");
        assert!((level + 18.06).abs() < 0.3, "{t}: {level}");
    }
    // long after the end there is nothing, and it finds back from there
    assert!(strongest(&ask(60.0, 8192).power, 1.0).is_none());
    let a = ask(1.5, 8192);
    assert!((strongest(&a.power, a.step()).unwrap().0 - 440.0).abs() < 1.0);
}

#[test]
fn parts_of_the_spectrogram() {
    let m = DetailMeter::new(&data("tone.flac"), None, Arc::new(|| {}));
    let ask = |from: f64, to: f64, low: f32, high: f32, columns: usize, size: usize| {
        let cut = Cut {
            from,
            to,
            low,
            high,
            columns,
            size,
        };
        // the one before is no longer wanted and must not come later
        m.ask(Cut { size: 2048, ..cut });
        m.ask(cut);
        until("part", || m.answer().filter(|d| d.cut == cut))
    };
    // close, wide, back again, and beyond the end
    for (from, to, low, high, columns, size) in [
        (1.0, 1.2, 400.0, 500.0, 300, 8192),
        (0.3, 2.7, 20.0, 20_000.0, 5, 4096),
        (0.5, 1.0, 200.0, 800.0, 64, 4096),
        (2.0, 6.0, 200.0, 800.0, 40, 4096),
    ] {
        let d = ask(from, to, low, high, columns, size);
        assert_eq!(d.levels.len(), columns * ROWS);
        for (c, column) in d.levels.chunks(ROWS).enumerate() {
            let t = from + (c as f64 + 0.5) * (to - from) / columns as f64;
            let top = (0..ROWS).max_by_key(|i| column[*i]).unwrap();
            let db = -120.0 * (1.0 - f32::from(column[top]) / 255.0);
            if t > 3.3 {
                assert_eq!(column[top], 0, "{t}: silence after the end");
            } else if t < 2.7 {
                let hz = low * (high / low).powf((top as f32 + 0.5) / ROWS as f32);
                assert!((hz / 440.0 - 1.0).abs() < 0.03, "{t}: {hz}");
                assert!((db + 18.06).abs() < 1.6, "{t}: {db}");
            }
        }
    }
}

#[test]
fn before_the_start_is_silence() {
    // half of the samples lie before the start: half the height
    let m = SoundMeter::new(&data("tone.flac"), None, Arc::new(|| {}));
    m.ask(0.0, 8192);
    let a = until("moment", || m.answer());
    let (_, level) = strongest(&a.power, a.step()).unwrap();
    assert!((level + 24.0).abs() < 1.5, "{level}");
}

#[test]
fn errors_and_stopping() {
    let job = scan("missing.mp3");
    assert!(job.lock().error.is_some());
    let job = scan("sound_only.mp4");
    assert!(job.lock().result.is_some());
    // dropping while it works must not hang or crash
    for _ in 0..5 {
        drop(scan_sound(&data("tone.flac"), None, Arc::new(|| {})));
    }
}

#[test]
fn flac_times_are_true_after_jumps() {
    // left and right sample together are the number of the sample
    let r = AudioReader::open_unchanged(&data("numbers.flac"), None).unwrap();
    for to in [0.0, 2.2, 0.05, 1.0, 3.7, 2.2, 4.8, 0.4, 0.0] {
        r.seek((to * 1e7) as i64).unwrap();
        for block in 0..4 {
            let Some((t, s)) = r.next().unwrap() else {
                break;
            };
            let part = |i: usize| f64::from(s[i] * 32768.0).round();
            let is = (part(0) + 1000.0 * part(1)) / 44100.0;
            assert!((t as f64 / 1e7 - is).abs() < 1e-5, "{to}: {t} {is}");
            // not behind the wanted place: nothing of the sound is missing
            assert!(block > 0 || is <= to + 1e-9, "{to}: {is}");
        }
    }
}

#[test]
fn many_jumps_never_hang() {
    // reading after a jump in an MP3 file sometimes never came back, more often
    // with several files at the same moment
    let (done, all) = std::sync::mpsc::channel();
    for _ in 0..7 {
        let done = done.clone();
        std::thread::spawn(move || {
            let r = AudioReader::open_unchanged(&data("tone.mp3"), None).unwrap();
            for i in 0..100 {
                // the decoder is at work when the jump comes
                let _ = r.next().unwrap();
                let to = f64::from(i * 37 % 25) / 10.0;
                r.seek((to * 1e7) as i64).unwrap();
                let (t, _) = r.next().unwrap().unwrap();
                assert!((t as f64 / 1e7 - to).abs() < 0.5, "{to}: {t}");
            }
            done.send(()).unwrap();
        });
    }
    for _ in 0..7 {
        all.recv_timeout(Duration::from_secs(60)).expect("hangs");
    }
}
