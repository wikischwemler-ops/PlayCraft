//! The panel with measured values and graphs of the current file, and their export
//! as a table.

use crate::app::{wheel_turns, App, Mode};
use crate::theme::{self, stage};
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    Ui, Vec2,
};
use pc_core::colours::Colours;
use pc_core::picture::Graph;
use pc_core::span::{round_steps, Span};
use pc_core::spectrum::{note, power_db, strongest};
use pc_core::time::{clock, clock_ms};
use pc_media::analysis::{
    scan_sound, scan_video, Cut, Detail, DetailMeter, Job, PictureMeter, SoundMeter, SoundScan,
    VideoScan, FLOOR, HIGHEST, LOWEST, ROWS,
};
use pc_media::reader::{Format, Frame, Matrix, Transfer, TICKS};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZES: [usize; 5] = [2048, 4096, 8192, 16384, 32768];
const PLOT: Color32 = Color32::from_rgb(9, 14, 16);
const GRID: Color32 = Color32::from_rgb(33, 45, 50);
/// Room for the numbers left of and below a graph.
const LEFT: f32 = 40.0;
const BELOW: f32 = 18.0;
/// Lowest height of the panel, and the size a small window gets when it opens.
const LEAST: f32 = 150.0;
const WINDOW: Vec2 = Vec2::new(620.0, 560.0);
/// Closest zoom: seconds, and share of the ten octaves of the spectrogram.
const LEAST_TIME: f64 = 0.2;
const LEAST_PITCH: f64 = 0.05;
const ALL_PITCH: Span = Span { from: 0.0, to: 1.0 };
/// Longest part of the spectrogram in seconds that is measured again when zoomed.
const LONGEST_CUT: f64 = 400.0;
/// Ends of the colour scale in dB.
const DARK: f32 = -100.0;
const BRIGHT: f32 = -10.0;
/// Room for the colour scale right of the spectrogram.
const SCALE: f32 = 46.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Picture,
    Pictures,
    Spectrum,
    Sound,
}

pub struct Analysis {
    pub open: bool,
    pub tab: Tab,
    size: usize,
    /// File and sound track the values below belong to.
    of: Option<(PathBuf, Option<u32>)>,
    sound: Option<Job<SoundScan>>,
    video: Option<Job<VideoScan>>,
    picture: Option<PictureMeter>,
    moment: Option<SoundMeter>,
    /// What was asked last: picture and whether the one before was there; moment.
    asked_picture: Option<(i64, bool, Instant)>,
    asked_moment: Option<(f64, usize, Instant)>,
    spectrogram: Option<(usize, Colours, TextureHandle)>,
    /// Zoomed part of the graphs over time in seconds, `None` for all.
    time: Option<Span>,
    /// Zoomed part of the spectrogram from 0 (lowest) to 1 (highest), `None` for all.
    pitch: Option<Span>,
    /// Length of the graphs over time, and where the playback was when they were drawn.
    length: f64,
    last: f64,
    /// Where the playback was before the last click into a graph.
    left_at: f64,
    /// Samples per transform of the zoomed spectrogram.
    cut_size: usize,
    detail: Option<DetailMeter>,
    asked_cut: Option<Cut>,
    detail_image: Option<(Arc<Detail>, Colours, TextureHandle)>,
    scopes: Option<(i64, TextureHandle, TextureHandle)>,
    /// Pixel of the picture under the mouse.
    pub pixel: Option<(usize, usize)>,
}

impl Analysis {
    pub fn new() -> Analysis {
        Analysis {
            open: false,
            tab: Tab::Picture,
            size: 8192,
            of: None,
            sound: None,
            video: None,
            picture: None,
            moment: None,
            asked_picture: None,
            asked_moment: None,
            spectrogram: None,
            time: None,
            pitch: None,
            length: 0.0,
            last: 0.0,
            left_at: 0.0,
            cut_size: 4096,
            detail: None,
            asked_cut: None,
            detail_image: None,
            scopes: None,
            pixel: None,
        }
    }

    fn reset(&mut self, of: Option<(PathBuf, Option<u32>)>) {
        *self = Analysis {
            open: self.open,
            tab: self.tab,
            size: self.size,
            cut_size: self.cut_size,
            of,
            ..Analysis::new()
        };
    }

    /// Values as text for the checks in the running player.
    #[cfg(feature = "uitest")]
    pub fn describe(&self) -> String {
        let mut o = String::new();
        if let Some(p) = self.picture.as_ref().and_then(|p| p.answer()) {
            let s = &p.stats;
            let _ = write!(
                o,
                "measured=t{:.4} min{} max{} mean{:.3} change{:.3?} ",
                p.time as f64 / TICKS,
                s.min,
                s.max,
                s.mean,
                s.change
            );
        }
        if let Some(m) = self.moment.as_ref().and_then(|m| m.answer()) {
            let _ = write!(
                o,
                "tone={:.2?}@{:.3} ",
                strongest(&m.power, m.step()),
                m.time
            );
        }
        if let Some(s) = &self.sound {
            let s = s.lock();
            let i = s.result.as_ref().map(|r| (r.integrated, r.true_peak));
            let _ = write!(o, "sound=done{} {i:.2?} ", s.done);
        }
        if let Some(v) = &self.video {
            let v = v.lock();
            let _ = write!(
                o,
                "video=done{} {} {:.3?} ",
                v.done,
                v.points.len(),
                v.rate()
            );
        }
        let _ = write!(o, "pixel={:?}", self.pixel);
        let _ = write!(o, " time={:.3?} pitch={:.3?}", self.time, self.pitch);
        if let Some(d) = self.detail.as_ref().and_then(|d| d.answer()) {
            let _ = write!(o, " detail={:.3?}", d.cut);
        }
        o
    }
}

// ---- drawing ----

/// Dark to light in one colour, for amounts from 0 to 1.
fn shade(t: f32) -> Color32 {
    const LIGHT: Color32 = Color32::from_rgb(240, 255, 251);
    if t < 0.65 {
        PLOT.lerp_to_gamma(stage::accent(), t / 0.65)
    } else {
        stage::accent().lerp_to_gamma(LIGHT, (t - 0.65) / 0.35)
    }
}

/// A graph with its two scales.
struct Axes {
    r: Rect,
    x: (f64, f64),
    y: (f64, f64),
    log: bool,
}

/// What a graph over time can do besides showing: zoom and move.
#[derive(Clone, Copy)]
struct Zoom {
    all: Span,
    time: Option<Span>,
    pitch: Option<Span>,
    /// Double-clicked: the jump of the first click is taken back.
    back: bool,
}

impl Zoom {
    fn new(length: f64, time: Option<Span>, pitch: Option<Span>) -> Zoom {
        Zoom {
            all: Span::new(0.0, length),
            time,
            pitch,
            back: false,
        }
    }

    /// Where to go after the clicks in all graphs of a page.
    fn target(&self, clicked: Option<f64>, now: f64, left_at: &mut f64) -> Option<f64> {
        if self.back {
            return Some(*left_at);
        }
        if clicked.is_some() {
            *left_at = now;
        }
        clicked
    }
    fn time(&self) -> Span {
        self.time.unwrap_or(self.all)
    }
    fn pitch(&self) -> Span {
        self.pitch.unwrap_or(ALL_PITCH)
    }
    fn set_time(&mut self, s: Span) {
        self.time = (s.len() < self.all.len() * 0.9999).then_some(s);
    }
    fn set_pitch(&mut self, s: Span) {
        self.pitch = (s.len() < 0.9999).then_some(s);
    }

    /// Wheel, dragging and double-click over a graph; `pitch` for the spectrogram.
    fn touch(&mut self, ui: &Ui, a: &Axes, resp: &egui::Response, pitch: bool) {
        if let Some(m) = resp.hover_pos() {
            for (n, keys) in wheel_turns(ui.ctx()) {
                let factor = f64::from(1.25f32.powf(n));
                if pitch && keys.shift {
                    let s = self.pitch().zoom(factor, a.up(m.y), ALL_PITCH, LEAST_PITCH);
                    self.set_pitch(s);
                } else {
                    let s = self.time().zoom(factor, a.at(m.x), self.all, LEAST_TIME);
                    self.set_time(s);
                }
                ui.ctx().request_repaint();
            }
            if resp.dragged() || self.time.is_some() || self.pitch.is_some() {
                ui.ctx().set_cursor_icon(if resp.dragged() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Crosshair
                });
            }
        }
        let d = resp.drag_delta();
        if d != Vec2::ZERO {
            let t = self.time();
            self.set_time(t.shift(-f64::from(d.x / a.r.width()) * t.len(), self.all));
            if pitch {
                let y = self.pitch();
                self.set_pitch(y.shift(f64::from(d.y / a.r.height()) * y.len(), ALL_PITCH));
            }
            ui.ctx().request_repaint();
        }
        if resp.double_clicked() {
            (self.time, self.pitch) = (None, None);
            self.back = true;
        }
    }
}

