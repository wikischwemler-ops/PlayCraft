//! Drives the real player from a script, only in builds with the feature `uitest`.
//! `PLAYCRAFT_SCRIPT=<file>` names the script; states go to `<file>.log`.
//!
//! Commands, one per line: `wait <ms>`, `move x y`, `click x y`, `rclick x y`, `double x y`,
//! `drag x1 y1 x2 y2`,
//! `mdrag` (the same with the wheel button), `wheel <notches>`, `zoom <notches>` (wheel with Ctrl), `swheel` (with Shift),
//! `key <name> [ctrl] [shift]`, `size w h`, `state <label>`, `csv <file>`, `keep music|video <folder>|<folder>`, `shot <file.png>`, `quit`.

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, Vec2, ViewportCommand};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `PLAYCRAFT_POS=x,y` opens the window there, to test on another screen. The
/// place of the window is not kept, so tests leave the user's own alone.
pub fn place(mut o: eframe::NativeOptions) -> eframe::NativeOptions {
    o.persist_window = false;
    let at = std::env::var("PLAYCRAFT_POS").ok();
    if let Some((x, y)) = at.as_deref().and_then(|v| v.split_once(',')) {
        if let (Ok(x), Ok(y)) = (x.parse::<f32>(), y.parse::<f32>()) {
            o.centered = false;
            o.viewport = o.viewport.with_position([x, y]);
        }
    }
    o
}

pub struct Script {
    lines: VecDeque<String>,
    /// Events of the following updates, one group per update.
    queued: VecDeque<Vec<Event>>,
    until: Instant,
    mouse: Pos2,
    log: String,
    log_path: PathBuf,
    pub state: Option<String>,
    pub csv: Option<PathBuf>,
    pub keep: Option<(String, Vec<PathBuf>)>,
    shot: Option<PathBuf>,
    pub done: bool,
}

impl Script {
    pub fn from_env() -> Option<Script> {
        let p = PathBuf::from(std::env::var_os("PLAYCRAFT_SCRIPT")?);
        let text = std::fs::read_to_string(&p).ok()?;
        Some(Script {
            lines: text.lines().map(str::to_owned).collect(),
            queued: VecDeque::new(),
            until: Instant::now(),
            mouse: Pos2::new(400.0, 300.0),
            log: String::new(),
            log_path: p.with_extension("log"),
            state: None,
            csv: None,
            keep: None,
            shot: None,
            done: false,
        })
    }

    pub fn write(&mut self, line: &str) {
        let _ = writeln!(self.log, "{line}");
        let _ = std::fs::write(&self.log_path, &self.log);
    }

    fn button(&self, pressed: bool, button: PointerButton) -> Event {
        Event::PointerButton {
            pos: self.mouse,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    /// Adds the next events to the input of this update.
    pub fn feed(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        ctx.request_repaint();
        raw.focused = true;
        // the real mouse must not disturb the test
        raw.events.retain(|e| {
            !matches!(
                e,
                Event::PointerMoved(_)
                    | Event::PointerGone
                    | Event::MouseWheel { .. }
                    | Event::PointerButton { .. }
            )
        });
        if let Some(ev) = self.queued.pop_front() {
            for e in &ev {
                if let Event::MouseWheel { modifiers, .. } | Event::Key { modifiers, .. } = e {
                    raw.modifiers = *modifiers;
                }
            }
            raw.events.extend(ev);
            return;
        }
        if Instant::now() < self.until || self.state.is_some() || self.shot.is_some() {
            return;
        }
        let Some(line) = self.lines.pop_front() else {
            return;
        };
        let w: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match w.first().copied().unwrap_or("") {
            "wait" => self.until = Instant::now() + Duration::from_millis(n(1) as u64),
            "move" => {
                self.mouse = Pos2::new(n(1), n(2));
                self.queued.push_back(vec![Event::PointerMoved(self.mouse)]);
            }
            c @ ("click" | "rclick" | "double") => {
                let button = if c == "rclick" {
                    PointerButton::Secondary
                } else {
                    PointerButton::Primary
                };
                self.mouse = Pos2::new(n(1), n(2));
                self.queued.push_back(vec![Event::PointerMoved(self.mouse)]);
                for _ in 0..if c == "double" { 2 } else { 1 } {
                    self.queued.push_back(vec![self.button(true, button)]);
                    self.queued.push_back(vec![self.button(false, button)]);
                }
            }
            c @ ("drag" | "mdrag") => {
                let button = if c == "drag" {
                    PointerButton::Primary
                } else {
                    PointerButton::Middle
                };
                let (a, b) = (Pos2::new(n(1), n(2)), Pos2::new(n(3), n(4)));
                self.mouse = a;
                self.queued.push_back(vec![Event::PointerMoved(a)]);
                self.queued.push_back(vec![self.button(true, button)]);
                for i in 1..=20 {
                    self.mouse = a.lerp(b, i as f32 / 20.0);
                    self.queued.push_back(vec![Event::PointerMoved(self.mouse)]);
                }
                self.queued.push_back(vec![self.button(false, button)]);
            }
            c @ ("wheel" | "zoom" | "swheel") => {
                let modifiers = match c {
                    "zoom" => Modifiers::CTRL,
                    "swheel" => Modifiers::SHIFT,
                    _ => Modifiers::NONE,
                };
                for _ in 0..n(1).abs() as usize {
                    self.queued.push_back(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Line,
                        delta: Vec2::new(0.0, n(1).signum()),
                        modifiers,
                    }]);
                }
            }
            "key" => {
                if let Some(key) = w.get(1).and_then(|k| egui::Key::from_name(k)) {
                    let ctrl = w.contains(&"ctrl");
                    let modifiers = Modifiers {
                        ctrl,
                        command: ctrl,
                        shift: w.contains(&"shift"),
                        ..Modifiers::NONE
                    };
                    for pressed in [true, false] {
                        self.queued.push_back(vec![Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers,
                        }]);
                    }
                }
            }
            "size" => {
                // the last window may have been left maximised
                ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(n(1), n(2))));
            }
            "csv" => self.csv = Some(w[1].into()),
            "keep" => {
                let dirs = w[2..].join(" ");
                self.keep = Some((w[1].into(), dirs.split('|').map(PathBuf::from).collect()));
            }
            "state" => self.state = Some(w[1..].join(" ")),
            "shot" => {
                self.shot = w.get(1).map(PathBuf::from);
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
            }
            "quit" => {
                self.done = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            _ => {}
        }
    }

    /// Copied text goes to the log, the clipboard of the user stays as it is.
    fn catch_copies(&mut self, ctx: &egui::Context) {
        let all = ctx.output_mut(|o| std::mem::take(&mut o.commands));
        for c in all {
            match c {
                egui::OutputCommand::CopyText(t) => self.write(&format!("copied {t}")),
                c => ctx.send_cmd(c),
            }
        }
    }

    pub fn save_shot(&mut self, ctx: &egui::Context) {
        self.catch_copies(ctx);
        let img = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        let Some(img) = img else { return };
        if let Some(p) = self.shot.take() {
            let [w, h] = img.size;
            let ok = image::save_buffer(
                &p,
                img.as_raw(),
                w as u32,
                h as u32,
                image::ExtendedColorType::Rgba8,
            );
            self.write(&format!("shot {} {w}x{h} {ok:?}", p.display()));
        }
    }
}
