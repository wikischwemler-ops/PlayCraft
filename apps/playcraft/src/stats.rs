//! Measurements in the running player, only with `PLAYCRAFT_STATS=<file>`.

use std::time::Instant;

#[derive(Default)]
pub struct Stats {
    path: Option<std::path::PathBuf>,
    last: Option<Instant>,
    /// Time between two screen updates while playing, in ms.
    gaps: Vec<f64>,
    /// Computing time of the UI per update, in ms.
    work: Vec<f64>,
    /// From a wheel notch until its picture is handed to the graphics card.
    steps: Vec<f64>,
    step_from: Option<Instant>,
    pictures: u64,
    shown: i64,
}

impl Stats {
    pub fn new() -> Stats {
        Stats {
            path: std::env::var_os("PLAYCRAFT_STATS").map(Into::into),
            ..Default::default()
        }
    }

    pub fn step(&mut self) {
        if self.path.is_some() {
            self.step_from.get_or_insert_with(Instant::now);
        }
    }

    pub fn update(&mut self, playing: bool, began: Instant, picture: i64, settled: bool) {
        if self.path.is_none() {
            return;
        }
        if playing {
            if let Some(l) = self.last {
                self.gaps.push((began - l).as_secs_f64() * 1e3);
            }
            self.last = Some(began);
            self.work.push(began.elapsed().as_secs_f64() * 1e3);
            self.pictures += u64::from(picture != self.shown);
        } else {
            self.last = None;
        }
        self.shown = picture;
        if settled {
            if let Some(t) = self.step_from.take() {
                self.steps.push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
    }

    pub fn write(&mut self, dropped: u64) {
        let Some(p) = &self.path else { return };
        let line = |name: &str, v: &mut Vec<f64>| {
            if v.is_empty() {
                return format!("{name}: none\n");
            }
            v.sort_by(f64::total_cmp);
            let q = |f: f64| v[((v.len() - 1) as f64 * f) as usize];
            format!(
                "{name}: {} values, p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms, max {:.2} ms\n",
                v.len(),
                q(0.5),
                q(0.95),
                q(0.99),
                q(1.0)
            )
        };
        let text = line("screen updates while playing", &mut self.gaps)
            + &line("UI work per update", &mut self.work)
            + &line("wheel notch to picture", &mut self.steps)
            + &format!(
                "pictures shown while playing: {}, left out: {dropped}\n",
                self.pictures
            );
        let _ = std::fs::write(p, text);
    }
}