/// Frequency at a height of the spectrogram from 0 to 1, and back.
fn hz_at(y: f64) -> f64 {
    f64::from(LOWEST) * f64::from(HIGHEST / LOWEST).powf(y)
}
fn height_of(hz: f64) -> f64 {
    (hz / f64::from(LOWEST)).ln() / f64::from(HIGHEST / LOWEST).ln()
}

/// Colours for the 256 levels of a spectrogram.
fn level_colours(c: Colours) -> Vec<Color32> {
    (0..=255)
        .map(|v| {
            let db = FLOOR * (1.0 - v as f32 / 255.0);
            let [r, g, b] = c.at((db - DARK) / (BRIGHT - DARK));
            Color32::from_rgb(r, g, b)
        })
        .collect()
}

/// The colour scale with its levels, right of a graph.
fn colour_scale(p: &egui::Painter, r: Rect, c: Colours) {
    let bar = Rect::from_min_max(
        Pos2::new(r.right() + 8.0, r.top()),
        Pos2::new(r.right() + 18.0, r.bottom()),
    );
    let mut mesh = egui::Mesh::default();
    let steps = 48;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let [cr, cg, cb] = c.at(t);
        let y = bar.bottom() - bar.height() * t;
        for x in [bar.left(), bar.right()] {
            mesh.colored_vertex(Pos2::new(x, y), Color32::from_rgb(cr, cg, cb));
        }
        if i > 0 {
            let k = i * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(mesh);
    let marks: &[f32] = if bar.height() < 70.0 {
        &[DARK, BRIGHT]
    } else {
        &[DARK, -70.0, -40.0, BRIGHT]
    };
    for db in marks {
        let y = bar.bottom() - bar.height() * (db - DARK) / (BRIGHT - DARK);
        p.text(
            Pos2::new(
                bar.right() + 4.0,
                y.clamp(bar.top() + 6.0, bar.bottom() - 6.0),
            ),
            Align2::LEFT_CENTER,
            format!("{db:.0}"),
            FontId::proportional(12.0),
            theme::muted(),
        );
    }
    p.text(
        Pos2::new(r.right() + 8.0, r.top() - 19.0),
        Align2::LEFT_TOP,
        "dBFS",
        FontId::proportional(12.0),
        theme::muted(),
    );
}

/// 1500 as 1.5k.
fn hz_label(hz: f64) -> String {
    if hz >= 999.5 {
        format!("{}k", hz.round() / 1000.0)
    } else {
        format!("{hz:.0}")
    }
}

impl Axes {
    /// Leaves room for the scales in `all` and draws the heading.
    fn new(ui: &Ui, all: Rect, title: &str, x: (f64, f64), y: (f64, f64), log: bool) -> Axes {
        let p = ui.painter();
        p.text(
            all.left_top() + Vec2::new(LEFT, 0.0),
            Align2::LEFT_TOP,
            title,
            FontId::proportional(13.0),
            theme::text(),
        );
        let r = Rect::from_min_max(
            all.min + Vec2::new(LEFT, 19.0),
            all.max - Vec2::new(6.0, BELOW),
        );
        p.rect_filled(r, 0.0, PLOT);
        Axes { r, x, y, log }
    }

    fn px(&self, v: f64) -> f32 {
        let (a, b) = self.x;
        let t = if self.log {
            (v / a).ln() / (b / a).ln()
        } else {
            (v - a) / (b - a)
        };
        self.r.left() + self.r.width() * t as f32
    }

    fn py(&self, v: f64) -> f32 {
        let t = (v - self.y.0) / (self.y.1 - self.y.0);
        self.r.bottom() - self.r.height() * (t as f32).clamp(0.0, 1.0)
    }

    /// Value of the horizontal scale at a place on the screen.
    fn at(&self, x: f32) -> f64 {
        let t = f64::from(((x - self.r.left()) / self.r.width()).clamp(0.0, 1.0));
        let (a, b) = self.x;
        if self.log {
            a * (b / a).powf(t)
        } else {
            a + (b - a) * t
        }
    }

    /// Value of the upright scale at a place on the screen.
    fn up(&self, y: f32) -> f64 {
        let t = f64::from(((self.r.bottom() - y) / self.r.height()).clamp(0.0, 1.0));
        self.y.0 + (self.y.1 - self.y.0) * t
    }

    /// The part of an image that lies in view, if it covers `x` and `y` of the scales.
    fn image(&self, p: &egui::Painter, t: &TextureHandle, x: (f64, f64), y: (f64, f64)) {
        let (x0, x1) = (x.0.max(self.x.0), x.1.min(self.x.1));
        let (y0, y1) = (y.0.max(self.y.0), y.1.min(self.y.1));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let u = |v: f64| ((v - x.0) / (x.1 - x.0)) as f32;
        let v = |v: f64| (1.0 - (v - y.0) / (y.1 - y.0)) as f32;
        p.image(
            t.id(),
            Rect::from_min_max(
                Pos2::new(self.px(x0), self.py(y1)),
                Pos2::new(self.px(x1), self.py(y0)),
            ),
            Rect::from_min_max(Pos2::new(u(x0), v(y1)), Pos2::new(u(x1), v(y0))),
            Color32::WHITE,
        );
    }

    /// Labels of the spectrogram, more of them the closer it is.
    fn pitches(&self, p: &egui::Painter) {
        let (low, high) = (hz_at(self.y.0), hz_at(self.y.1));
        let h = f64::from(self.r.height());
        let decade = h / (high / low).log10();
        let marks = if high / low < 8.0 {
            round_steps(Span::new(low, high), (h / 22.0) as usize, 1.0)
        } else {
            let steps: &[f64] = if decade > 60.0 {
                &[1.0, 2.0, 5.0]
            } else {
                &[1.0]
            };
            [10.0, 100.0, 1e3, 1e4]
                .iter()
                .flat_map(|d| steps.iter().map(move |s| s * d))
                .filter(|hz| (low..=high).contains(hz))
                .collect()
        };
        for hz in marks {
            self.row(p, height_of(hz), &hz_label(hz));
        }
    }

    fn row(&self, p: &egui::Painter, y: f64, label: &str) {
        let at = self.py(y);
        p.hline(self.r.x_range(), at, Stroke::new(1.0_f32, GRID));
        p.text(
            Pos2::new(self.r.left() - 5.0, at),
            Align2::RIGHT_CENTER,
            label,
            FontId::proportional(12.0),
            theme::muted(),
        );
    }

    fn column(&self, p: &egui::Painter, x: f64, label: &str, line: bool) {
        let at = self.px(x);
        if !(self.r.left() - 0.5..=self.r.right() + 0.5).contains(&at) {
            return;
        }
        if line {
            p.vline(at, self.r.y_range(), Stroke::new(1.0_f32, GRID));
        }
        let g = p.layout_no_wrap(label.into(), FontId::proportional(12.0), theme::muted());
        // the outer labels stay inside
        let left =
            (at - g.size().x / 2.0).clamp(self.r.left() - LEFT, self.r.right() + 6.0 - g.size().x);
        p.galley(Pos2::new(left, self.r.bottom() + 3.0), g, theme::muted());
    }

    fn times(&self, p: &egui::Painter, line: bool) {
        let (a, b) = self.x;
        let room = (b - a) / f64::from(self.r.width() / 80.0);
        let step = [
            0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0, 120.0, 300.0,
            600.0, 1200.0,
        ]
        .into_iter()
        .find(|s| *s >= room)
        .unwrap_or(3600.0);
        let digits = match step {
            0.0..0.1 => 2,
            0.1..1.0 => 1,
            _ => 0,
        };
        for i in (a / step).ceil() as i64..=(b / step).floor() as i64 {
            let t = i as f64 * step;
            let label = if digits > 0 {
                // rounded first, so 59.999 does not become 0:60
                let units = 10i64.pow(digits);
                let n = (t * units as f64).round() as i64;
                let (s, part) = (n / units, n % units);
                let part = format!("{part:0w$}", w = digits as usize);
                match s / 3600 {
                    0 => format!("{}:{:02}.{part}", s / 60, s % 60),
                    h => format!("{h}:{:02}:{:02}.{part}", s / 60 % 60, s % 60),
                }
            } else if b >= 3600.0 {
                clock(t)
            } else {
                let s = t.round() as u64;
                format!("{}:{:02}", s / 60, s % 60)
            };
            self.column(p, t, &label, line);
        }
    }

    fn frequencies(&self, p: &egui::Painter, line: bool) {
        for (hz, l) in [
            (20.0, "20"),
            (50.0, "50"),
            (100.0, "100"),
            (200.0, "200"),
            (500.0, "500"),
            (1e3, "1k"),
            (2e3, "2k"),
            (5e3, "5k"),
            (1e4, "10k"),
            (2e4, "20k Hz"),
        ] {
            if hz <= self.x.1 * 1.001 {
                self.column(p, hz, l, line);
            }
        }
    }

    /// One line; with more values than pixels it covers all of them.
    fn line(&self, p: &egui::Painter, values: impl Iterator<Item = (f64, f64)>) {
        let stroke = Stroke::new(1.5_f32, stage::accent());
        let p = p.with_clip_rect(self.r);
        let mut points: Vec<Pos2> = Vec::new();
        let mut now: Option<(i32, f32, f32)> = None;
        let mut close = |n: (i32, f32, f32)| {
            let x = n.0 as f32;
            // in turns up and down, so the line does not run back
            let up = points.last().is_some_and(|l| l.y > n.2);
            let (a, b) = if up { (n.2, n.1) } else { (n.1, n.2) };
            points.push(Pos2::new(x, a));
            if n.2 - n.1 > 0.5 {
                points.push(Pos2::new(x, b));
            }
        };
        // of the values outside only the nearest on each side, for the line to the edge
        let mut before = None;
        let mut ended = false;
        let shown = values.flat_map(|(x, y)| {
            if ended {
                return [None, None];
            }
            if x < self.x.0 {
                before = Some((x, y));
                return [None, None];
            }
            ended = x > self.x.1;
            [before.take(), Some((x, y))]
        });
        for (x, y) in shown.flatten() {
            let (x, y) = (self.px(x).round() as i32, self.py(y));
            match &mut now {
                Some(n) if n.0 == x => {
                    n.1 = n.1.min(y);
                    n.2 = n.2.max(y);
                }
                n => {
                    if let Some(n) = n.replace((x, y, y)) {
                        close(n);
                    }
                }
            }
        }
        if let Some(n) = now {
            close(n);
        }
        p.add(egui::Shape::line(points, stroke));
    }

    /// Dashed line with its name.
    fn limit(&self, p: &egui::Painter, y: f64, name: &str) {
        let at = self.py(y);
        p.extend(egui::Shape::dashed_line(
            &[Pos2::new(self.r.left(), at), Pos2::new(self.r.right(), at)],
            Stroke::new(1.5_f32, stage::muted()),
            6.0,
            4.0,
        ));
        let above = at > self.r.top() + 18.0;
        tag(
            p,
            Pos2::new(self.r.right() - 4.0, at + if above { -3.0 } else { 3.0 }),
            if above {
                Align2::RIGHT_BOTTOM
            } else {
                Align2::RIGHT_TOP
            },
            name,
        );
    }

    fn playhead(&self, p: &egui::Painter, t: f64) {
        if !(self.x.0..=self.x.1).contains(&t) {
            return;
        }
        p.vline(
            self.px(t),
            self.r.y_range(),
            Stroke::new(1.5_f32, stage::text()),
        );
    }

    /// Cross under the mouse with a text; gives back a clicked place.
    fn hover(&self, ui: &Ui, id: &str, text: impl FnOnce(f64, f64) -> String) -> Option<f64> {
        let resp = ui.interact(self.r, ui.id().with(id), Sense::click());
        self.point(ui, &resp, text)
    }

    /// The same for a graph that is already in use.
    fn point(
        &self,
        ui: &Ui,
        resp: &egui::Response,
        text: impl FnOnce(f64, f64) -> String,
    ) -> Option<f64> {
        let at = resp.hover_pos()?;
        let p = ui.painter();
        let thin = Stroke::new(1.0_f32, stage::muted());
        p.vline(at.x, self.r.y_range(), thin);
        let x = self.at(at.x);
        let t = text(x, self.up(at.y));
        let right = at.x > self.r.center().x;
        let place = Pos2::new(
            at.x + if right { -10.0 } else { 10.0 },
            at.y.clamp(self.r.top() + 12.0, self.r.bottom() - 12.0),
        );
        let align = if right {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        };
        tag(p, place, align, &t);
        // the second click of a double-click only resets the zoom
        (resp.clicked() && !resp.double_clicked()).then_some(x)
    }
}

/// Text on a plate, readable over every graph.
fn tag(p: &egui::Painter, at: Pos2, align: Align2, text: &str) {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(13.0), stage::text());
    let r = align.anchor_size(at, g.size() + Vec2::new(10.0, 4.0));
    p.rect_filled(r, 4.0, stage::bg().gamma_multiply(0.88));
    p.galley(r.min + Vec2::new(5.0, 2.0), g, stage::text());
}

fn image(p: &egui::Painter, t: &TextureHandle, r: Rect) {
    let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    p.image(t.id(), r, all, Color32::WHITE);
}

/// Levels as in [`SoundScan`]; `share` columns become one.
fn spectrogram_image(levels: &[u8], share: usize, colours: Colours) -> ColorImage {
    let wide = (levels.len() / ROWS).div_ceil(share).max(1);
    let shades = level_colours(colours);
    let mut img = ColorImage::new([wide, ROWS], PLOT);
    let mut most = vec![0u8; ROWS];
    for (x, c) in levels.as_chunks::<ROWS>().0.iter().enumerate() {
        if x % share == 0 {
            most.fill(0);
        }
        for (y, v) in c.iter().enumerate() {
            most[y] = most[y].max(*v);
            img.pixels[(ROWS - 1 - y) * wide + x / share] = shades[usize::from(most[y])];
        }
    }
    img
}

fn graph_image(g: &Graph) -> ColorImage {
    let shades: Vec<Color32> = (0..=255)
        .map(|v| match v {
            // the grid shows through
            0 => Color32::TRANSPARENT,
            v => shade(0.2 + 0.8 * v as f32 / 255.0),
        })
        .collect();
    ColorImage {
        size: [g.width, g.height],
        pixels: g.levels.iter().map(|v| shades[usize::from(*v)]).collect(),
    }
}

fn numbers(ui: &mut Ui, rows: &[(&str, String, &str)]) {
    egui::ScrollArea::vertical()
        .id_salt("numbers")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            egui::Grid::new("numbers")
                .num_columns(2)
                .spacing(Vec2::new(12.0, 3.0))
                .show(ui, |ui| {
                    for (name, value, tip) in rows {
                        let l = ui.label(RichText::new(*name).size(13.0).color(theme::muted()));
                        ui.label(RichText::new(value).size(13.0));
                        if !tip.is_empty() {
                            l.on_hover_text(*tip);
                        }
                        ui.end_row();
                    }
                });
        });
}

/// A value that may be missing.
fn or_dash(v: Option<f64>, unit: &str) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{v:.1} {unit}"),
        _ => "-".into(),
    }
}

/// Size and depth, and how the colours are stored.
fn describe_format(f: &Format) -> (String, String) {
    let size = format!(
        "{} x {}, {} bit",
        f.width,
        f.height,
        if f.ten_bit { 10 } else { 8 }
    );
    let colours = format!(
        "{}, {} range{}",
        match f.matrix {
            Matrix::Bt601 => "BT.601",
            Matrix::Bt709 => "BT.709",
            Matrix::Bt2020 => "BT.2020",
        },
        if f.full_range { "full" } else { "limited" },
        match f.transfer {
            Transfer::Sdr => "",
            Transfer::Pq => ", PQ",
            Transfer::Hlg => ", HLG",
        }
    );
    (size, colours)
}

/// Pixel values: coordinates, code values, and red, green, blue in percent.
fn pixel_rows(f: &Frame, (x, y): (usize, usize)) -> [(&'static str, String, &'static str); 3] {
    let v = f.planes().pixel(x, y);
    let [r, g, b] = f.format.rgb(v).map(|v| v * 100.0);
    [
        (
            "Pixel x, y",
            format!("{x}, {y}"),
            "Under the mouse, counted from 0 at the top left of the stored picture",
        ),
        (
            "Y, Cb, Cr",
            format!("{}, {}, {}", v[0], v[1], v[2]),
            "Code values in the file; four pixels share Cb and Cr",
        ),
        (
            "R, G, B",
            format!("{r:.1}, {g:.1}, {b:.1} %"),
            "Signal values: 0 % is black, 100 % is white. HDR is not converted.",
        ),
    ]
}

// ---- the panel ----

impl App {
    /// Starts what the open page needs, and drops the values of another file.
    fn measure(&mut self, ctx: &egui::Context) {
        let song = self.is_song();
        let Some(e) = &self.engine else { return };
        let (tracks, track) = e.tracks();
        let track = track.filter(|_| !song);
        let of = self.list.current().map(|p| (p.clone(), track));
        if self.analysis.of != of {
            self.analysis.reset(of);
        }
        let a = &mut self.analysis;
        let song_tab = matches!(a.tab, Tab::Spectrum | Tab::Sound);
        if song && !song_tab {
            a.tab = Tab::Sound;
        }
        if self.info.is_none() || self.failed.is_some() {
            return;
        }
        let Some((path, _)) = a.of.clone() else {
            return;
        };
        let wake = || {
            let ctx = ctx.clone();
            Arc::new(move || ctx.request_repaint())
        };
        let playing = e.is_playing();
        let sound = song || !tracks.is_empty();
        match a.tab {
            Tab::Picture => {
                let Some(f) = &self.frame else { return };
                let before = e
                    .frame_before()
                    .filter(|_| e.frame().is_some_and(|n| n.time == f.time));
                let new = match a.asked_picture {
                    None => true,
                    // while playing as many as are easy to follow
                    Some((t, had, when)) => {
                        (t != f.time || !had && before.is_some())
                            && (!playing || when.elapsed() > Duration::from_millis(100))
                    }
                };
                if new {
                    a.asked_picture = Some((f.time, before.is_some(), Instant::now()));
                    a.picture
                        .get_or_insert_with(|| PictureMeter::new(wake()))
                        .ask(f.clone(), before);
                }
            }
            Tab::Spectrum if sound => {
                let t = e.position();
                let new = match a.asked_moment {
                    None => true,
                    Some((old, size, when)) => {
                        (old != t || size != a.size)
                            && (!playing || when.elapsed() > Duration::from_millis(40))
                    }
                };
                if new {
                    a.asked_moment = Some((t, a.size, Instant::now()));
                    a.moment
                        .get_or_insert_with(|| SoundMeter::new(&path, track, wake()))
                        .ask(t, a.size);
                }
            }
            Tab::Sound if sound => {
                a.sound
                    .get_or_insert_with(|| scan_sound(&path, track, wake()));
            }
            _ => {}
        }
    }

    /// The panel is in view, not only wanted.
    pub fn analysis_shown(&self) -> bool {
        self.analysis.open && self.mode == Mode::Normal
    }

    pub fn toggle_analysis(&mut self, ctx: &egui::Context) {
        self.analysis.open = !self.analysis_shown();
        if self.analysis.open && self.mode != Mode::Normal {
            // full screen and mini player have no room for it
            self.set_mode(ctx, Mode::Normal);
        }
        let size = ctx.screen_rect().size();
        if self.analysis.open && (size.x < WINDOW.x || size.y < WINDOW.y) {
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size.max(WINDOW)));
            if let Some(f) = &self.fit {
                f.check_soon(ctx);
            }
        }
        if !self.analysis.open {
            // stops the work in the background
            self.analysis.reset(None);
        }
    }

    pub fn analysis_panel(&mut self, ctx: &egui::Context) {
        self.measure(ctx);
        // the picture keeps some room as well
        let most = (ctx.available_rect().height() - 90.0).min(ctx.screen_rect().height() * 0.6);
        if most < LEAST {
            return;
        }
        egui::TopBottomPanel::bottom("analysis")
            .resizable(true)
            .default_height(310.0_f32.min(most))
            .height_range(LEAST..=most)
            .frame(
                egui::Frame::NONE
                    .fill(theme::bar())
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                self.analysis_head(ui);
                ui.add_space(4.0);
                let body = ui.available_rect_before_wrap();
                ui.allocate_rect(body, Sense::hover());
                let split = body.left() + (body.width() * 0.3).clamp(262.0, 330.0);
                let left = Rect::from_min_max(body.min, Pos2::new(split - 12.0, body.bottom()));
                let right = Rect::from_min_max(Pos2::new(split, body.top()), body.max);
                let mut left = ui.new_child(egui::UiBuilder::new().max_rect(left));
                let mut right = ui.new_child(egui::UiBuilder::new().max_rect(right));
                let go = match self.analysis.tab {
                    Tab::Picture => {
                        self.picture_page(&mut left, &mut right);
                        None
                    }
                    Tab::Pictures => self.pictures_page(&mut left, &mut right),
                    Tab::Spectrum => {
                        self.spectrum_page(&mut left, &mut right);
                        None
                    }
                    Tab::Sound => self.sound_page(&mut left, &mut right),
                };
                if let (Some(t), Some(e)) = (go, &self.engine) {
                    e.seek(t);
                }
            });
    }

    fn analysis_head(&mut self, ui: &mut Ui) {
        let song = self.is_song();
        let more = match self.analysis.tab {
            Tab::Pictures => 160.0,
            Tab::Sound => 360.0,
            _ => 0.0,
        };
        let narrow = ui.available_width() < more + if song { 580.0 } else { 780.0 };
        ui.horizontal(|ui| {
            let tabs: &[(Tab, &str, &str)] = &[
                (Tab::Picture, "Picture", "Values of the picture in view"),
                (
                    Tab::Pictures,
                    "Video over time",
                    "Every picture of the video",
                ),
                (Tab::Spectrum, "Spectrum", "Frequencies at this moment"),
                (
                    Tab::Sound,
                    "Sound over time",
                    "Spectrogram and loudness of the whole track",
                ),
            ];
            for (t, name, tip) in &tabs[if song { 2 } else { 0 }..] {
                let on = self.analysis.tab == *t;
                let b = egui::Button::new(RichText::new(*name).color(if on {
                    theme::accent()
                } else {
                    theme::text()
                }))
                .fill(if on { theme::deep() } else { theme::bar() });
                if ui.add(b).on_hover_text(*tip).clicked() {
                    self.analysis.tab = *t;
                }
            }
            if !narrow {
                self.analysis_tools(ui);
            }
        });
        if narrow {
            ui.horizontal(|ui| self.analysis_tools(ui));
        }
    }

    fn analysis_tools(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.analysis.tab == Tab::Spectrum {
            egui::ComboBox::from_id_salt("samples")
                .selected_text(format!("{} samples", self.analysis.size))
                .show_ui(ui, |ui| {
                    for s in SIZES {
                        ui.selectable_value(&mut self.analysis.size, s, format!("{s} samples"));
                    }
                })
                .response
                .on_hover_text("More samples tell closer tones apart, fewer show faster changes");
        }
        if matches!(self.analysis.tab, Tab::Pictures | Tab::Sound) {
            self.zoom_tools(ui);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Close").on_hover_text("A").clicked() {
                self.toggle_analysis(&ctx);
            }
            let table = self.table_ready();
            if ui
                .add_enabled(table, egui::Button::new("Save as CSV..."))
                .on_hover_text("The values of this page as a table")
                .clicked()
            {
                if let Some((name, text)) = self.table() {
                    self.save_table(&ctx, name, text);
                }
            }
        });
    }

    fn zoom_tools(&mut self, ui: &mut Ui) {
        let a = &mut self.analysis;
        let zoomed = a.time.is_some() || a.pitch.is_some();
        let closer = a.time.is_some();
        let all = Span::new(0.0, a.length);
        let mut by = |ui: &mut Ui, sign: &str, tip: &str, on: bool, factor: f64| {
            let b = egui::Button::new(RichText::new(sign).font(theme::strong(15.0)))
                .min_size(Vec2::splat(26.0));
            if ui.add_enabled(on, b).on_hover_text(tip).clicked() {
                let t = a.time.unwrap_or(all);
                // around the playback if that is in view
                let at = if t.contains(a.last) {
                    a.last
                } else {
                    (t.from + t.to) / 2.0
                };
                let t = t.zoom(factor, at, all, LEAST_TIME);
                a.time = (t.len() < all.len() * 0.9999).then_some(t);
            }
        };
        by(
            ui,
            "+",
            "Zoom in: the wheel over a graph",
            !all.is_empty(),
            2.0,
        );
        by(ui, "\u{2212}", "Zoom out", closer, 0.5);
        if ui
            .add_enabled(zoomed, egui::Button::new("Whole length"))
            .on_hover_text("Double-click on a graph")
            .clicked()
        {
            (a.time, a.pitch) = (None, None);
        }
        if a.tab == Tab::Sound {
            egui::ComboBox::from_id_salt("colours")
                .width(76.0)
                .selected_text(self.cfg.colours.name())
                .show_ui(ui, |ui| {
                    for c in Colours::ALL {
                        ui.selectable_value(&mut self.cfg.colours, c, c.name());
                    }
                })
                .response
                .on_hover_text("Colours of the spectrogram");
            if zoomed {
                egui::ComboBox::from_id_salt("cut samples")
                    .width(76.0)
                    .selected_text(a.cut_size.to_string())
                    .show_ui(ui, |ui| {
                        for s in SIZES {
                            ui.selectable_value(&mut a.cut_size, s, format!("{s} samples"));
                        }
                    })
                    .response
                    .on_hover_text(
                        "Samples per transform of the zoomed spectrogram: more tell closer tones apart, fewer show faster changes",
                    );
            }
        }
    }

    fn picture_page(&mut self, left: &mut Ui, right: &mut Ui) {
        let Some(m) = self.analysis.picture.as_ref().and_then(|p| p.answer()) else {
            left.label("Measuring...");
            return;
        };
        let s = &m.stats;
        let top = if m.format.ten_bit { 1023 } else { 255 };
        let mut rows = vec![
            ("Time", clock_ms(m.time as f64 / TICKS), "From the file"),
            ("Format", describe_format(&m.format).0, ""),
            (
                "Colours",
                describe_format(&m.format).1,
                "Matrix and range of the code values",
            ),
        ];
        match (self.analysis.pixel, &self.frame) {
            (Some(at), Some(f)) => rows.extend(pixel_rows(f, at)),
            _ => rows.push(("Pixel", "point at the picture".into(), "")),
        }
        rows.extend([
            (
                "Luma mean",
                format!("{:.2} of {top}", s.mean),
                "Brightness in code values of the file",
            ),
            ("Luma deviation", format!("{:.2}", s.deviation), "Standard deviation: contrast"),
            (
                "Min, median, max",
                format!("{}, {}, {}", s.min, s.median(), s.max),
                "Luma in code values",
            ),
            (
                "At black, at white",
                format!("{:.2} %, {:.2} %", s.black * 100.0, s.white * 100.0),
                "Share of pixels at or beyond the limits, where detail may be lost",
            ),
            (
                "Change",
                s.change.map_or("-".into(), |v| format!("{v:.3}")),
                "Mean absolute difference of the luma to the picture before, in code values",
            ),
            (
                "Sharpness",
                format!("{:.1}", s.sharpness),
                "Variance of the Laplacian. Good to compare pictures of the same scene; noise counts as well.",
            ),
            (
                "Entropy",
                format!("{:.2} bit", s.entropy()),
                "Of the luma histogram, per pixel",
            ),
            ("Mean Cb, Cr", format!("{:.1}, {:.1}", s.mean_cb, s.mean_cr), ""),
        ]);
        numbers(left, &rows);

        let all = right.max_rect();
        let ui = &*right;
        if self.analysis.scopes.as_ref().map(|s| s.0) != Some(m.time) {
            let load = |n: &str, g: &Graph| {
                ui.ctx()
                    .load_texture(n, graph_image(g), egui::TextureOptions::LINEAR)
            };
            self.analysis.scopes = Some((
                m.time,
                load("waveform", &m.waveform),
                load("vectorscope", &m.vectors),
            ));
        }
        let Some((_, wave, vectors)) = &self.analysis.scopes else {
            return;
        };
        let p = ui.painter();
        let limits = m.format.limits();
        let levels = |a: &Axes| {
            for v in [0, 64, 128, 192, 255] {
                let v = if m.format.ten_bit { v * 4 } else { v };
                a.row(p, f64::from(v), &v.to_string());
            }
        };
        // square for the colours, the rest in halves
        // with little room the vectorscope goes first, then the waveform
        let graphs = match all.width() {
            0.0..400.0 => 1,
            400.0..480.0 => 2,
            _ => 3,
        };
        let side = match graphs {
            3 => (all.height() - 19.0 - BELOW + LEFT + 6.0).min(all.width() * 0.34),
            _ => 0.0,
        };
        let half = (all.width() - side) / graphs.min(2) as f32;
        let part = |x: f32, w: f32| {
            Rect::from_min_size(
                all.left_top() + Vec2::new(x, 0.0),
                Vec2::new(w, all.height()),
            )
        };

        let most = s.histogram.iter().copied().max().unwrap_or(1).max(1);
        let a = Axes::new(
            ui,
            part(0.0, half),
            "Luma histogram (root scale)",
            (0.0, f64::from(top)),
            (0.0, f64::from(most).sqrt()),
            false,
        );
        for v in [0, 64, 128, 192, 255] {
            let v = if m.format.ten_bit { v * 4 } else { v };
            a.column(p, f64::from(v), &v.to_string(), true);
        }
        for v in [most / 4, most] {
            a.row(p, f64::from(v).sqrt(), &short(v));
        }
        let mut mesh = egui::Mesh::default();
        let columns = a.r.width().max(1.0) as usize;
        let n = s.histogram.len();
        for x in 0..columns.min(n * 8) {
            let from = x * n / columns;
            let to = ((x + 1) * n / columns).clamp(from + 1, n);
            let c = s.histogram[from..to].iter().copied().max().unwrap_or(0);
            if c > 0 {
                let l = a.r.left() + x as f32;
                let y = a.py(f64::from(c).sqrt()).min(a.r.bottom() - 1.0);
                mesh.add_colored_rect(
                    Rect::from_min_max(Pos2::new(l, y), Pos2::new(l + 1.0, a.r.bottom())),
                    stage::accent(),
                );
            }
        }
        p.add(mesh);
        a.hover(ui, "histogram", |x, _| {
            let v = (x.round() as usize).min(n - 1);
            let c = s.histogram[v];
            let all: u32 = s.histogram.iter().sum();
            format!(
                "luma {v}: {c} pixels, {:.2} %",
                f64::from(c) / f64::from(all.max(1)) * 100.0
            )
        });

        if graphs < 2 {
            return;
        }
        let w = f64::from(m.format.width);
        let a = Axes::new(
            ui,
            part(half, half),
            "Waveform: luma from left to right",
            (0.0, w),
            (0.0, f64::from(top)),
            false,
        );
        levels(&a);
        image(p, wave, a.r);
        for x in [0.0, 0.5, 1.0] {
            a.column(p, (w * x).round(), &format!("{:.0}", w * x), false);
        }
        if !m.format.full_range {
            a.limit(p, f64::from(limits.1), "white");
            a.limit(p, f64::from(limits.0), "black");
        }
        a.hover(ui, "waveform", |x, y| format!("x {x:.0}, luma {y:.0}"));

        if graphs < 3 {
            return;
        }
        let a = Axes::new(
            ui,
            part(half * 2.0, side),
            "Vectorscope: Cb, Cr",
            (0.0, f64::from(top)),
            (0.0, f64::from(top)),
            false,
        );
        let square = a.r.width().min(a.r.height());
        let a = Axes {
            r: Rect::from_min_size(a.r.min, Vec2::splat(square)),
            ..a
        };
        levels(&a);
        a.column(
            p,
            f64::from(top) / 2.0,
            if m.format.ten_bit { "512" } else { "128" },
            true,
        );
        image(p, vectors, a.r);
        let m4 = m.format.matrix.shares().map(f64::from);
        let (kr, kb) = (1.0 - m4[0] / 2.0, 1.0 - m4[3] / 2.0);
        let unit = f64::from(top + 1) / 256.0;
        let reach = if m.format.full_range { 255.0 } else { 224.0 } * unit;
        for (name, [r, g, b]) in [
            ("R", [1.0, 0.0, 0.0]),
            ("G", [0.0, 1.0, 0.0]),
            ("B", [0.0, 0.0, 1.0]),
            ("Y", [1.0, 1.0, 0.0]),
            ("C", [0.0, 1.0, 1.0]),
            ("M", [1.0, 0.0, 1.0]),
        ] {
            // where bars with 75 % colour lie
            let y = kr * r + (1.0 - kr - kb) * g + kb * b;
            let place = |c: f64| 128.0 * unit + 0.75 * reach * c;
            let at = Pos2::new(a.px(place((b - y) / m4[3])), a.py(place((r - y) / m4[0])));
            p.circle_stroke(at, 4.0, Stroke::new(1.0_f32, stage::muted()));
            p.text(
                at + Vec2::new(7.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                stage::text(),
            );
        }
        a.hover(ui, "vectors", |x, y| format!("Cb {x:.0}, Cr {y:.0}"));
    }

    fn pictures_page(&mut self, left: &mut Ui, right: &mut Ui) -> Option<f64> {
        let Some(job) = &self.analysis.video else {
            left.label(
                "Decodes the whole video once and measures every picture, in the background.",
            );
            left.add_space(6.0);
            if left.button("Measure all pictures").clicked() {
                let ctx = left.ctx().clone();
                let path = self.list.current()?;
                self.analysis.video = Some(scan_video(
                    path,
                    self.cfg.hardware,
                    Arc::new(move || ctx.request_repaint()),
                ));
            }
            return None;
        };
        let now = self.engine.as_ref().map_or(0.0, |e| e.position());
        let s = job.lock();
        let end = s
            .points
            .last()
            .map_or(0.0, |p| (p.time + p.duration) as f64 / TICKS);
        let length = s.length.max(end).max(0.001);
        let mean = |f: fn(&pc_media::analysis::Point) -> f32| {
            s.points.iter().map(|p| f64::from(f(p))).sum::<f64>() / s.points.len().max(1) as f64
        };
        let mut rows = vec![(
            "Pictures",
            if s.done {
                s.points.len().to_string()
            } else {
                format!("{} ({:.0} %)", s.points.len(), end / length * 100.0)
            },
            "",
        )];
        if let Some(e) = &s.error {
            rows.push(("Stopped", e.clone(), ""));
        }
        if let Some(f) = &s.format {
            let (size, colours) = describe_format(f);
            rows.push(("Format", size, ""));
            rows.push(("Colours", colours, ""));
        }
        if let Some((fps, short, long)) = s.rate() {
            rows.push((
                "Picture rate",
                format!("{fps:.3} per second"),
                "Mean, from the times in the file",
            ));
            rows.push((
                "Time between",
                format!("{short:.2} to {long:.2} ms"),
                "Shortest and longest time between two pictures",
            ));
            rows.push((
                "Luma mean",
                format!("{:.2}", mean(|p| p.mean)),
                "Over all pictures",
            ));
            rows.push((
                "Change mean",
                format!("{:.3}", mean(|p| p.change.unwrap_or(0.0))),
                "Mean absolute difference of the luma to the picture before",
            ));
            let most = s
                .points
                .iter()
                .filter_map(|p| Some((p.time, p.change?)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((t, c)) = most {
                rows.push((
                    "Largest change",
                    format!("{c:.2} at {}", clock_ms(t as f64 / TICKS)),
                    "",
                ));
            }
        }
        numbers(left, &rows);

        let mut zoom = Zoom::new(length, self.analysis.time, self.analysis.pitch);
        // the view goes with the playback once that leaves it
        let last = std::mem::replace(&mut self.analysis.last, now);
        zoom.time = zoom.time.map(|t| t.follow(last, now, zoom.all));
        self.analysis.length = length;
        let all = right.max_rect();
        let ui = &*right;
        let p = ui.painter();
        let top = s
            .format
            .as_ref()
            .map_or(255.0, |f| if f.ten_bit { 1023.0 } else { 255.0 });
        let most = s
            .points
            .iter()
            .filter_map(|p| p.change)
            .fold(1.0f32, f32::max);
        let h = all.height() / 2.0;
        let shown = zoom.time();
        let mut go = None;
        type Pick = fn(&pc_media::analysis::Point) -> f32;
        let graphs: [(&str, f64, Pick); 2] = [
            ("Luma mean of every picture", top, |p| p.mean),
            (
                "Change to the picture before",
                f64::from(most) * 1.05,
                |p| p.change.unwrap_or(0.0),
            ),
        ];
        for (i, (name, max, f)) in graphs.into_iter().enumerate() {
            let r = Rect::from_min_size(
                all.left_top() + Vec2::new(0.0, i as f32 * h),
                Vec2::new(all.width(), h),
            );
            let a = Axes::new(ui, r, name, (shown.from, shown.to), (0.0, max), false);
            for k in [0.0, 0.5, 1.0] {
                let v = max * k;
                let label = if max < 20.0 {
                    format!("{v:.1}")
                } else {
                    format!("{v:.0}")
                };
                a.row(p, v, &label);
            }
            a.times(p, true);
            let t = |p: &pc_media::analysis::Point| p.time as f64 / TICKS;
            a.line(p, s.points.iter().map(|p| (t(p), f64::from(f(p)))));
            a.playhead(p, now);
            let near = |x: f64| {
                let i = s.points.partition_point(|p| t(p) <= x).saturating_sub(1);
                s.points.get(i).map(|p| (i, p))
            };
            let resp = ui.interact(a.r, ui.id().with(name), Sense::click_and_drag());
            zoom.touch(ui, &a, &resp, false);
            let clicked = a.point(ui, &resp, |x, _| match near(x) {
                Some((i, q)) => format!("{}, picture {i}: {:.2}", clock_ms(t(q)), f(q)),
                None => clock_ms(x),
            });
            if let Some(x) = clicked {
                // a little into the picture, so exactly this one is shown
                go = Some(near(x).map_or(x, |(_, q)| {
                    (q.time as f64 + q.duration as f64 * 0.25) / TICKS
                }));
            }
        }
        self.analysis.time = zoom.time;
        zoom.target(go, now, &mut self.analysis.left_at)
    }

    /// Text instead of the graphs if there is no sound to measure.
    fn silent(&self, ui: &mut Ui) -> bool {
        let none = !self.is_song()
            && self.info.is_some()
            && self
                .engine
                .as_ref()
                .is_some_and(|e| e.tracks().0.is_empty());
        if none {
            ui.label("This video has no sound.");
        }
        none
    }

    fn spectrum_page(&mut self, left: &mut Ui, right: &mut Ui) {
        if self.silent(left) {
            return;
        }
        let Some(m) = self.analysis.moment.as_ref().and_then(|m| m.answer()) else {
            left.label("Measuring...");
            return;
        };
        let step = m.step();
        let mut rows = vec![("Time", clock_ms(m.time), "Middle of the measured samples")];
        if let Some((hz, level)) = strongest(&m.power, step) {
            let (name, cents) = note(hz);
            rows.extend([
                (
                    "Strongest tone",
                    format!("{hz:.2} Hz"),
                    "Interpolated between the steps of the transform",
                ),
                (
                    "Its level",
                    format!("{level:.1} dBFS"),
                    "A sine at full scale has 0 dBFS",
                ),
                (
                    "Nearest note",
                    format!("{name} {cents:+} cent"),
                    "A4 = 440 Hz; 100 cent are a semitone",
                ),
            ]);
        }
        rows.extend([
            ("Step", format!("{step:.2} Hz"), "Sampling rate divided by samples"),
            (
                "Length",
                format!("{} samples, {:.0} ms", m.size, m.size as f32 / m.rate as f32 * 1e3),
                "",
            ),
            ("Window", "Hann".into(), ""),
            (
                "Source",
                format!("{} Hz, {} ch.", m.rate, m.channels),
                "Read from the file: equalizer, volume and speed have no effect. Mean power of the channels.",
            ),
        ]);
        numbers(left, &rows);

        let ui = &*right;
        let p = ui.painter();
        let top = f64::from(m.rate) / 2.0;
        let a = Axes::new(
            ui,
            right.max_rect(),
            "Level in dBFS over frequency",
            (20.0, top.clamp(100.0, 24_000.0)),
            (-120.0, 0.0),
            true,
        );
        for v in [0, -20, -40, -60, -80, -100, -120] {
            a.row(p, f64::from(v), &v.to_string());
        }
        a.frequencies(p, true);
        let hz = |i: usize| i as f64 * f64::from(step);
        a.line(
            p,
            (1..m.power.len())
                .filter(|i| hz(*i) >= 20.0)
                .map(|i| (hz(i), f64::from(power_db(m.power[i])))),
        );
        a.hover(ui, "spectrum", |x, _| {
            let i = ((x / f64::from(step)).round() as usize).clamp(1, m.power.len() - 1);
            let (name, _) = note(hz(i) as f32);
            format!("{:.1} Hz ({name}): {:.1} dBFS", hz(i), power_db(m.power[i]))
        });
    }

    fn sound_page(&mut self, left: &mut Ui, right: &mut Ui) -> Option<f64> {
        if self.silent(left) {
            return None;
        }
        let Some(job) = &self.analysis.sound else {
            left.label("Measuring...");
            return None;
        };
        let now = self.engine.as_ref().map_or(0.0, |e| e.position());
        let s = job.lock();
        let length = s.length.max(s.seconds).max(0.001);
        let mut rows = Vec::new();
        if let Some(e) = &s.error {
            rows.push(("Stopped", e.clone(), ""));
        } else if !s.done {
            rows.push((
                "Measuring",
                format!("{:.0} %", s.seconds / length * 100.0),
                "",
            ));
        }
        if let Some(r) = &s.result {
            rows.extend([
                (
                    "Loudness",
                    or_dash(r.integrated, "LUFS"),
                    "Integrated, after ITU-R BS.1770 and EBU R 128",
                ),
                (
                    "Loudness range",
                    or_dash(r.range, "LU"),
                    "After EBU Tech 3342: quiet to loud parts",
                ),
                (
                    "Max momentary",
                    or_dash(r.max_momentary, "LUFS"),
                    "Loudest 0.4 seconds",
                ),
                (
                    "Max short-term",
                    or_dash(r.max_short, "LUFS"),
                    "Loudest 3 seconds",
                ),
                (
                    "True peak",
                    or_dash(Some(r.true_peak), "dBTP"),
                    "Highest point between the samples, at four times the rate",
                ),
                ("Sample peak", or_dash(Some(r.sample_peak), "dBFS"), ""),
                (
                    "RMS",
                    or_dash(Some(r.rms), "dBFS"),
                    "A sine at full scale has -3.0 dBFS",
                ),
                (
                    "Crest factor",
                    or_dash(Some(r.crest()), "dB"),
                    "Sample peak above RMS",
                ),
                (
                    "At full scale",
                    format!("{} samples", r.full),
                    "Many of them point to clipping",
                ),
                (
                    "Correlation",
                    r.correlation.map_or("-".into(), |v| format!("{v:.3}")),
                    "Left and right: 1 same, 0 unrelated, -1 opposite",
                ),
                (
                    "DC offset",
                    r.offset
                        .iter()
                        .map(|v| format!("{:.3}", v * 100.0))
                        .collect::<Vec<_>>()
                        .join(", ")
                        + " %",
                    "Mean of the samples per channel",
                ),
            ]);
        }
        if s.rate > 0 {
            rows.push((
                "Source",
                format!("{} Hz, {} ch.", s.rate, s.channels),
                "Read from the file: equalizer, volume and speed have no effect",
            ));
        }
        numbers(left, &rows);

        let mut zoom = Zoom::new(length, self.analysis.time, self.analysis.pitch);
        // the view goes with the playback once that leaves it
        let last = std::mem::replace(&mut self.analysis.last, now);
        zoom.time = zoom.time.map(|t| t.follow(last, now, zoom.all));
        self.analysis.length = length;
        let all = right.max_rect();
        let ui = &*right;
        let p = ui.painter();
        let columns = s.columns.len() / ROWS;
        let colours = self.cfg.colours;
        let old = self.analysis.spectrogram.as_ref().map(|t| (t.0, t.1));
        if columns > 0 && old != Some((columns, colours)) {
            // graphics cards limit the size: long tracks share columns, the loudest shows
            let share = columns.div_ceil(4096);
            let img = spectrogram_image(&s.columns, share, colours);
            let t = ui
                .ctx()
                .load_texture("spectrogram", img, egui::TextureOptions::LINEAR);
            self.analysis.spectrogram = Some((columns, colours, t));
        }
        let h = all.height() * 0.58;
        // both graphs keep the same width, so their times stand above each other
        let scale = all.width() > 420.0;
        let mut graphs = all;
        if scale {
            graphs.max.x -= SCALE;
        }
        let (upper, lower) = graphs.split_top_bottom_at_y(all.top() + h);
        let mut go = None;
        let (shown, pitch) = (zoom.time(), zoom.pitch());

        // the part in view once more from the file, as fine as the screen
        let zoomed = zoom.time.is_some() || zoom.pitch.is_some();
        let mut detail = None;
        let mut waiting = false;
        if zoomed && shown.len() <= LONGEST_CUT && s.error.is_none() {
            let wide = (upper.width() - LEFT - 6.0) * ui.ctx().pixels_per_point();
            let cut = Cut {
                from: shown.from,
                to: shown.to,
                low: hz_at(pitch.from) as f32,
                high: hz_at(pitch.to) as f32,
                columns: (wide as usize).clamp(1, 4096),
                size: self.analysis.cut_size,
            };
            if self.analysis.asked_cut != Some(cut) {
                if let Some((path, track)) = &self.analysis.of {
                    let ctx = ui.ctx().clone();
                    self.analysis
                        .detail
                        .get_or_insert_with(|| {
                            let wake = Arc::new(move || ctx.request_repaint());
                            DetailMeter::new(path, *track, wake)
                        })
                        .ask(cut);
                    self.analysis.asked_cut = Some(cut);
                }
            }
            detail = self.analysis.detail.as_ref().and_then(|d| d.answer());
            waiting = detail.as_ref().is_none_or(|d| d.cut != cut);
        }
        if let Some(d) = &detail {
            let same = |(o, c, _): &(Arc<Detail>, Colours, TextureHandle)| {
                Arc::ptr_eq(o, d) && *c == colours
            };
            if !self.analysis.detail_image.as_ref().is_some_and(same) {
                let img = spectrogram_image(&d.levels, 1, colours);
                let t = ui
                    .ctx()
                    .load_texture("detail", img, egui::TextureOptions::LINEAR);
                self.analysis.detail_image = Some((d.clone(), colours, t));
            }
        }

        let title = match (waiting, scale) {
            (true, _) => "Spectrogram: measuring this part...",
            (_, true) => "Spectrogram: Hz over time",
            _ => "Spectrogram: Hz, -100 to -10 dBFS",
        };
        let a = Axes::new(
            ui,
            upper,
            title,
            (shown.from, shown.to),
            (pitch.from, pitch.to),
            false,
        );
        if let Some((n, _, t)) = &self.analysis.spectrogram {
            a.image(p, t, (0.0, *n as f64 * s.column_seconds), (0.0, 1.0));
        }
        if let (Some(d), Some((_, _, t))) = (&detail, &self.analysis.detail_image) {
            let y = |hz: f32| height_of(f64::from(hz));
            a.image(p, t, (d.cut.from, d.cut.to), (y(d.cut.low), y(d.cut.high)));
        }
        if scale {
            colour_scale(p, a.r, colours);
        }
        a.pitches(p);
        a.times(p, false);
        a.playhead(p, now);
        let resp = ui.interact(a.r, ui.id().with("spectrogram"), Sense::click_and_drag());
        zoom.touch(ui, &a, &resp, true);
        let clicked = a.point(ui, &resp, |x, y| {
            let hz = hz_at(y);
            // from the finer part if the place lies in it
            let fine = detail.as_ref().and_then(|d| {
                let c = &d.cut;
                let (low, high) = (height_of(c.low.into()), height_of(c.high.into()));
                let (u, v) = ((x - c.from) / (c.to - c.from), (y - low) / (high - low));
                ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then(|| {
                    let (c, r) = (u * c.columns as f64, v * ROWS as f64);
                    d.levels.get(c as usize * ROWS + r as usize)
                })?
            });
            let c = (x / s.column_seconds) as usize;
            let row = ((y * ROWS as f64) as usize).min(ROWS - 1);
            let db = fine
                .or_else(|| s.columns.get(c * ROWS + row))
                .map(|v| format!(", {:.0} dBFS", FLOOR * (1.0 - f32::from(*v) / 255.0)));
            format!("{}, {hz:.0} Hz{}", clock_ms(x), db.unwrap_or_default())
        });
        go = clicked.or(go);

        let a = Axes::new(
            ui,
            lower,
            "Momentary loudness in LUFS",
            (shown.from, shown.to),
            (-60.0, 0.0),
            false,
        );
        for v in [0, -20, -40, -60] {
            a.row(p, f64::from(v), &v.to_string());
        }
        a.times(p, true);
        let t = |i: usize| 0.4 + i as f64 * 0.1;
        a.line(
            p,
            s.momentary
                .iter()
                .enumerate()
                .map(|(i, v)| (t(i), f64::from(*v))),
        );
        if let Some(i) = s.result.as_ref().and_then(|r| r.integrated) {
            a.limit(p, i, &format!("integrated {i:.1}"));
        }
        a.playhead(p, now);
        let resp = ui.interact(a.r, ui.id().with("loudness"), Sense::click_and_drag());
        zoom.touch(ui, &a, &resp, false);
        let clicked = a.point(ui, &resp, |x, _| {
            let i = ((x - 0.4) * 10.0).round();
            let v = (i >= 0.0).then(|| s.momentary.get(i as usize)).flatten();
            match v {
                Some(v) => format!("{}, {v:.1} LUFS", clock_ms(x)),
                None => clock_ms(x),
            }
        });
        (self.analysis.time, self.analysis.pitch) = (zoom.time, zoom.pitch);
        zoom.target(clicked.or(go), now, &mut self.analysis.left_at)
    }

    // ---- export ----

    fn table_ready(&self) -> bool {
        let a = &self.analysis;
        match a.tab {
            Tab::Picture => a.picture.as_ref().is_some_and(|p| p.answer().is_some()),
            Tab::Pictures => a.video.as_ref().is_some_and(|v| v.lock().done),
            Tab::Spectrum => a.moment.as_ref().is_some_and(|m| m.answer().is_some()),
            Tab::Sound => a.sound.as_ref().is_some_and(|s| s.lock().result.is_some()),
        }
    }

    /// The open page as a table: name of the file and text. Lines with # say how it
    /// was measured.
    pub fn table(&self) -> Option<(String, String)> {
        let a = &self.analysis;
        let path = &a.of.as_ref()?.0;
        let file = path.file_name()?.to_string_lossy();
        let mut o = format!(
            "# file: {file}\n# measured with PlayCraft {}\n",
            crate::updater::VERSION
        );
        // writing to a string cannot fail
        let kind = match a.tab {
            Tab::Picture => {
                let m = a.picture.as_ref()?.answer()?;
                let s = &m.stats;
                let (size, colours) = describe_format(&m.format);
                let _ = writeln!(o, "# format: {size}, {colours}");
                let _ = writeln!(o, "# time_s: {:.6}", m.time as f64 / TICKS);
                let _ = writeln!(o, "# luma_mean_code: {:.4}", s.mean);
                let _ = writeln!(o, "# luma_deviation_code: {:.4}", s.deviation);
                let _ = writeln!(o, "# luma_min_code: {}", s.min);
                let _ = writeln!(o, "# luma_median_code: {}", s.median());
                let _ = writeln!(o, "# luma_max_code: {}", s.max);
                let _ = writeln!(o, "# at_black_percent: {:.4}", s.black * 100.0);
                let _ = writeln!(o, "# at_white_percent: {:.4}", s.white * 100.0);
                let _ = writeln!(o, "# sharpness_laplacian_variance: {:.4}", s.sharpness);
                let _ = writeln!(o, "# entropy_bit: {:.4}", s.entropy());
                if let Some(c) = s.change {
                    let _ = writeln!(o, "# change_mean_abs_code: {c:.4}");
                }
                let _ = writeln!(o, "# cb_mean_code: {:.4}", s.mean_cb);
                let _ = writeln!(o, "# cr_mean_code: {:.4}", s.mean_cr);
                o += "luma_code,pixels\n";
                for (i, n) in s.histogram.iter().enumerate() {
                    let _ = writeln!(o, "{i},{n}");
                }
                "picture"
            }
            Tab::Pictures => {
                let s = a.video.as_ref()?.lock();
                if let Some(f) = &s.format {
                    let (size, colours) = describe_format(f);
                    let _ = writeln!(o, "# format: {size}, {colours}");
                }
                if let Some((fps, short, long)) = s.rate() {
                    let _ = writeln!(o, "# picture_rate_hz: {fps:.6}");
                    let _ = writeln!(o, "# time_between_ms: {short:.4} to {long:.4}");
                }
                if let Some(e) = &s.error {
                    let _ = writeln!(o, "# stopped: {}", e.replace('\n', " "));
                }
                o += "picture,time_s,duration_ms,luma_min_code,luma_max_code,luma_mean_code,luma_deviation_code,sharpness_laplacian_variance,change_mean_abs_code\n";
                for (i, p) in s.points.iter().enumerate() {
                    let _ = writeln!(
                        o,
                        "{i},{:.6},{:.4},{},{},{:.4},{:.4},{:.4},{}",
                        p.time as f64 / TICKS,
                        p.duration as f64 / TICKS * 1e3,
                        p.min,
                        p.max,
                        p.mean,
                        p.deviation,
                        p.sharpness,
                        p.change.map_or(String::new(), |c| format!("{c:.4}")),
                    );
                }
                "video"
            }
            Tab::Spectrum => {
                let m = a.moment.as_ref()?.answer()?;
                let _ = writeln!(o, "# time_s: {:.6}", m.time);
                let _ = writeln!(
                    o,
                    "# rate_hz: {}, channels: {} (mean power)",
                    m.rate, m.channels
                );
                let _ = writeln!(
                    o,
                    "# window: Hann, {} samples, step_hz: {:.6}",
                    m.size,
                    m.step()
                );
                o += "# 0 dBFS: sine at full scale\n";
                if let Some((hz, db)) = strongest(&m.power, m.step()) {
                    let _ = writeln!(o, "# strongest_tone: {hz:.3} Hz, {db:.2} dBFS");
                }
                o += "frequency_hz,level_dbfs\n";
                for (i, p) in m.power.iter().enumerate() {
                    let _ = writeln!(o, "{:.4},{:.3}", i as f32 * m.step(), power_db(*p));
                }
                "spectrum"
            }
            Tab::Sound => {
                let s = a.sound.as_ref()?.lock();
                let r = s.result.as_ref()?;
                let v = |v: Option<f64>| {
                    v.filter(|v| v.is_finite())
                        .map_or("none".into(), |v| format!("{v:.3}"))
                };
                let _ = writeln!(o, "# rate_hz: {}, channels: {}", s.rate, s.channels);
                o += "# loudness after ITU-R BS.1770 and EBU R 128\n";
                for (n, x) in [
                    ("integrated_lufs", r.integrated),
                    ("range_lu", r.range),
                    ("max_momentary_lufs", r.max_momentary),
                    ("max_short_term_lufs", r.max_short),
                    ("true_peak_dbtp", Some(r.true_peak)),
                    ("sample_peak_dbfs", Some(r.sample_peak)),
                    ("rms_dbfs", Some(r.rms)),
                    ("crest_factor_db", Some(r.crest())),
                    ("correlation", r.correlation),
                ] {
                    let _ = writeln!(o, "# {n}: {}", v(x));
                }
                let _ = writeln!(o, "# samples_at_full_scale: {}", r.full);
                o += "time_s,momentary_lufs,short_term_lufs\n";
                let cell = |x: Option<&f32>| {
                    x.filter(|x| x.is_finite())
                        .map_or(String::new(), |x| format!("{x:.3}"))
                };
                for (i, m) in s.momentary.iter().enumerate() {
                    let short = i.checked_sub(26).and_then(|i| s.short_term.get(i));
                    let t = 0.4 + i as f64 * 0.1;
                    let _ = writeln!(o, "{t:.1},{},{}", cell(Some(m)), cell(short));
                }
                "sound"
            }
        };
        let stem = Path::new(&*file)
            .file_stem()
            .map_or_else(|| file.to_string(), |s| s.to_string_lossy().into_owned());
        Some((format!("{stem} - {kind}.csv"), o))
    }
}

/// 12345 as 12K, for scales.
fn short(n: u32) -> String {
    match n {
        0..10_000 => n.to_string(),
        10_000..1_000_000 => format!("{}K", n / 1000),
        _ => format!("{:.1}M", f64::from(n) / 1e6),
    }
}
